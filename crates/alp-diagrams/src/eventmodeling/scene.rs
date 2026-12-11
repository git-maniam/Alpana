//! Event Modeling scene builder (`DiagramKind::build_scene`): lane bands with their headers,
//! frames as rounded boxes in the Mermaid `em*` colours, explicit relations as solid arrows and
//! inferred ones as dashed arrows, and the data blocks as cards under the lanes. Colours come
//! only from `alp_render::mermaid_theme`.

use super::layout::{
    card_lines, compute, data_lines_of, relation_route, DATA_FONT, HEADER_W, NAME_FONT,
};
use super::model::{EventModeling, Frame};
use super::syntax::FrameType;
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_render::bands::{band_prims, BandFlow, BandStyle};
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::{self as mt, Theme};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, RoundedRect, Shape, Size};
use std::collections::HashMap;

/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
const LINE: f64 = 1.3;

/// The fill and outline of a frame type.
pub fn colours(theme: &Theme, ty: FrameType) -> (Color, Color) {
    match ty {
        FrameType::Ui => (theme.em_ui_fill, theme.em_ui_stroke),
        FrameType::Processor => (theme.em_processor_fill, theme.em_processor_stroke),
        FrameType::Command => (theme.em_command_fill, theme.em_command_stroke),
        FrameType::ReadModel => (theme.em_read_model_fill, theme.em_read_model_stroke),
        FrameType::Event => (theme.em_event_fill, theme.em_event_stroke),
    }
}

fn text(center: Point, s: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: s.to_owned(),
        size,
        color,
        bold,
    }
}

fn label_bar(rect: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(rect.x0, rect.center().y - 2.0, rect.x1, rect.center().y + 2.0).to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

/// A title and its lines, stacked and centred in `area`.
fn stack(scene: &mut Scene, area: Rect, title: &str, lines: &[String], color: Color, lod: Lod) {
    let (th, lh) = (NAME_FONT * LINE, DATA_FONT * LINE);
    let gap = if lines.is_empty() { 0.0 } else { 6.0 };
    let total = th + gap + lh * lines.len() as f64;
    let top = area.center().y - total / 2.0;
    if lod != Lod::Full {
        let w = (title.chars().count() as f64 * NAME_FONT * 0.55).min(area.width() - 16.0).max(6.0);
        let bar = Rect::from_center_size(Point::new(area.center().x, top + th / 2.0), Size::new(w, 4.0));
        scene.push(label_bar(bar, color));
        return;
    }
    scene.push(text(Point::new(area.center().x, top + th / 2.0), title, NAME_FONT, color, true));
    for (i, l) in lines.iter().enumerate() {
        let y = top + th + gap + lh * (i as f64 + 0.5);
        scene.push(text(Point::new(area.center().x, y), l, DATA_FONT, color, false));
    }
}

fn frame_prims(scene: &mut Scene, m: &EventModeling, f: &Frame, r: Rect, theme: &Theme, lod: Lod) {
    let (fill, line) = colours(theme, f.ty);
    let stroke = Stroke {
        color: line,
        width: theme.stroke_width,
        dash: None,
    };
    scene.push(Prim::Path {
        path: RoundedRect::from_rect(r, 3.0).to_path(0.1),
        fill: Some(fill),
        stroke: Some(stroke),
    });
    if lod == Lod::Plain {
        return;
    }
    if f.reset() {
        scene.push(Prim::Path {
            path: Rect::new(r.x0 + 1.0, r.y0 + 1.0, r.x0 + 5.0, r.y1 - 1.0).to_path(0.1),
            fill: Some(line),
            stroke: None,
        });
    }
    let lines = data_lines_of(m, f);
    stack(scene, r.inset(-8.0), f.name(), &lines, theme.text, lod);
    if lod == Lod::Full {
        scene.push(text(Point::new(r.x0 + 18.0, r.y0 + 11.0), &f.number, 10.0, theme.text, false));
    }
}

fn arrow(scene: &mut Scene, route: &[Point], theme: &Theme, dashed: bool) {
    let stroke = Stroke {
        color: theme.line,
        width: theme.edge_width,
        dash: dashed.then_some((5.0, 4.0)),
    };
    for p in edge::edge_prims(route, stroke, Marker::None, Marker::Arrow, 0.0, theme.node_fill) {
        scene.push(p);
    }
}

/// Build the scene of `m` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(m: &EventModeling, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
    let layout = compute(m, cx.measurer);
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();

    // Lanes.
    if let (Some(&top), Some(&bottom)) = (layout.tops.first(), layout.tops.last()) {
        let extent = Rect::new(0.0, top, layout.right, bottom);
        let labels: Vec<String> = layout.lanes.iter().map(|l| l.label.clone()).collect();
        let mut style = BandStyle::from_theme(&theme);
        style.text_size = 13.0;
        let shown = if cx.lod == Lod::Full { &labels[..] } else { &[] };
        for p in band_prims(extent, &layout.tops, shown, BandFlow::Rows, HEADER_W, &style) {
            scene.push(p);
        }
    }
    if let (Some(top), true) = (layout.data_top, cx.lod == Lod::Full) {
        scene.push(text(Point::new(HEADER_W / 2.0, top + 14.0), "Data", 13.0, theme.text, true));
    }

    // Relations: inferred (dashed) first, explicit (solid) over them.
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (i, f) in m.frames.iter().enumerate().rev() {
        first.insert(f.number.as_str(), i);
    }
    for &(s, d) in &layout.inferred {
        let (a, b) = (&m.frames[s], &m.frames[d]);
        if let (true, Some(ra), Some(rb)) = (visible(a.eid) || visible(b.eid), rect_of(a.eid), rect_of(b.eid)) {
            arrow(&mut scene, &relation_route(ra, rb), &theme, true);
        }
    }
    for f in &m.frames {
        for r in &f.refs {
            let src = first.get(r.number.as_str()).map(|i| &m.frames[*i]);
            if let (true, Some(src), Some(rb)) = (visible(f.eid) || visible(r.eid), src, rect_of(f.eid)) {
                if let Some(ra) = rect_of(src.eid) {
                    arrow(&mut scene, &relation_route(ra, rb), &theme, false);
                }
            }
        }
    }

    // Frames and data cards.
    for f in &m.frames {
        if let (true, Some(r)) = (visible(f.eid), rect_of(f.eid)) {
            frame_prims(&mut scene, m, f, r, &theme, cx.lod);
        }
    }
    for d in &m.data {
        let (true, Some(r)) = (visible(d.eid), rect_of(d.eid)) else {
            continue;
        };
        scene.push(Prim::Path {
            path: RoundedRect::from_rect(r, 3.0).to_path(0.1),
            fill: Some(theme.node_fill),
            stroke: Some(Stroke {
                color: theme.node_stroke,
                width: theme.stroke_width,
                dash: Some((4.0, 3.0)),
            }),
        });
        if cx.lod != Lod::Plain {
            stack(&mut scene, r.inset(-6.0), &d.name, &card_lines(d), theme.text, cx.lod);
        }
    }
    scene
}

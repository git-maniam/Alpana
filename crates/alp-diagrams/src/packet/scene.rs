//! Packet scene builder (`DiagramKind::build_scene`): one box per row segment of every field,
//! the name in each box, bit numbers above it (first and last bit of the segment, or one number
//! for a single bit) and the title under the last row, as Mermaid draws them. Colours come from
//! the theme's packet colours.

use super::layout::{Grid, BIT_W, ROW_H};
use super::model::Packet;
use alp_core::layout::{Geometry, SceneContext};
use alp_mermaid_common::text::display_text;
use alp_render::mermaid_theme::{self as mt, PacketColors};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape};

/// Name text size.
const LABEL_FONT: f64 = 12.0;
/// Bit number text size.
const NUM_FONT: f64 = 10.0;
/// Title text size.
const TITLE_FONT: f64 = 14.0;

fn boxed(scene: &mut Scene, r: Rect, c: &PacketColors) {
    scene.push(Prim::Path {
        path: r.to_path(0.1),
        fill: Some(c.block_fill),
        stroke: Some(Stroke {
            color: c.block_stroke,
            width: 1.0,
            dash: None,
        }),
    });
}

fn name(scene: &mut Scene, r: Rect, label: &str, c: &PacketColors, cx: &SceneContext<'_>) {
    if label.is_empty() {
        return;
    }
    match cx.lod {
        Lod::Full => {
            let text = display_text(label);
            scene.push(Prim::Group {
                clip: Some(r),
                children: vec![Prim::Text {
                    center: r.center(),
                    text,
                    size: LABEL_FONT,
                    color: c.text,
                    bold: false,
                }],
            });
        }
        Lod::Bars => {
            let w = (r.width() - 8.0).min(label.chars().count() as f64 * 5.0).max(2.0);
            let bar = Rect::from_center_size(r.center(), (w, 4.0));
            scene.push(Prim::Path {
                path: bar.to_path(0.1),
                fill: Some(Color(c.text.0, c.text.1, c.text.2, 110)),
                stroke: None,
            });
        }
        Lod::Plain => {}
    }
}

fn number(scene: &mut Scene, x: f64, y: f64, n: u32, c: &PacketColors, cx: &SceneContext<'_>) {
    let text = n.to_string();
    scene.push(Prim::Text {
        center: Point::new(x, y),
        text: text.clone(),
        size: NUM_FONT,
        color: c.text,
        bold: false,
    });
    let _ = cx;
}

/// Bit numbers above one segment.
fn numbers(
    scene: &mut Scene,
    g: &Grid,
    s: &super::layout::Seg,
    r: Rect,
    c: &PacketColors,
    cx: &SceneContext<'_>,
) {
    let y = r.y0 - NUM_FONT / 2.0 - 1.0;
    if s.b0 == s.b1 {
        number(scene, r.center().x, y, s.b0, c, cx);
        return;
    }
    let (left, right) = if g.desc { (s.b1, s.b0) } else { (s.b0, s.b1) };
    let wl = cx.measurer.measure(&left.to_string(), NUM_FONT, false).width;
    let wr = cx.measurer.measure(&right.to_string(), NUM_FONT, false).width;
    number(scene, r.x0 + wl / 2.0, y, left, c, cx);
    number(scene, r.x1 - wr / 2.0, y, right, c, cx);
}

/// Build the scene of `m` (rectangles in `cx.preview` override the laid-out ones).
pub fn build_scene(m: &Packet, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
    let c = theme.packet;
    let g = Grid::of(m);
    let mut scene = Scene::new();
    let _ = geo;
    for f in &m.fields {
        if !cx.visible.is_none_or(|v| v.contains(&f.eid)) {
            continue;
        }
        if let Some(r) = cx.preview.get(&f.eid) {
            boxed(&mut scene, *r, &c);
            name(&mut scene, *r, &f.label, &c, cx);
            continue;
        }
        for s in g.segments(f.start, f.width) {
            let r = g.seg_rect(&s);
            boxed(&mut scene, r, &c);
            name(&mut scene, r, &f.label, &c, cx);
            if g.show_bits && cx.lod == Lod::Full {
                numbers(&mut scene, &g, &s, r, &c, cx);
            }
        }
    }
    if let (Some(t), true) = (&m.title, cx.lod != Lod::Plain) {
        if !t.text.is_empty() {
            let total = m.total_bits();
            let y = if total == 0 {
                TITLE_FONT
            } else {
                g.row_top((total - 1) / g.bpr) + ROW_H + 18.0
            };
            scene.push(Prim::Text {
                center: Point::new(f64::from(g.bpr) * BIT_W / 2.0, y),
                text: t.text.clone(),
                size: TITLE_FONT,
                color: c.text,
                bold: false,
            });
        }
    }
    scene
}

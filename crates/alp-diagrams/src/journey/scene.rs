//! Journey scene builder: the title, section bands, a name card per task, a score lane with
//! one face per task (smiling above 3, neutral at 3, sad below, at the height of its score), the
//! actor dots of each task, and the actor legend. Colours come from
//! `alp_render::mermaid_theme` (`fillType0..7` for sections, the fixed actor palette, the
//! Mermaid face colours).
//!
//! While a task is dragged, `cx.preview` holds its new rectangle: the card follows sideways only
//! and the face follows vertically too, so the face shows the score the drop will give.

use super::layout::{
    columns, shown, Frame, CARD_H, COL_GAP, COL_W, LEGEND_W, ROWS, ROW_H, TITLE_H,
};
use super::model::{Group, Journey};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_render::basic_shapes::{circle, rounded_rect};
use alp_render::mermaid_theme::{theme_for, Theme};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Vec2};

const FONT: f64 = 13.0;
const LINE: f64 = 1.25;
const FACE_R: f64 = 15.0;
const DOT_R: f64 = 6.0;

fn text(center: Point, t: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: t.to_owned(),
        size,
        color,
        bold,
    }
}

fn stroke(color: Color, width: f64, dash: Option<(f64, f64)>) -> Stroke {
    Stroke { color, width, dash }
}

fn line(a: Point, b: Point, color: Color, width: f64, dash: Option<(f64, f64)>) -> Prim {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(stroke(color, width, dash)),
    }
}

fn faint(c: Color, a: u8) -> Color {
    Color(c.0, c.1, c.2, a)
}

fn bar(r: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(r.x0, r.center().y - 2.0, r.x1, r.center().y + 2.0).to_path(0.1),
        fill: Some(faint(color, 110)),
        stroke: None,
    }
}

/// `t` broken into at most `max_lines` lines no wider than `max_w`; the last line is cut with an
/// ellipsis when the text does not fit.
fn wrap(t: &str, max_w: f64, size: f64, max_lines: usize, m: &dyn TextMeasurer) -> Vec<String> {
    let width = |s: &str| m.measure(s, size, false).width;
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in shown(t).split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_owned()
        } else {
            format!("{cur} {word}")
        };
        if width(&cand) <= max_w || cur.is_empty() {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_owned();
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    for l in &mut lines {
        if width(l) > max_w {
            // A line wider than the card (one long word, or a cut one) ends with an ellipsis.
            let mut chars: Vec<char> = l.trim_end_matches('…').chars().collect();
            while chars.len() > 1 && width(&format!("{}…", chars.iter().collect::<String>())) > max_w
            {
                chars.pop();
            }
            *l = format!("{}…", chars.iter().collect::<String>());
        }
    }
    lines
}

/// Build the scene of `j` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(j: &Journey, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = theme_for(cx.config.theme(), cx.config.look());
    let f = Frame::of(j);
    let mut scene = Scene::new();
    let cols = columns(j);
    let right = cols
        .last()
        .map_or(f.x0 + COL_W, |(_, r)| f.col_x(r.end - 1) + COL_W);
    let vis = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    if let Some(t) = &j.title {
        let c = Point::new((f.x0 + right) / 2.0, TITLE_H / 2.0);
        if cx.lod == Lod::Full {
            scene.push(text(c, &shown(&t.text), 18.0, theme.title, true));
        }
    }
    if !cols.is_empty() && cx.lod != Lod::Plain {
        lane_guides(&mut scene, &f, right, &theme, cx.lod == Lod::Full);
    }
    let offset = usize::from(!j.lead.is_empty());
    for (group, _) in &cols {
        let fill = match group {
            Group::Lead => theme.journey.fill_type[0],
            Group::Section(si) => theme.journey.fill_type[(si + offset) % 8],
        };
        if let Group::Section(si) = group {
            if let Some(s) = j.sections.get(*si).filter(|s| vis(s.eid)) {
                if let Some(&base) = g.rects.get(&s.eid) {
                    let r = cx.preview.get(&s.eid).copied().unwrap_or(base);
                    band(&mut scene, r, &s.name, fill, &theme, cx);
                }
            }
        }
        for t in j.group_tasks(*group) {
            let Some(&base) = g.rects.get(&t.eid) else {
                continue;
            };
            if !vis(t.eid) {
                continue;
            }
            let r = cx.preview.get(&t.eid).copied().unwrap_or(base);
            let shift = Vec2::new(r.x0 - base.x0, r.y0 - base.y0);
            task(&mut scene, j, t, base, shift, fill, &theme, &f, cx);
        }
    }
    legend(&mut scene, j, g, &theme, cx, &vis);
    scene
}

/// Row separators and the score labels 5..1 at the left of the lane.
fn lane_guides(scene: &mut Scene, f: &Frame, right: f64, theme: &Theme, labels: bool) {
    let ink = faint(theme.node_stroke, 90);
    for k in 0..=ROWS {
        let y = f.lane_y + k as f64 * ROW_H;
        scene.push(line(
            Point::new(f.x0 - COL_GAP / 2.0, y),
            Point::new(right + COL_GAP / 2.0, y),
            ink,
            1.0,
            Some((3.0, 4.0)),
        ));
    }
    if labels {
        for k in 0..ROWS {
            let y = f.lane_y + (k as f64 + 0.5) * ROW_H;
            let label = (ROWS - k).to_string();
            scene.push(text(
                Point::new(f.x0 - COL_GAP - 4.0, y),
                &label,
                FONT,
                faint(theme.text, 140),
                false,
            ));
        }
    }
}

fn band(scene: &mut Scene, r: Rect, name: &str, fill: Color, theme: &Theme, cx: &SceneContext<'_>) {
    scene.push(Prim::Path {
        path: rounded_rect(r, 4.0),
        fill: Some(fill),
        stroke: Some(stroke(theme.node_stroke, 1.0, None)),
    });
    match cx.lod {
        Lod::Full => {
            let lines = wrap(name, r.width() - 12.0, FONT, 1, cx.measurer);
            let label = lines.first().map_or("", String::as_str);
            scene.push(text(r.center(), label, FONT, theme.text, true));
        }
        Lod::Bars => scene.push(bar(
            Rect::new(r.x0 + 8.0, r.y0, r.x1 - 8.0, r.y1),
            theme.text,
        )),
        Lod::Plain => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn task(
    scene: &mut Scene,
    j: &Journey,
    t: &super::model::Task,
    base: Rect,
    shift: Vec2,
    fill: Color,
    theme: &Theme,
    f: &Frame,
    cx: &SceneContext<'_>,
) {
    let card = Rect::new(base.x0 + shift.x, base.y0, base.x1 + shift.x, base.y0 + CARD_H);
    scene.push(Prim::Path {
        path: rounded_rect(card, 5.0),
        fill: Some(fill),
        stroke: Some(stroke(theme.node_stroke, 1.0, None)),
    });
    match cx.lod {
        Lod::Plain => return,
        Lod::Bars => {
            scene.push(bar(
                Rect::new(card.x0 + 10.0, card.y0 + 20.0, card.x1 - 10.0, card.y0 + 20.0),
                theme.text,
            ));
            return;
        }
        Lod::Full => {}
    }
    let lines = wrap(&t.name, card.width() - 14.0, FONT, 3, cx.measurer);
    let h = FONT * LINE;
    let top = card.center().y - h * lines.len() as f64 / 2.0;
    for (k, l) in lines.iter().enumerate() {
        let c = Point::new(card.center().x, top + h * (k as f64 + 0.5));
        scene.push(text(c, l, FONT, theme.text, false));
    }
    let cxm = card.center().x;
    let face_c = Point::new(cxm, f.face_y(t.shown_score()) + shift.y);
    scene.push(line(
        Point::new(cxm, card.y1),
        Point::new(cxm, (face_c.y - FACE_R).max(card.y1)),
        faint(theme.node_stroke, 160),
        1.0,
        Some((3.0, 3.0)),
    ));
    face(scene, face_c, t.score_value(), theme);
    let n = t.actors.len();
    let y = base.y1 - 13.0;
    for (k, a) in t.actors.iter().enumerate() {
        let i = j.actor_index(a).unwrap_or(0);
        let x = cxm + (k as f64 - (n as f64 - 1.0) / 2.0) * (2.0 * DOT_R + 4.0);
        scene.push(Prim::Path {
            path: circle(Point::new(x, y), DOT_R),
            fill: Some(theme.journey.actor[i % theme.journey.actor.len()]),
            stroke: Some(stroke(theme.node_stroke, 0.75, None)),
        });
    }
}

/// A face: smile above 3, a straight mouth at 3 (and when the score is not a number), a frown
/// below.
fn face(scene: &mut Scene, c: Point, score: Option<f64>, theme: &Theme) {
    let jc = theme.journey;
    scene.push(Prim::Path {
        path: circle(c, FACE_R),
        fill: Some(jc.face_fill),
        stroke: Some(stroke(jc.face_stroke, 1.5, None)),
    });
    for dx in [-5.0, 5.0] {
        scene.push(Prim::Path {
            path: circle(Point::new(c.x + dx, c.y - 4.0), 1.8),
            fill: Some(jc.mouth),
            stroke: None,
        });
    }
    let mut m = BezPath::new();
    match score {
        Some(s) if s > 3.0 => {
            m.move_to(Point::new(c.x - 7.0, c.y + 3.0));
            m.quad_to(Point::new(c.x, c.y + 13.0), Point::new(c.x + 7.0, c.y + 3.0));
        }
        Some(s) if s < 3.0 => {
            m.move_to(Point::new(c.x - 7.0, c.y + 9.0));
            m.quad_to(Point::new(c.x, c.y + 1.0), Point::new(c.x + 7.0, c.y + 9.0));
        }
        _ => {
            m.move_to(Point::new(c.x - 6.0, c.y + 7.0));
            m.line_to(Point::new(c.x + 6.0, c.y + 7.0));
        }
    }
    scene.push(Prim::Path {
        path: m,
        fill: None,
        stroke: Some(stroke(jc.mouth, 1.5, None)),
    });
}

/// The actor chips: a coloured circle and the name.
fn legend(
    scene: &mut Scene,
    j: &Journey,
    g: &Geometry,
    theme: &Theme,
    cx: &SceneContext<'_>,
    vis: &dyn Fn(ElementId) -> bool,
) {
    for (i, a) in j.actors.iter().enumerate() {
        let Some(&base) = g.rects.get(&a.eid) else {
            continue;
        };
        if !vis(a.eid) {
            continue;
        }
        let r = cx.preview.get(&a.eid).copied().unwrap_or(base);
        scene.push(Prim::Path {
            path: rounded_rect(r, 14.0),
            fill: Some(theme.background),
            stroke: Some(stroke(theme.node_stroke, 1.0, None)),
        });
        let dot = Point::new(r.x0 + 16.0, r.center().y);
        scene.push(Prim::Path {
            path: circle(dot, DOT_R + 1.0),
            fill: Some(theme.journey.actor[i % theme.journey.actor.len()]),
            stroke: Some(stroke(theme.node_stroke, 0.75, None)),
        });
        if cx.lod == Lod::Full {
            let lines = wrap(&a.name, LEGEND_W - 44.0, FONT, 1, cx.measurer);
            let label = lines.first().map_or("", String::as_str);
            let w = cx.measurer.measure(label, FONT, false).width;
            scene.push(text(
                Point::new(r.x0 + 30.0 + w / 2.0, r.center().y),
                label,
                FONT,
                theme.text,
                false,
            ));
        }
    }
}

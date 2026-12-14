//! Sequence scene builder (`DiagramKind::build_scene`): the model and the computed geometry in,
//! drawable primitives out. Lifelines and activation bars are drawn from the item list and the
//! rectangles; nothing else is stored.

use super::layout::{lifeline_bottom, shape_of, shown, FONT, SELF_H, SELF_W};
use super::model::{Act, ItemKind, Sequence};
use super::syntax::Head;
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_render::edge::Marker;
use alp_render::lifeline::{
    activation_edge_x, activation_prims, destroy_prims, fragment_prims, group_box_prims, highlight_prims,
    lifeline_prims, message_prims, note_prims, number_badge_prims, participant_prims,
    self_message_prims, Divider, MessageStyle,
};
use alp_render::mermaid_theme::parse_color;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Vec2};
use std::collections::HashMap;

/// Width of an activation bar.
const BAR: f64 = 10.0;
/// Horizontal shift of a nested activation bar.
const NEST: f64 = 4.0;

/// The marker that draws a message head.
pub fn marker_of(h: Head) -> Marker {
    match h {
        Head::None => Marker::None,
        Head::Arrow => Marker::Arrow,
        Head::Open => Marker::OpenArrow,
        Head::Cross => Marker::Cross,
        Head::HalfTop => Marker::HalfTop,
        Head::HalfBottom => Marker::HalfBottom,
        Head::StickTop => Marker::StickTop,
        Head::StickBottom => Marker::StickBottom,
    }
}

/// The number text of an autonumber badge: up to two decimals, no trailing zeros.
pub fn number_text(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn parse_num(s: &str) -> f64 {
    s.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(1.0)
}

/// Build the scene.
pub fn build_scene(m: &Sequence, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = cx.theme();
    let mut scene = Scene::new();
    if m.order.is_empty() {
        return scene;
    }
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let shift = |id: ElementId| -> Vec2 {
        match (cx.preview.get(&id), g.rects.get(&id)) {
            (Some(p), Some(r)) => Vec2::new(p.x0 - r.x0, p.y0 - r.y0),
            _ => Vec2::ZERO,
        }
    };
    let plain = cx.lod == Lod::Plain;
    let bottom = lifeline_bottom(g);
    let x_of = |p: usize| -> Option<f64> {
        let id = m.participants[p].eid;
        let r = g.rects.get(&id)?;
        Some(r.center().x + shift(id).x)
    };
    // Boxes, then highlights and fragment frames (outer first), behind everything else.
    for it in &m.items {
        if let ItemKind::BoxOpen(b) = &it.kind {
            let bd = &m.boxes[*b];
            if let (true, Some(r)) = (visible(bd.eid), g.rects.get(&bd.eid)) {
                let fill = bd.color.as_deref().and_then(parse_color);
                for p in group_box_prims(*r, &shown(&bd.label), fill, &theme, FONT) {
                    scene.push(p);
                }
            }
        }
    }
    draw_frames(m, g, cx, &theme, &mut scene, &visible);
    // Lifelines and activation bars.
    let mut ends: HashMap<usize, f64> = HashMap::new();
    let mut destroy_at: Vec<(usize, f64)> = Vec::new();
    let mut bars: Vec<(usize, usize, f64, f64)> = Vec::new();
    let mut stacks: Vec<Vec<f64>> = vec![Vec::new(); m.participants.len()];
    let mut last_y = g
        .rects
        .values()
        .map(|r| r.y0)
        .fold(f64::INFINITY, f64::min);
    let mut pending_destroy: Option<usize> = None;
    // Per message: the activation depth at the sender and at the receiver, where the arrow ends.
    let mut depths: HashMap<ElementId, (usize, usize)> = HashMap::new();
    for it in &m.items {
        match &it.kind {
            ItemKind::Message(msg) => {
                let y = g.routes.get(&it.eid).and_then(|r| r.first()).map_or(last_y, |p| p.y + shift(it.eid).y);
                last_y = y;
                // `-` counts the bar it closes; `+` counts the bar it opens.
                let from_depth = stacks[msg.from].len();
                if msg.act == Act::Plus {
                    stacks[msg.to].push(y);
                }
                depths.insert(it.eid, (from_depth, stacks[msg.to].len()));
                if msg.act == Act::Minus {
                    if let Some(y0) = stacks[msg.from].pop() {
                        bars.push((msg.from, stacks[msg.from].len(), y0, y));
                    }
                }
                if let Some(d) = pending_destroy.take() {
                    if d == msg.from || d == msg.to {
                        ends.insert(d, y);
                        destroy_at.push((d, y));
                    }
                }
            }
            ItemKind::Note(_) | ItemKind::Branch(_) => {
                if let Some(r) = g.rects.get(&it.eid) {
                    last_y = r.y1;
                }
            }
            ItemKind::Activate { p, .. } => stacks[*p].push(last_y),
            ItemKind::Deactivate { p, .. } => {
                if let Some(y0) = stacks[*p].pop() {
                    bars.push((*p, stacks[*p].len(), y0, last_y));
                }
            }
            ItemKind::Destroy { p, .. } => pending_destroy = Some(*p),
            _ => {}
        }
    }
    for (p, st) in stacks.iter().enumerate() {
        for (lvl, y0) in st.iter().enumerate() {
            bars.push((p, lvl, *y0, ends.get(&p).copied().unwrap_or(bottom)));
        }
    }
    if !plain {
        for &p in &m.order {
            let id = m.participants[p].eid;
            let (Some(x), Some(r)) = (x_of(p), g.rects.get(&id)) else {
                continue;
            };
            let y1 = ends.get(&p).copied().unwrap_or(bottom);
            for pr in lifeline_prims(x, r.y1 + shift(id).y, y1, &theme) {
                scene.push(pr);
            }
        }
        for (p, lvl, y0, y1) in bars {
            if let Some(x) = x_of(p) {
                for pr in activation_prims(x + NEST * lvl as f64, y0, y1, BAR, &theme) {
                    scene.push(pr);
                }
            }
        }
        for (p, y) in destroy_at {
            if let Some(x) = x_of(p) {
                for pr in destroy_prims(Point::new(x, y), 8.0, &theme) {
                    scene.push(pr);
                }
            }
        }
    }
    // Headers.
    for &p in &m.order {
        let part = &m.participants[p];
        let (Some(r), true) = (g.rects.get(&part.eid), visible(part.eid)) else {
            continue;
        };
        let r = *r + shift(part.eid);
        if plain {
            scene.push(Prim::Path {
                path: r.to_path(0.1),
                fill: Some(theme.sequence.actor_bkg),
                stroke: Some(Stroke { color: theme.sequence.actor_border, width: 1.0, dash: None }),
            });
        } else {
            for pr in participant_prims(shape_of(part), r, &shown(part.label()), &theme, FONT) {
                scene.push(pr);
            }
        }
    }
    draw_rows(m, g, cx, &theme, &mut scene, &visible, &shift, &depths);
    scene
}

/// Highlights and fragment frames, in source order (outer frames first).
fn draw_frames(
    m: &Sequence,
    g: &Geometry,
    cx: &SceneContext<'_>,
    theme: &alp_render::mermaid_theme::Theme,
    scene: &mut Scene,
    visible: &dyn Fn(ElementId) -> bool,
) {
    let mut i = 0;
    while i < m.items.len() {
        let it = &m.items[i];
        i += 1;
        let ItemKind::Open(f) = &it.kind else { continue };
        let (true, Some(r)) = (visible(it.eid), g.rects.get(&it.eid)) else {
            continue;
        };
        if f.kind == "rect" {
            let fill = parse_color(&f.label).unwrap_or(Color(
                theme.cluster_fill.0,
                theme.cluster_fill.1,
                theme.cluster_fill.2,
                110,
            ));
            for p in highlight_prims(*r, fill) {
                scene.push(p);
            }
            continue;
        }
        let rect = cx.preview.get(&it.eid).copied().unwrap_or(*r);
        let dividers = branch_dividers(m, g, i - 1);
        let cond = if f.label.is_empty() { String::new() } else { format!("[{}]", shown(&f.label)) };
        for p in fragment_prims(rect, f.kind, &cond, &dividers, theme, FONT, cx.measurer) {
            scene.push(p);
        }
    }
}

/// The dividers of the fragment opened at `open`: its direct branches.
fn branch_dividers(m: &Sequence, g: &Geometry, open: usize) -> Vec<Divider> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    for it in &m.items[open..] {
        match &it.kind {
            ItemKind::Open(_) => depth += 1,
            ItemKind::Close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            ItemKind::Branch(b) if depth == 1 => {
                if let Some(r) = g.rects.get(&it.eid) {
                    let label = if b.label.is_empty() { String::new() } else { format!("[{}]", shown(&b.label)) };
                    out.push(Divider { y: r.y0, label });
                }
            }
            _ => {}
        }
    }
    out
}

/// Messages, notes and number badges.
#[allow(clippy::too_many_arguments)]
fn draw_rows(
    m: &Sequence,
    g: &Geometry,
    cx: &SceneContext<'_>,
    theme: &alp_render::mermaid_theme::Theme,
    scene: &mut Scene,
    visible: &dyn Fn(ElementId) -> bool,
    shift: &dyn Fn(ElementId) -> Vec2,
    depths: &HashMap<ElementId, (usize, usize)>,
) {
    let tm = cx.measurer;
    let mut auto: Option<(f64, f64)> = None;
    for it in &m.items {
        match &it.kind {
            ItemKind::Autonumber(args) => {
                auto = match args.as_slice() {
                    [a] if a == "off" => None,
                    [] => Some((1.0, 1.0)),
                    [a] => Some((parse_num(a), 1.0)),
                    [a, b, ..] => Some((parse_num(a), parse_num(b))),
                };
            }
            ItemKind::Message(msg) => {
                let number = auto.map(|(v, step)| {
                    auto = Some((v + step, step));
                    number_text(v)
                });
                let (true, Some(route)) = (visible(it.eid), g.routes.get(&it.eid)) else {
                    continue;
                };
                let d = shift(it.eid);
                let mut pts: Vec<Point> = route.iter().map(|p| *p + d).collect();
                if cx.lod != Lod::Plain && msg.from != msg.to && pts.len() >= 2 {
                    let (df, dt) = depths.get(&it.eid).copied().unwrap_or((0, 0));
                    attach_to_bars(&mut pts, (df, dt), (msg.from_c, msg.to_c));
                }
                let style = MessageStyle {
                    dotted: msg.arrow.dotted,
                    start: marker_of(msg.arrow.start),
                    end: marker_of(msg.arrow.end),
                    start_central: msg.from_c,
                    end_central: msg.to_c,
                };
                let text = shown(&msg.text);
                let label = if cx.lod == Lod::Full { text.as_str() } else { "" };
                let prims = if msg.from == msg.to && pts.len() >= 4 {
                    self_message_prims(pts[0], SELF_W, SELF_H, label, &style, theme, FONT, tm)
                } else if pts.len() >= 2 {
                    message_prims(pts[0], pts[pts.len() - 1], label, &style, theme, FONT, tm)
                } else {
                    Vec::new()
                };
                for p in prims {
                    scene.push(p);
                }
                if cx.lod == Lod::Bars && !text.is_empty() && pts.len() >= 2 {
                    let mid = pts[0].midpoint(pts[pts.len() - 1]);
                    let w = tm.measure(&text, FONT, false).width.min(300.0);
                    let bar = Rect::new(mid.x - w / 2.0, mid.y - 10.0, mid.x + w / 2.0, mid.y - 5.0);
                    let c = theme.sequence.signal_text;
                    scene.push(Prim::Path {
                        path: bar.to_path(0.1),
                        fill: Some(Color(c.0, c.1, c.2, 110)),
                        stroke: None,
                    });
                }
                if let (Some(n), true) = (number, cx.lod != Lod::Plain && pts.len() >= 2) {
                    let dir = if pts[pts.len() - 1].x >= pts[0].x { 1.0 } else { -1.0 };
                    let at = Point::new(pts[0].x + dir * 16.0, pts[0].y);
                    for p in number_badge_prims(at, &n, theme, FONT, tm) {
                        scene.push(p);
                    }
                }
            }
            ItemKind::Note(note) => {
                let (true, Some(r)) = (visible(it.eid), g.rects.get(&it.eid)) else {
                    continue;
                };
                let r = cx.preview.get(&it.eid).copied().unwrap_or(*r);
                let label = if cx.lod == Lod::Full { shown(&note.text) } else { String::new() };
                for p in note_prims(r, &label, theme, FONT) {
                    scene.push(p);
                }
            }
            _ => {}
        }
    }
}

/// Moves the first and last point of a message from the lifeline centres to the edge of the
/// activation bars facing the other end. `depth` is (sender, receiver); `central` marks the ends
/// that keep the lifeline centre (a `()` central connection).
fn attach_to_bars(pts: &mut [Point], depth: (usize, usize), central: (bool, bool)) {
    let n = pts.len();
    let (x0, x1) = (pts[0].x, pts[n - 1].x);
    let right = x1 > x0;
    if !central.0 {
        pts[0].x = activation_edge_x(x0, depth.0, right, BAR, NEST);
    }
    if !central.1 {
        pts[n - 1].x = activation_edge_x(x1, depth.1, !right, BAR, NEST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_into_new_bar_ends_on_its_near_edge() {
        let mut pts = [Point::new(0.0, 5.0), Point::new(100.0, 5.0)];
        attach_to_bars(&mut pts, (0, 1), (false, false));
        assert_eq!(pts[0].x, 0.0);
        assert_eq!(pts[1].x, 100.0 - BAR / 2.0);
    }

    #[test]
    fn nested_bar_adds_nest_and_depth_zero_is_unchanged() {
        let mut pts = [Point::new(100.0, 5.0), Point::new(0.0, 5.0)];
        // Going left: the receiver's facing edge is the right-hand one, shifted by the nesting.
        attach_to_bars(&mut pts, (2, 2), (false, false));
        assert_eq!(pts[0].x, 100.0 - BAR / 2.0);
        assert_eq!(pts[1].x, 0.0 + NEST + BAR / 2.0);
        let mut same = [Point::new(0.0, 5.0), Point::new(100.0, 5.0)];
        attach_to_bars(&mut same, (0, 0), (false, false));
        assert_eq!((same[0].x, same[1].x), (0.0, 100.0));
    }

    #[test]
    fn central_ends_keep_the_lifeline_centre() {
        let mut pts = [Point::new(0.0, 5.0), Point::new(100.0, 5.0)];
        attach_to_bars(&mut pts, (1, 1), (true, false));
        assert_eq!(pts[0].x, 0.0);
        assert_eq!(pts[1].x, 100.0 - BAR / 2.0);
    }
}

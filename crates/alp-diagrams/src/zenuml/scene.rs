//! ZenUML scene builder (`DiagramKind::build_scene`): the model and the computed geometry in,
//! drawable primitives out. Lifelines and activation bars are drawn from the item list and the
//! rectangles; nothing else is stored. Drawing is shared with Sequence through
//! `alp_render::lifeline`.

use super::layout::{cond_text, lifeline_bottom, message_text, shape_of, FONT, SELF_H, SELF_W};
use super::model::{ItemKind, Zenuml};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_render::basic_shapes::circle;
use alp_render::edge::Marker;
use alp_render::lifeline::{
    activation_edge_x, activation_prims, fragment_prims, lifeline_prims, message_prims, participant_prims,
    self_message_prims, Divider, MessageStyle,
};
use alp_render::mermaid_theme::Theme;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Vec2};
use std::collections::HashMap;

/// Width of an activation bar.
const BAR: f64 = 10.0;
/// Horizontal shift of a nested activation bar.
const NEST: f64 = 4.0;
/// Radius of the dot that starts the implicit caller's lifeline.
const STARTER_DOT: f64 = 4.0;

/// How a message of this kind is drawn.
fn style_of(kind: &ItemKind) -> MessageStyle {
    let (dotted, end) = match kind {
        ItemKind::Async(_) => (false, Marker::OpenArrow),
        ItemKind::Return(_) => (true, Marker::OpenArrow),
        _ => (false, Marker::Arrow),
    };
    MessageStyle { dotted, start: Marker::None, end, start_central: false, end_central: false }
}

/// An activation bar: participant, nesting level and vertical extent.
struct Bar {
    p: usize,
    level: usize,
    y0: f64,
    y1: f64,
}

/// The activation depth of the two ends of a message, by item index: (sender, receiver). The
/// receiver's count includes the bar the message itself opens.
type Depths = HashMap<usize, (usize, usize)>;

/// The activation bars: a message with a block activates its receiver down to the last row of
/// the block. Also the activation depth at both ends of every message.
fn bars(m: &Zenuml, g: &Geometry, shift: &dyn Fn(ElementId) -> Vec2) -> (Vec<Bar>, Depths) {
    let mut out = Vec::new();
    let mut depths = Depths::new();
    let mut stack: Vec<Option<(usize, usize, f64)>> = Vec::new();
    let mut active = vec![0usize; m.participants.len()];
    let mut last_y = 0.0f64;
    for (i, it) in m.items.iter().enumerate() {
        if let Some(r) = g.rects.get(&it.eid) {
            last_y = last_y.max(r.y1 + shift(it.eid).y);
        }
        if matches!(it.kind, ItemKind::Close) {
            if let Some(Some((p, level, y0))) = stack.pop() {
                active[p] = active[p].saturating_sub(1);
                out.push(Bar { p, level, y0, y1: last_y.max(y0 + 14.0) });
            }
            continue;
        }
        let ends = m.ends.get(i).copied().flatten();
        if !it.opens() {
            if let (true, Some((from, to))) = (it.is_message(), ends) {
                depths.insert(i, (active[from], active[to]));
            }
            continue;
        }
        let from_depth = ends.map_or(0, |(from, _)| active[from]);
        let bar = match (&it.kind, m.ends.get(i).copied().flatten(), g.routes.get(&it.eid)) {
            (ItemKind::Sync(_) | ItemKind::Create(_), Some((_, to)), Some(route)) if !route.is_empty() => {
                let y = route[0].y + shift(it.eid).y;
                let level = active[to];
                active[to] += 1;
                Some((to, level, y))
            }
            _ => None,
        };
        if let (true, Some((_, to))) = (it.is_message(), ends) {
            depths.insert(i, (from_depth, active[to]));
        }
        stack.push(bar);
    }
    (out, depths)
}

/// Build the scene.
pub fn build_scene(m: &Zenuml, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = cx.theme();
    let mut scene = Scene::new();
    if m.participants.is_empty() {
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
    draw_frames(m, g, cx, &theme, &mut scene, &visible);
    let (bars, depths) = bars(m, g, &shift);
    if !plain {
        for part in &m.participants {
            let Some(r) = g.rects.get(&part.eid) else { continue };
            let x = r.center().x;
            for pr in lifeline_prims(x, r.y1, bottom, &theme) {
                scene.push(pr);
            }
            if part.is_starter() {
                scene.push(Prim::Path {
                    path: circle(Point::new(x, r.y1), STARTER_DOT),
                    fill: Some(theme.sequence.actor_line),
                    stroke: None,
                });
            }
        }
        for b in &bars {
            let Some(r) = g.rects.get(&m.participants[b.p].eid) else { continue };
            let x = r.center().x + NEST * b.level as f64;
            for pr in activation_prims(x, b.y0, b.y1, BAR, &theme) {
                scene.push(pr);
            }
        }
    }
    // Headers (the implicit caller has none).
    for part in m.participants.iter().filter(|p| !p.is_starter()) {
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
            for pr in participant_prims(shape_of(part), r, part.label(), &theme, FONT) {
                scene.push(pr);
            }
        }
    }
    draw_rows(m, g, cx, &theme, &mut scene, &visible, &shift, &depths);
    scene
}

/// Fragment frames, in source order (outer frames first).
fn draw_frames(
    m: &Zenuml,
    g: &Geometry,
    cx: &SceneContext<'_>,
    theme: &Theme,
    scene: &mut Scene,
    visible: &dyn Fn(ElementId) -> bool,
) {
    for (i, it) in m.items.iter().enumerate() {
        let ItemKind::Open(f) = &it.kind else { continue };
        let (true, Some(r)) = (visible(it.eid), g.rects.get(&it.eid)) else {
            continue;
        };
        let rect = cx.preview.get(&it.eid).copied().unwrap_or(*r);
        let dividers = branch_dividers(m, g, i);
        let cond = cond_text(f.cond.as_deref());
        // The condition sits right after the keyword tab, not centred: the centre of a frame is
        // where a lifeline and its activation bar run.
        let bare: Vec<Divider> = dividers.iter().map(|d| Divider { y: d.y, label: String::new() }).collect();
        for p in fragment_prims(rect, &f.kw, "", &bare, theme, FONT, cx.measurer) {
            scene.push(p);
        }
        // Branch labels (`else`, `catch`) also start at the left edge, clear of the lifelines.
        for d in dividers.iter().filter(|d| d.y.is_finite() && !d.label.is_empty()) {
            let r = rect.abs();
            let th = (FONT * 1.6).max(1.0);
            let w = cx.measurer.measure(&d.label, FONT, true).width;
            scene.push(Prim::Text {
                center: Point::new(r.x0 + 8.0 + w / 2.0, d.y.clamp(r.y0, r.y1) + th / 2.0),
                text: d.label.clone(),
                size: FONT,
                color: theme.sequence.loop_text,
                bold: true,
            });
        }
        if !cond.is_empty() {
            let r = rect.abs();
            let th = (FONT * 1.6).max(1.0);
            let tab = (cx.measurer.measure(&f.kw, FONT, false).width + 16.0).max(50.0).min(r.width());
            let w = cx.measurer.measure(&cond, FONT, true).width;
            scene.push(Prim::Text {
                center: Point::new(r.x0 + tab + 8.0 + w / 2.0, r.y0 + th / 2.0),
                text: cond,
                size: FONT,
                color: theme.sequence.loop_text,
                bold: true,
            });
        }
    }
}

/// The dividers of the fragment opened at `open`: its direct branches.
fn branch_dividers(m: &Zenuml, g: &Geometry, open: usize) -> Vec<Divider> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    for it in &m.items[open..] {
        match &it.kind {
            ItemKind::Close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            ItemKind::Branch(b) if depth == 1 => {
                if let Some(r) = g.rects.get(&it.eid) {
                    let cond = cond_text(b.cond.as_deref());
                    let label = if cond.is_empty() { b.word.text().to_owned() } else { format!("{} {cond}", b.word.text()) };
                    out.push(Divider { y: r.y0, label });
                }
            }
            _ if it.opens() => depth += 1,
            _ => {}
        }
    }
    out
}

/// Messages.
#[allow(clippy::too_many_arguments)]
fn draw_rows(
    m: &Zenuml,
    g: &Geometry,
    cx: &SceneContext<'_>,
    theme: &Theme,
    scene: &mut Scene,
    visible: &dyn Fn(ElementId) -> bool,
    shift: &dyn Fn(ElementId) -> Vec2,
    depths: &Depths,
) {
    let tm = cx.measurer;
    for (i, it) in m.items.iter().enumerate() {
        if !it.is_message() {
            continue;
        }
        let (true, Some(route)) = (visible(it.eid), g.routes.get(&it.eid)) else {
            continue;
        };
        let d = shift(it.eid);
        let mut pts: Vec<Point> = route.iter().map(|p| *p + d).collect();
        let style = style_of(&it.kind);
        let text = message_text(it);
        let label = if cx.lod == Lod::Full { text.as_str() } else { "" };
        let selfie = m.ends.get(i).copied().flatten().is_some_and(|(a, b)| a == b);
        if !selfie && cx.lod != Lod::Plain && pts.len() >= 2 {
            attach_to_bars(&mut pts, depths.get(&i).copied().unwrap_or((0, 0)));
        }
        let prims = if selfie && pts.len() >= 4 {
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
    }
}

/// Moves the first and last point of a message from the lifeline centres to the edge of the
/// activation bars facing the other end. `depth` is (sender, receiver).
fn attach_to_bars(pts: &mut [Point], depth: (usize, usize)) {
    let n = pts.len();
    let (x0, x1) = (pts[0].x, pts[n - 1].x);
    let right = x1 > x0;
    pts[0].x = activation_edge_x(x0, depth.0, right, BAR, NEST);
    pts[n - 1].x = activation_edge_x(x1, depth.1, !right, BAR, NEST);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_into_new_bar_ends_on_its_near_edge() {
        let mut pts = [Point::new(0.0, 5.0), Point::new(100.0, 5.0)];
        attach_to_bars(&mut pts, (0, 1));
        assert_eq!(pts[0].x, 0.0);
        assert_eq!(pts[1].x, 100.0 - BAR / 2.0);
    }

    #[test]
    fn nested_bar_adds_nest() {
        let mut pts = [Point::new(100.0, 5.0), Point::new(0.0, 5.0)];
        attach_to_bars(&mut pts, (2, 2));
        assert_eq!(pts[0].x, 100.0 - BAR / 2.0);
        assert_eq!(pts[1].x, NEST + BAR / 2.0);
    }
}

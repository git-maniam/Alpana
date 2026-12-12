//! Layout and drawing of the Cynefin framework: four fixed quadrants and the confusion centre.

use super::grammar::{nk, CynItem, Cynefin};
use crate::linedoc::ui::{filled, text, unquote};
use crate::linedoc::LineModel;
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, RoundedRect, Shape};

const BOX_W: f64 = 360.0;
const BOX_H: f64 = 240.0;
const GAP: f64 = 10.0;
const FONT: f64 = 14.0;

/// Region of a domain.
pub(super) fn region(name: &str) -> Rect {
    let (col, row) = match name {
        "complex" => (0.0, 0.0),
        "complicated" => (1.0, 0.0),
        "chaotic" => (0.0, 1.0),
        "clear" => (1.0, 1.0),
        _ => {
            let c = Point::new(BOX_W + GAP / 2.0, BOX_H + GAP / 2.0);
            return Rect::new(c.x - 80.0, c.y - 60.0, c.x + 80.0, c.y + 60.0);
        }
    };
    Rect::new(
        col * (BOX_W + GAP),
        row * (BOX_H + GAP),
        col * (BOX_W + GAP) + BOX_W,
        row * (BOX_H + GAP) + BOX_H,
    )
}

/// The domain statement whose region holds `p` (confusion wins in the middle).
pub(super) fn domain_at(doc: &LineModel<Cynefin>, _geo: &Geometry, p: Point) -> Option<ElementId> {
    let mut names: Vec<&str> = vec!["confusion", "complex", "complicated", "chaotic", "clear"];
    names.retain(|n| region(n).contains(p));
    let name = names.first()?;
    doc.statements()
        .find(|e| matches!(&e.item, CynItem::Domain(d) if d == name))
        .map(|e| e.id)
}

pub(super) fn layout(doc: &LineModel<Cynefin>, _opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    let mut shown: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        match &e.item {
            CynItem::Domain(d) => {
                let r = region(d);
                g.rects.insert(e.id, Rect::new(r.x0, r.y0, r.x1, r.y0 + 30.0));
            }
            CynItem::Item(_) => {
                let Some(p) = doc.parent_of(i) else { continue };
                let CynItem::Domain(d) = &doc.entries[p].item else { continue };
                let r = region(d);
                let k = shown.entry(p).or_insert(0);
                let limit = if d == "confusion" { 3 } else { 6 };
                if *k < limit {
                    let y = r.y0 + 40.0 + *k as f64 * 30.0;
                    let inset = if d == "confusion" { 30.0 } else { 20.0 };
                    g.rects.insert(e.id, Rect::new(r.x0 + inset, y, r.x1 - inset, y + 24.0));
                }
                *k += 1;
            }
            CynItem::Transition { from, to, .. } => {
                let (a, b) = (region(from).center(), region(to).center());
                let m = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                g.rects.insert(e.id, Rect::new(m.x - 60.0, m.y - 11.0, m.x + 60.0, m.y + 11.0));
            }
            CynItem::Title(_) => {
                g.rects.insert(e.id, Rect::new(0.0, -44.0, 2.0 * BOX_W + GAP, -10.0));
            }
            CynItem::Header(_) => {}
        }
    }
    g
}

pub(super) fn build_scene(doc: &LineModel<Cynefin>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let present = |n: &str| doc.statements().any(|e| matches!(&e.item, CynItem::Domain(d) if d == n));
    let hue = |n: &str| match n {
        "complex" => 0,
        "complicated" => 3,
        "chaotic" => 6,
        "clear" => 9,
        _ => 1,
    };
    for name in ["complex", "complicated", "chaotic", "clear"] {
        let r = region(name);
        let c = th.c_scale[hue(name)];
        let fill = Color(c.0, c.1, c.2, if present(name) { 90 } else { 30 });
        sc.push(filled(RoundedRect::from_rect(r, 14.0).to_path(0.1), fill, th.node_stroke, 1.5));
        sc.push(text(Point::new(r.x0 + 14.0 + cx.measurer.measure(name, FONT + 2.0, true).width / 2.0, r.y0 + 18.0), name, FONT + 2.0, th.text, true));
    }
    let r = region("confusion");
    let c = th.c_scale[hue("confusion")];
    sc.push(filled(
        kurbo::Ellipse::from_rect(r).to_path(0.1),
        Color(c.0, c.1, c.2, if present("confusion") { 170 } else { 70 }),
        th.node_stroke,
        1.5,
    ));
    sc.push(text(Point::new(r.center().x, r.y0 + 16.0), "confusion", FONT, th.text, true));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied();
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        match &e.item {
            CynItem::Item(t) => {
                if let Some(r) = rect_of(e.id) {
                    sc.push(filled(RoundedRect::from_rect(r, 6.0).to_path(0.1), th.node_fill, th.node_stroke, 1.0));
                    sc.push(text(r.center(), t, FONT - 1.0, th.text, false));
                }
            }
            CynItem::Transition { from, to, label } => {
                let (a, b) = (region(from).center(), region(to).center());
                let mut p = BezPath::new();
                p.move_to(a);
                p.line_to(b);
                sc.push(Prim::Path { path: p, fill: None, stroke: Some(Stroke { color: th.line, width: 2.0, dash: Some((6.0, 4.0)) }) });
                // Arrow head at the target.
                let d = (b - a).normalize();
                let tip = b - d * 40.0;
                let n = kurbo::Vec2::new(-d.y, d.x);
                let mut h = BezPath::new();
                h.move_to(tip);
                h.line_to(tip - d * 12.0 + n * 6.0);
                h.line_to(tip - d * 12.0 - n * 6.0);
                h.close_path();
                sc.push(Prim::Path { path: h, fill: Some(th.line), stroke: None });
                if let (Some(l), Some(r)) = (label, rect_of(e.id)) {
                    sc.push(filled(RoundedRect::from_rect(r, 8.0).to_path(0.1), th.label_bg, th.line, 1.0));
                    sc.push(text(r.center(), l, FONT - 2.0, th.text, false));
                }
            }
            CynItem::Title(t) => {
                if let Some(r) = rect_of(e.id) {
                    sc.push(text(r.center(), unquote(t), 20.0, th.title, true));
                }
            }
            CynItem::Domain(d) if doc.subtree_end(i) > i + 1 && d == "confusion" => {
                let n = doc.subtree_end(i) - i - 1;
                if n > 3 {
                    sc.push(text(Point::new(region(d).center().x, region(d).y1 - 14.0), &format!("+{} more", n - 3), FONT - 2.0, th.text, false));
                }
            }
            _ => {}
        }
    }
    let _ = nk::ITEM;
    sc
}

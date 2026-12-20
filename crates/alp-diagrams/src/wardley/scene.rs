//! Layout, drawing and canvas gestures of the Wardley map: dragging writes the coordinates.

use super::grammar::{clamp01, nk, WItem, Wardley};
use crate::linedoc::ui::{filled, text, unquote};
use crate::linedoc::LineModel;
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, RoundedRect, Shape, Vec2};

const X0: f64 = 80.0;
const Y0: f64 = 50.0;
const FONT: f64 = 13.0;

/// The canvas size from the `size [w, h]` statement.
pub(super) fn frame(doc: &LineModel<Wardley>) -> (f64, f64) {
    for e in doc.statements() {
        if let WItem::Size(s) = &e.item {
            let nums: Vec<f64> = s
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .filter_map(|x| x.trim().parse().ok())
                .collect();
            if let [w, h] = nums[..] {
                return (w.clamp(400.0, 2400.0) - 100.0, h.clamp(300.0, 2000.0) - 120.0);
            }
        }
    }
    (900.0, 540.0)
}

pub(super) fn to_point(doc: &LineModel<Wardley>, vis: f64, evo: f64) -> Point {
    let (w, h) = frame(doc);
    Point::new(X0 + evo * w, Y0 + (1.0 - vis) * h)
}

pub(super) fn from_point(doc: &LineModel<Wardley>, p: Point) -> (f64, f64) {
    let (w, h) = frame(doc);
    (clamp01(1.0 - (p.y - Y0) / h), clamp01((p.x - X0) / w))
}

/// Visibility of the component named `name` (a pipeline member uses its pipeline's component).
fn vis_of(doc: &LineModel<Wardley>, name: &str) -> Option<f64> {
    doc.statements().find_map(|e| match &e.item {
        WItem::Node { name: n, vis: Some(v), kw, .. } if (kw == "component" || kw == "anchor") && unquote(n) == name => Some(*v),
        _ => None,
    })
}

/// Where the statement at `i` sits, as a point.
fn point_of(doc: &LineModel<Wardley>, i: usize) -> Option<Point> {
    match &doc.entries[i].item {
        WItem::Node { vis: Some(v), evo, .. } => Some(to_point(doc, *v, *evo)),
        WItem::Node { vis: None, evo, .. } => {
            let p = doc.parent_of(i)?;
            let v = vis_of(doc, &doc.entries[p].item.plain_name()?)?;
            Some(to_point(doc, v, *evo))
        }
        WItem::Annotation { vis, evo, .. } | WItem::Annotations { vis, evo } => Some(to_point(doc, *vis, *evo)),
        WItem::Evolve { name, target, .. } => Some(to_point(doc, vis_of(doc, unquote(name))?, *target)),
        _ => None,
    }
}

fn node_by_name(doc: &LineModel<Wardley>, name: &str) -> Option<usize> {
    doc.entries.iter().enumerate().skip(1).find_map(|(i, e)| match &e.item {
        WItem::Node { name: n, kw, .. } if (kw == "component" || kw == "anchor") && unquote(n) == name => Some(i),
        _ => None,
    })
}

pub(super) fn layout(doc: &LineModel<Wardley>, opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    let (w, _) = frame(doc);
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        match &e.item {
            WItem::Node { kw, name, .. } => {
                let Some(p) = point_of(doc, i) else { continue };
                let r = if matches!(kw.as_str(), "note" | "accelerator" | "deaccelerator") {
                    let tw = opts.measurer.measure(unquote(name), FONT, false).width + 24.0;
                    Rect::new(p.x - tw / 2.0, p.y - 13.0, p.x + tw / 2.0, p.y + 13.0)
                } else {
                    Rect::new(p.x - 12.0, p.y - 12.0, p.x + 12.0, p.y + 12.0)
                };
                g.rects.insert(e.id, r);
            }
            WItem::Evolve { .. } | WItem::Annotation { .. } | WItem::Annotations { .. } => {
                if let Some(p) = point_of(doc, i) {
                    g.rects.insert(e.id, Rect::new(p.x - 11.0, p.y - 11.0, p.x + 11.0, p.y + 11.0));
                }
            }
            WItem::PipeOpen(n) => {
                let end = doc.subtree_end(i);
                let pts: Vec<Point> = (i + 1..end).filter_map(|j| point_of(doc, j)).collect();
                if let (Some(v), false) = (vis_of(doc, unquote(n)), pts.is_empty()) {
                    let y = to_point(doc, v, 0.0).y;
                    let (a, b) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
                    g.rects.insert(e.id, Rect::new(a - 16.0, y - 18.0, b + 16.0, y + 18.0));
                }
            }
            WItem::Link { from, to, .. } => {
                let pa = node_by_name(doc, unquote(from)).and_then(|k| point_of(doc, k));
                let pb = node_by_name(doc, unquote(to)).and_then(|k| point_of(doc, k));
                if let (Some(a), Some(b)) = (pa, pb) {
                    let m = a.midpoint(b);
                    g.rects.insert(e.id, Rect::new(m.x - 9.0, m.y - 9.0, m.x + 9.0, m.y + 9.0));
                }
            }
            WItem::Title(_) => {
                g.rects.insert(e.id, Rect::new(X0 + w / 2.0 - 220.0, 8.0, X0 + w / 2.0 + 220.0, 38.0));
            }
            _ => {}
        }
    }
    // The whole map frame with its axis labels, so fit-to-view shows all of it.
    let (_, h) = frame(doc);
    g.extent = Some(Rect::new(X0 - 40.0, 0.0, X0 + w + 40.0, Y0 + h + 50.0));
    g
}

fn arrow(sc: &mut Scene, a: Point, b: Point, stroke: Stroke, head_at_end: bool, head_at_start: bool) {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    sc.push(Prim::Path { path: p, fill: None, stroke: Some(stroke) });
    let d = (b - a).normalize();
    let n = Vec2::new(-d.y, d.x);
    let mut head = |tip: Point, dir: Vec2| {
        let mut h = BezPath::new();
        h.move_to(tip);
        h.line_to(tip - dir * 10.0 + n * 5.0);
        h.line_to(tip - dir * 10.0 - n * 5.0);
        h.close_path();
        sc.push(Prim::Path { path: h, fill: Some(stroke.color), stroke: None });
    };
    if head_at_end {
        head(b, d);
    }
    if head_at_start {
        head(a, -d);
    }
}

/// Stage names and boundaries from the `evolution` statement (or the four defaults).
fn stages(doc: &LineModel<Wardley>) -> Vec<(String, f64)> {
    let defaults = || ["Genesis", "Custom Built", "Product", "Commodity"].iter().enumerate().map(|(i, s)| ((*s).to_owned(), (i + 1) as f64 / 4.0)).collect();
    for e in doc.statements() {
        if let WItem::Evolution(s) = &e.item {
            let parts: Vec<&str> = s.split("->").map(str::trim).filter(|p| !p.is_empty()).collect();
            if parts.is_empty() {
                return defaults();
            }
            let n = parts.len() as f64;
            return parts
                .iter()
                .enumerate()
                .map(|(i, p)| match p.split_once('@') {
                    Some((name, b)) => (name.trim().to_owned(), b.trim().parse().unwrap_or((i + 1) as f64 / n)),
                    None => ((*p).to_owned(), (i + 1) as f64 / n),
                })
                .collect();
        }
    }
    defaults()
}

pub(super) fn build_scene(doc: &LineModel<Wardley>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = cx.theme();
    let mut sc = Scene::new();
    let (w, h) = frame(doc);
    let frame_stroke = Stroke { color: th.line, width: 1.5, dash: None };
    let faint = Stroke { color: th.cluster_stroke, width: 1.0, dash: Some((4.0, 4.0)) };
    sc.push(Prim::Path { path: Rect::new(X0, Y0, X0 + w, Y0 + h).to_path(0.1), fill: None, stroke: Some(frame_stroke) });
    let mut prev = 0.0;
    for (name, b) in stages(doc) {
        let b = b.clamp(0.0, 1.0);
        if b < 1.0 {
            let mut p = BezPath::new();
            p.move_to((X0 + b * w, Y0));
            p.line_to((X0 + b * w, Y0 + h));
            sc.push(Prim::Path { path: p, fill: None, stroke: Some(faint) });
        }
        sc.push(text(Point::new(X0 + (prev + b) / 2.0 * w, Y0 + h + 16.0), &name, FONT, th.text, true));
        prev = b;
    }
    sc.push(Prim::RotatedText {
        center: Point::new(X0 - 28.0, Y0 + h / 2.0),
        text: "Visibility".to_owned(),
        size: FONT,
        color: th.text,
        bold: true,
        angle: -std::f64::consts::FRAC_PI_2,
    });
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied();
    let centre = |i: usize| rect_of(doc.entries[i].id).map(|r| r.center());
    let line = Stroke { color: th.line, width: 1.8, dash: None };
    for e in doc.statements() {
        match &e.item {
            WItem::Link { from, to, op, .. } => {
                let (Some(a), Some(b)) = (
                    node_by_name(doc, unquote(from)).and_then(centre),
                    node_by_name(doc, unquote(to)).and_then(centre),
                ) else {
                    continue;
                };
                let d = (b - a).normalize();
                let st = Stroke { dash: (op == "-.->").then_some((6.0, 4.0)), width: if op.starts_with('+') { 3.0 } else { 1.8 }, ..line };
                arrow(&mut sc, a + d * 10.0, b - d * 10.0, st, op.ends_with('>'), op == "+<>");
                if let Some(label) = op.strip_prefix("+'").and_then(|r| r.strip_suffix("'>")) {
                    sc.push(text(a.midpoint(b) + Vec2::new(0.0, -10.0), label, FONT - 1.0, th.text, false));
                }
            }
            WItem::Evolve { name, .. } => {
                if let (Some(a), Some(r)) = (node_by_name(doc, unquote(name)).and_then(centre), rect_of(e.id)) {
                    let red = Stroke { color: th.c_scale[4], width: 2.0, dash: Some((6.0, 4.0)) };
                    let d = (r.center() - a).normalize();
                    arrow(&mut sc, a + d * 12.0, r.center(), red, true, false);
                }
            }
            _ => {}
        }
    }
    let mut legend: Vec<String> = Vec::new();
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        let Some(r) = rect_of(e.id) else { continue };
        match &e.item {
            WItem::Node { kw, name, label, decos, .. } => {
                let nm = unquote(name);
                match kw.as_str() {
                    "component" => {
                        let ring = if decos.contains("(build)") { th.c_scale[0] } else if decos.contains("(buy)") { th.c_scale[3] } else if decos.contains("(outsource)") { th.c_scale[6] } else if decos.contains("(market)") { th.c_scale[9] } else { th.node_stroke };
                        sc.push(filled(Circle::new(r.center(), 7.0).to_path(0.1), th.node_fill, ring, 2.5));
                        if decos.contains("(inertia)") {
                            let mut p = BezPath::new();
                            p.move_to((r.center().x + 13.0, r.center().y - 9.0));
                            p.line_to((r.center().x + 13.0, r.center().y + 9.0));
                            sc.push(Prim::Path { path: p, fill: None, stroke: Some(Stroke { color: th.text, width: 3.0, dash: None }) });
                        }
                    }
                    "anchor" => {
                        sc.push(filled(Circle::new(r.center(), 5.0).to_path(0.1), th.text, th.text, 1.0));
                    }
                    _ => {
                        sc.push(filled(RoundedRect::from_rect(r, 5.0).to_path(0.1), if kw == "note" { th.note_fill } else { th.cluster_fill }, th.node_stroke, 1.0));
                    }
                }
                let off = label.map_or(Vec2::new(0.0, -16.0), |(dx, dy)| Vec2::new(dx, dy - 16.0));
                if matches!(kw.as_str(), "component" | "anchor") {
                    let tw = cx.measurer.measure(nm, FONT, false).width;
                    let _ = i;
                    sc.push(text(r.center() + off + Vec2::new(tw / 2.0 - 6.0 + 12.0, 0.0), nm, FONT, th.text, kw == "anchor"));
                } else {
                    let prefix = if kw == "accelerator" { "» " } else if kw == "deaccelerator" { "« " } else { "" };
                    sc.push(text(r.center(), &format!("{prefix}{nm}"), FONT, th.text, false));
                }
            }
            WItem::Annotation { n, text: t, .. } => {
                sc.push(filled(Circle::new(r.center(), 10.0).to_path(0.1), th.primary, th.node_stroke, 1.0));
                sc.push(text(r.center(), n, FONT - 1.0, th.primary_text, true));
                legend.push(format!("{n}. {}", unquote(t)));
            }
            WItem::Annotations { .. } => {
                sc.push(filled(RoundedRect::from_rect(r, 4.0).to_path(0.1), th.cluster_fill, th.node_stroke, 1.0));
            }
            WItem::PipeOpen(_) => {
                sc.push(Prim::Path { path: RoundedRect::from_rect(r, 8.0).to_path(0.1), fill: None, stroke: Some(Stroke { color: th.line, width: 1.5, dash: Some((5.0, 3.0)) }) });
            }
            WItem::Title(t) => sc.push(text(r.center(), unquote(t), 20.0, th.title, true)),
            _ => {}
        }
    }
    if let Some(r) = doc.statements().find(|e| matches!(e.item, WItem::Annotations { .. })).and_then(|e| rect_of(e.id)) {
        for (k, l) in legend.iter().enumerate() {
            let w = cx.measurer.measure(l, FONT - 1.0, false).width;
            sc.push(text(Point::new(r.x1 + 8.0 + w / 2.0, r.center().y + k as f64 * 18.0), l, FONT - 1.0, th.text, false));
        }
    }
    sc
}

pub(super) fn placement_command(
    doc: &LineModel<Wardley>,
    _geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let i = doc.index_of(id)?;
    let (vis, evo) = from_point(doc, rect.center());
    let set = |k: &str, v: f64| ModelCommand::SetProperty { ids: vec![id], key: k.to_owned(), value: PropValue::Num(v) };
    match &doc.entries[i].item {
        WItem::Node { vis: Some(v0), evo: e0, .. } | WItem::Annotation { vis: v0, evo: e0, .. } | WItem::Annotations { vis: v0, evo: e0 } => {
            let mut cmds = Vec::new();
            if (vis - v0).abs() > 0.004 {
                cmds.push(set("vis", vis));
            }
            if (evo - e0).abs() > 0.004 {
                cmds.push(set("evo", evo));
            }
            match cmds.len() {
                0 => None,
                1 => cmds.pop(),
                _ => Some(ModelCommand::Batch(cmds)),
            }
        }
        WItem::Node { vis: None, evo: e0, .. } => ((evo - e0).abs() > 0.004).then(|| set("evo", evo)),
        WItem::Evolve { target, .. } => ((evo - target).abs() > 0.004).then(|| set("evo", evo)),
        _ => None,
    }
}

pub(super) fn slot_command(
    doc: &LineModel<Wardley>,
    geometry: &Geometry,
    cmd: &ModelCommand,
    at: Point,
) -> Option<ModelCommand> {
    let ModelCommand::AddElement { kind, id_hint, props, parent } = cmd else { return None };
    let (vis, evo) = from_point(doc, at);
    let mut props = props.clone();
    props.retain(|(k, _)| k != "vis" && k != "evo" && k != "name");
    match kind.0.as_str() {
        nk::COMPONENT | nk::ANCHOR | nk::NOTE | nk::ACCELERATOR | nk::DEACCELERATOR | nk::ANNOTATION => {
            props.push(("vis".to_owned(), PropValue::Num(vis)));
            props.push(("evo".to_owned(), PropValue::Num(evo)));
        }
        nk::EVOLVE | nk::PIPELINE => {
            let hit = doc.statements().find(|e| {
                matches!(&e.item, WItem::Node { kw, .. } if kw == "component") && geometry.rects.get(&e.id).is_some_and(|r| r.contains(at))
            })?;
            props.push(("name".to_owned(), PropValue::Str(hit.item.plain_name()?)));
        }
        _ => return None,
    }
    Some(ModelCommand::AddElement {
        kind: kind.clone(),
        id_hint: id_hint.clone(),
        props,
        parent: *parent,
    })
}

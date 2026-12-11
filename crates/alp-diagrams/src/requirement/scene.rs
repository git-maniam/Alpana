//! Requirement scene builder (`DiagramKind::build_scene`): model plus geometry in, drawable
//! primitives out. A box shows the «type», the bold name and the field lines; the risk is an
//! outlined pill. Every relation is a dashed line with an arrow at its destination, except
//! `contains`, which has a circled plus at its source; the label is `«relation»`.

use super::model::{Node, NodeKind, Requirement};
use super::syntax::{canon_risk, Key};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_mermaid_common::text::display_text;
use alp_render::basic_shapes::rounded_rect;
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::{self as mt, Css, Paint, Theme};
use alp_render::text::TextMeasurer;
use alp_render::uml::{BoxLine, Compartments};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Size};

/// Box text size in px.
pub const FONT: f64 = 14.0;
/// Padding inside boxes.
pub const PAD: f64 = 10.0;
/// Relation label text size.
pub const LABEL_FONT: f64 = 12.0;
/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
const LINE: f64 = 1.3;
/// Smallest width of a box.
const MIN_WIDTH: f64 = 120.0;
/// Characters per line before long text wraps.
const WRAP: usize = 36;
/// Height of the risk pill row and of the pill itself.
const PILL_ROW: f64 = 26.0;
const PILL_H: f64 = 18.0;
const PILL_FONT: f64 = 11.0;

/// The words above the name: `«Functional Requirement»`.
fn type_label(n: &Node) -> String {
    let t = match n.kind {
        NodeKind::Element => "Element".to_owned(),
        NodeKind::Requirement => {
            let kw = n.type_name();
            let mut out = String::new();
            for (i, c) in kw.chars().enumerate() {
                if i == 0 {
                    out.extend(c.to_uppercase());
                } else {
                    if c.is_uppercase() {
                        out.push(' ');
                    }
                    out.push(c);
                }
            }
            out
        }
    };
    format!("\u{ab}{t}\u{bb}")
}

/// Break `text` at spaces so no line is much longer than [`WRAP`] characters.
fn wrap(text: &str) -> String {
    let mut out = String::new();
    for (i, para) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut len = 0;
        for (j, w) in para.split(' ').enumerate() {
            let wl = w.chars().count();
            if j > 0 && len + 1 + wl > WRAP {
                out.push('\n');
                len = 0;
            } else if j > 0 {
                out.push(' ');
                len += 1;
            }
            out.push_str(w);
            len += wl;
        }
    }
    out
}

fn risk_of(n: &Node) -> Option<String> {
    n.value(Key::Risk).map(|r| canon_risk(r).unwrap_or(r).to_owned())
}

/// The box a node draws as, without the risk pill.
pub fn compartments(n: &Node) -> Compartments {
    let header = vec![BoxLine::new(type_label(n)), BoxLine::bold(display_text(&n.name))];
    let mut lines = Vec::new();
    let mut field = |label: &str, key: Key, text: bool| {
        if let Some(v) = n.value(key) {
            let v = display_text(v);
            lines.push(BoxLine::new(format!("{label}: {}", if text { wrap(&v) } else { v })));
        }
    };
    match n.kind {
        NodeKind::Requirement => {
            field("Id", Key::Id, false);
            field("Text", Key::Text, true);
            field("Verification", Key::Verify, false);
        }
        NodeKind::Element => {
            field("Type", Key::Type, false);
            field("Doc Ref", Key::DocRef, true);
        }
    }
    Compartments { header, sections: if lines.is_empty() { Vec::new() } else { vec![lines] } }
}

/// Size a node box needs.
pub fn node_size(n: &Node, m: &dyn TextMeasurer) -> Size {
    let s = compartments(n).size(m, FONT, PAD);
    let pill = if risk_of(n).is_some() { PILL_ROW } else { 0.0 };
    Size::new(s.width.max(MIN_WIDTH), s.height + pill)
}

/// Size of a relation label (`«contains»`).
pub fn label_size(rel: &str, m: &dyn TextMeasurer) -> Option<Size> {
    let s = m.measure(&rel_label(rel), LABEL_FONT, false);
    Some(Size::new(s.width + 8.0, s.height + 4.0))
}

fn rel_label(rel: &str) -> String {
    format!("\u{ab}{}\u{bb}", rel.to_ascii_lowercase())
}

/// The CSS of `name`: the `default` class, its class mark, assigned classes, then `style`s.
fn css_for(m: &Requirement, name: &str, own: Option<&str>) -> Css {
    let mut css = Css::default();
    let defs = |css: &mut Css, class: &str| {
        for cd in m.class_defs.iter().filter(|cd| cd.names.iter().any(|n| n == class)) {
            css.merge(&mt::parse_css(&cd.css));
        }
    };
    defs(&mut css, "default");
    let assigned = m.class_assigns.iter().filter(|a| a.targets.iter().any(|(t, _)| t == name)).map(|a| a.class.as_str());
    for c in own.into_iter().chain(assigned) {
        defs(&mut css, c);
    }
    for s in m.styles.iter().filter(|s| s.target.0 == name) {
        css.merge(&mt::parse_css(&s.css));
    }
    css
}

fn text_prims(text: &str, center: Point, size: f64, color: Color) -> Vec<Prim> {
    let lines: Vec<&str> = text.split('\n').collect();
    let h = size * LINE;
    let top = center.y - h * lines.len() as f64 / 2.0;
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .map(|(i, l)| Prim::Text {
            center: Point::new(center.x, top + h * (i as f64 + 0.5)),
            text: (*l).to_string(),
            size,
            color,
            bold: false,
        })
        .collect()
}

fn midpoint(route: &[Point]) -> Point {
    let total: f64 = route.windows(2).map(|w| (w[1] - w[0]).hypot()).sum();
    let mut left = total / 2.0;
    for w in route.windows(2) {
        let l = (w[1] - w[0]).hypot();
        if l >= left && l > 0.0 {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    route[route.len() / 2]
}

fn boundary(r: Rect, toward: Point) -> Point {
    let c = r.center();
    let d = toward - c;
    if d.hypot() < 1e-9 {
        return c;
    }
    let sx = if d.x.abs() > 1e-9 { (r.width() / 2.0) / d.x.abs() } else { f64::INFINITY };
    let sy = if d.y.abs() > 1e-9 { (r.height() / 2.0) / d.y.abs() } else { f64::INFINITY };
    c + d * sx.min(sy).min(1.0)
}

/// The polyline of a relation: the laid-out route, or a straight line between the end rectangles
/// when an end is being dragged or no route exists.
fn route_of(m: &Requirement, g: &Geometry, cx: &SceneContext<'_>, r: &super::model::Relation) -> Vec<Point> {
    let (a, b) = (m.resolve(&r.from), m.resolve(&r.to));
    let moved = [a, b].iter().flatten().any(|id| cx.preview.contains_key(id));
    if !moved {
        if let Some(route) = g.routes.get(&r.eid).filter(|p| p.len() >= 2) {
            return route.clone();
        }
    }
    let rect = |id: Option<ElementId>| id.and_then(|i| cx.preview.get(&i).or_else(|| g.rects.get(&i)).copied());
    match (rect(a), rect(b)) {
        (Some(ra), Some(rb)) if a != b => vec![boundary(ra, rb.center()), boundary(rb, ra.center())],
        (Some(ra), _) if a == b => super::layout::self_loop(ra),
        _ => Vec::new(),
    }
}

/// Build the scene of `m` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(m: &Requirement, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();
    let mut labels: Vec<Prim> = Vec::new();
    for r in &m.relations {
        if !visible(r.eid) {
            continue;
        }
        let route = route_of(m, g, cx, r);
        if route.len() < 2 {
            continue;
        }
        if cx.lod == Lod::Plain {
            scene.push(Prim::Path {
                path: edge::rounded_polyline(&route, 0.0),
                fill: None,
                stroke: Some(Stroke { color: theme.relation, width: 1.0, dash: None }),
            });
            continue;
        }
        let stroke = Stroke { color: theme.relation, width: theme.edge_width, dash: Some((8.0, 6.0)) };
        let contains = r.rel.eq_ignore_ascii_case("contains");
        let (start, end) = if contains { (Marker::CirclePlus, Marker::None) } else { (Marker::None, Marker::Arrow) };
        for p in edge::edge_prims(&route, stroke, start, end, 5.0, theme.requirement_bg) {
            scene.push(p);
        }
        let text = rel_label(&r.rel);
        let at = g.label_pos.get(&r.eid).copied().unwrap_or_else(|| midpoint(&route));
        let size = cx.measurer.measure(&text, LABEL_FONT, false);
        let rect = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
        labels.push(Prim::Path { path: rect.to_path(0.1), fill: Some(theme.label_bg), stroke: None });
        if cx.lod == Lod::Full {
            labels.extend(text_prims(&text, at, LABEL_FONT, theme.text));
        } else {
            let bar = Rect::new(rect.x0 + 2.0, at.y - 2.0, rect.x1 - 2.0, at.y + 2.0);
            labels.push(Prim::Path { path: bar.to_path(0.1), fill: Some(Color(theme.text.0, theme.text.1, theme.text.2, 110)), stroke: None });
        }
    }
    for n in m.nodes.values() {
        if let (true, Some(r)) = (visible(n.eid), rect_of(n.eid)) {
            scene_node(&mut scene, m, n, r, &theme, cx);
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

fn scene_node(scene: &mut Scene, m: &Requirement, n: &Node, r: Rect, t: &Theme, cx: &SceneContext<'_>) {
    let css = css_for(m, &n.name, n.class.as_deref());
    let mut th = *t;
    th.node_fill = t.requirement_bg;
    th.node_stroke = t.requirement_border;
    match css.fill {
        Paint::Unset => {}
        Paint::None => th.node_fill = Color(th.node_fill.0, th.node_fill.1, th.node_fill.2, 0),
        Paint::Color(c) => th.node_fill = c,
    }
    if let Some(c) = css.stroke.or(Some(th.node_stroke)) {
        th.node_stroke = c;
    }
    if let Some(c) = css.color.or(Some(t.text)) {
        th.text = c;
    }
    if let Some(w) = css.stroke_width {
        th.stroke_width = w;
    }
    let risk = risk_of(n);
    let pill_room = if risk.is_some() { PILL_ROW } else { 0.0 };
    let body = Rect::new(r.x0, r.y0, r.x1, (r.y1 - pill_room).max(r.y0));
    for p in compartments(n).prims_with(body, &th, cx.measurer, FONT, PAD, cx.lod) {
        scene.push(p);
    }
    let (true, Some(risk)) = (cx.lod != Lod::Plain, risk) else { return };
    let w = (cx.measurer.measure(&risk, PILL_FONT, false).width + 16.0).min(r.width() - 2.0 * PAD).max(PILL_H);
    let c = Point::new(r.center().x, r.y1 - PILL_ROW / 2.0 - 1.0);
    let pill = Rect::from_center_size(c, Size::new(w, PILL_H));
    scene.push(Prim::Path {
        path: rounded_rect(pill, PILL_H / 2.0),
        fill: None,
        stroke: Some(Stroke { color: th.node_stroke, width: 1.0, dash: None }),
    });
    if cx.lod == Lod::Full {
        for p in text_prims(&risk, c, PILL_FONT, th.text) {
            scene.push(p);
        }
    }
}

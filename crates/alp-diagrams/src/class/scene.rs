//! Class diagram scene builder (`DiagramKind::build_scene`) and the sizes the layout needs.
//!
//! A class is a box of compartments (`uml::Compartments`): «annotation», the bold name (`~T~`
//! drawn as `<T>`), attributes, methods. Relations end in hollow triangles, diamonds, open
//! arrows or lollipops (`edge::Marker`); cardinalities sit at the ends. Notes are
//! `basic_shapes::note` boxes tied to their class with a dashed line. Colours come only from
//! `mermaid_theme`.

use super::lex::{generics_to_angle, is_method};
use super::model::{Class, ClassDiagram, End, Line, Namespace, Note, Relation};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_mermaid_common::text::display_text;
use alp_render::basic_shapes;
use alp_render::edge::{edge_prims, end_label_pos, Marker};
use alp_render::mermaid_theme::{parse_css, theme_for, Css, Theme};
use alp_render::text::TextMeasurer;
use alp_render::uml::{BoxLine, Compartments};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Size};
use std::collections::HashMap;

/// Text size of class boxes.
pub const FONT: f64 = 14.0;
/// Padding of a class box.
pub const PAD: f64 = 8.0;
/// Text size of relation labels and cardinalities.
pub const EDGE_FONT: f64 = 12.0;
/// Text size of namespace titles.
pub const TITLE_FONT: f64 = 14.0;
const LINE: f64 = 1.3;
const MIN_WIDTH: f64 = 80.0;

/// The marker a relation end draws.
pub fn marker(e: End) -> Marker {
    match e {
        End::None => Marker::None,
        End::Inherit => Marker::TriangleHollow,
        End::Compose => Marker::DiamondFilled,
        End::Aggregate => Marker::DiamondHollow,
        End::Depend => Marker::OpenArrow,
        End::Lollipop => Marker::Lollipop,
    }
}

/// The class box: header (annotations, name) and the attribute and method compartments.
pub fn compartments(c: &Class) -> Compartments {
    let mut header: Vec<BoxLine> = c.annotations.iter().map(|a| BoxLine::new(format!("\u{ab}{a}\u{bb}"))).collect();
    let mut name = display_text(c.display_name());
    if let Some(g) = &c.generic {
        name.push_str(&generics_to_angle(&format!("~{g}~")));
    }
    header.push(BoxLine::bold(name));
    let (methods, attrs): (Vec<&String>, Vec<&String>) = c.members.iter().partition(|m| is_method(m));
    let lines = |v: Vec<&String>| v.into_iter().map(|m| BoxLine::new(generics_to_angle(m))).collect();
    Compartments { header, sections: vec![lines(attrs), lines(methods)] }
}

/// Size of a class box.
pub fn class_size(c: &Class, m: &dyn TextMeasurer) -> Size {
    let s = compartments(c).size(m, FONT, PAD);
    Size::new(s.width.max(MIN_WIDTH), s.height)
}

/// Size of a note box.
pub fn note_size(n: &Note, m: &dyn TextMeasurer) -> Size {
    let s = m.measure(&display_text(&n.text), FONT, false);
    Size::new(s.width + 2.0 * PAD + 6.0, s.height + 2.0 * PAD)
}

/// Size of a namespace title (with room below it).
pub fn title_size(n: &Namespace, m: &dyn TextMeasurer) -> Size {
    let s = m.measure(&display_text(n.label.as_deref().unwrap_or(&n.id)), TITLE_FONT, true);
    Size::new(s.width, s.height + 10.0)
}

/// Size of a relation label.
pub fn label_size(r: &Relation, m: &dyn TextMeasurer) -> Option<Size> {
    let l = r.label.as_ref().filter(|l| !l.is_empty())?;
    let s = m.measure(&display_text(l), EDGE_FONT, false);
    Some(Size::new(s.width + 8.0, s.height + 4.0))
}

fn css_for(d: &ClassDiagram, id: &str, mark: Option<&str>) -> Css {
    let mut css = Css::default();
    let mut apply = |names: &mut dyn Iterator<Item = &str>| {
        for n in names {
            for def in d.class_defs.iter().filter(|c| c.names.iter().any(|x| x == n)) {
                css.merge(&parse_css(&def.css));
            }
        }
    };
    apply(&mut std::iter::once("default"));
    apply(&mut mark.into_iter());
    apply(
        &mut d
            .css_classes
            .iter()
            .filter(|c| c.targets.iter().any(|t| t == id))
            .map(|c| c.class.as_str()),
    );
    for s in d.styles.iter().filter(|s| s.target == id) {
        css.merge(&parse_css(&s.css));
    }
    css
}

fn text_prims(text: &str, center: Point, size: f64, color: Color, bold: bool) -> Vec<Prim> {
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
            bold,
        })
        .collect()
}

fn bar(center: Point, w: f64, color: Color) -> Prim {
    let r = Rect::from_center_size(center, Size::new(w.max(6.0), 4.0));
    Prim::Path { path: r.to_path(0.1), fill: Some(Color(color.0, color.1, color.2, 110)), stroke: None }
}

/// The point where the line from the centre of `r` toward `toward` leaves `r`.
pub fn boundary(r: Rect, toward: Point) -> Point {
    let c = r.center();
    let d = toward - c;
    if d.hypot() < 1e-9 {
        return c;
    }
    let sx = if d.x.abs() > 1e-9 { r.width() / 2.0 / d.x.abs() } else { f64::INFINITY };
    let sy = if d.y.abs() > 1e-9 { r.height() / 2.0 / d.y.abs() } else { f64::INFINITY };
    c + d * sx.min(sy).min(1.0)
}

/// A small loop on the right side of `r`, for a relation from a class to itself.
pub fn self_loop(r: Rect) -> Vec<Point> {
    let (x, y) = (r.x1, r.center().y);
    vec![Point::new(x, y - 10.0), Point::new(x + 28.0, y - 10.0), Point::new(x + 28.0, y + 10.0), Point::new(x, y + 10.0)]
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
    route.get(route.len() / 2).copied().unwrap_or(Point::ORIGIN)
}

struct Cx<'a> {
    d: &'a ClassDiagram,
    g: &'a Geometry,
    cx: &'a SceneContext<'a>,
    t: Theme,
}

impl Cx<'_> {
    fn rect(&self, id: ElementId) -> Option<Rect> {
        self.cx.preview.get(&id).or_else(|| self.g.rects.get(&id)).copied()
    }

    fn visible(&self, id: ElementId) -> bool {
        self.cx.visible.is_none_or(|v| v.contains(&id))
    }

    fn rect_of_class(&self, id: &str) -> Option<(ElementId, Rect)> {
        let c = self.d.class(id)?;
        self.rect(c.eid).map(|r| (c.eid, r))
    }
}

/// Build the scene of `d` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(d: &ClassDiagram, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let c = Cx { d, g, cx, t: theme_for(cx.config.theme(), cx.config.look()) };
    let mut scene = Scene::new();
    let depth: HashMap<&str, usize> = d
        .namespaces
        .iter()
        .map(|n| {
            let (mut k, mut cur) = (0, d.cluster_parent(n));
            while let Some(p) = cur.filter(|_| k < d.namespaces.len()) {
                k += 1;
                cur = d.namespace(&p).and_then(|n| d.cluster_parent(n));
            }
            (n.id.as_str(), k)
        })
        .collect();
    let mut nss: Vec<&Namespace> = d.namespaces.iter().collect();
    nss.sort_by_key(|n| depth.get(n.id.as_str()).copied().unwrap_or(0));
    for n in nss {
        if let (true, Some(r)) = (c.visible(n.eid), c.rect(n.eid)) {
            scene_namespace(&mut scene, &c, n, r);
        }
    }
    let mut labels = Vec::new();
    for r in &d.relations {
        if c.visible(r.eid) {
            scene_relation(&mut scene, &mut labels, &c, r);
        }
    }
    for n in &d.notes {
        if let (true, Some(r)) = (c.visible(n.eid), c.rect(n.eid)) {
            scene_note(&mut scene, &c, n, r);
        }
    }
    for cl in &d.classes {
        if let (true, Some(r)) = (c.visible(cl.eid), c.rect(cl.eid)) {
            scene_class(&mut scene, &c, cl, r);
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

fn stroke_of(css: &Css, t: &Theme, fallback: Color) -> Stroke {
    Stroke {
        color: css.stroke.or(Some(fallback)).unwrap_or(fallback),
        width: css.stroke_width.unwrap_or(t.stroke_width),
        dash: css.dash,
    }
}

fn scene_namespace(scene: &mut Scene, c: &Cx<'_>, n: &Namespace, r: Rect) {
    let t = &c.t;
    scene.push(Prim::Path {
        path: r.to_path(0.1),
        fill: Some(t.cluster_fill),
        stroke: Some(stroke_of(&Css::default(), t, t.cluster_stroke)),
    });
    if c.cx.lod == Lod::Plain {
        return;
    }
    let center = Point::new(r.center().x, r.y0 + TITLE_FONT * LINE * 0.5 + 6.0);
    let text = display_text(n.label.as_deref().unwrap_or(&n.id));
    if c.cx.lod == Lod::Full {
        for p in text_prims(&text, center, TITLE_FONT, t.text, true) {
            scene.push(p);
        }
    } else {
        scene.push(bar(center, (text.chars().count() as f64 * TITLE_FONT * 0.55).min(r.width() - 8.0), t.text));
    }
}

fn scene_class(scene: &mut Scene, c: &Cx<'_>, cl: &Class, r: Rect) {
    let css = css_for(c.d, &cl.id, cl.mark.as_deref());
    let t = &c.t;
    let th = Theme {
        node_fill: css.fill.or(Some(t.node_fill)).unwrap_or(t.node_fill),
        node_stroke: css.stroke.or(Some(t.node_stroke)).unwrap_or(t.node_stroke),
        text: css.color.or(Some(t.text)).unwrap_or(t.text),
        stroke_width: css.stroke_width.unwrap_or(t.stroke_width),
        ..*t
    };
    for p in compartments(cl).prims_with(r, &th, c.cx.measurer, FONT, PAD, c.cx.lod) {
        scene.push(p);
    }
}

fn scene_note(scene: &mut Scene, c: &Cx<'_>, n: &Note, r: Rect) {
    let t = &c.t;
    let stroke = Stroke { color: t.note_stroke, width: t.stroke_width, dash: None };
    if let Some((_, tr)) = n.target.as_deref().and_then(|id| c.rect_of_class(id)) {
        let (a, b) = (boundary(r, tr.center()), boundary(tr, r.center()));
        let mut p = BezPath::new();
        p.move_to(a);
        p.line_to(b);
        scene.push(Prim::Path {
            path: p,
            fill: None,
            stroke: Some(Stroke { color: t.line, width: t.edge_width, dash: Some((4.0, 3.0)) }),
        });
    }
    if c.cx.lod == Lod::Plain {
        scene.push(Prim::Path { path: r.to_path(0.1), fill: Some(t.note_fill), stroke: Some(stroke) });
        return;
    }
    for p in basic_shapes::note(r, 10.0, t.note_fill, stroke) {
        scene.push(p);
    }
    let text = display_text(&n.text);
    if c.cx.lod == Lod::Full {
        for p in text_prims(&text, r.center(), FONT, t.note_text, false) {
            scene.push(p);
        }
    } else {
        scene.push(bar(r.center(), (text.chars().count() as f64 * FONT * 0.55).min(r.width() - 8.0), t.note_text));
    }
}

/// The polyline of a relation: the laid-out route, or a straight line between the end boxes.
fn relation_route(c: &Cx<'_>, r: &Relation) -> Vec<Point> {
    let (Some((ea, ra)), Some((eb, rb))) = (c.rect_of_class(&r.from), c.rect_of_class(&r.to)) else {
        return Vec::new();
    };
    if ea == eb {
        return self_loop(ra);
    }
    let moved = c.cx.preview.contains_key(&ea) || c.cx.preview.contains_key(&eb);
    if !moved {
        if let Some(route) = c.g.routes.get(&r.eid).filter(|p| p.len() >= 2) {
            return route.clone();
        }
    }
    vec![boundary(ra, rb.center()), boundary(rb, ra.center())]
}

fn scene_relation(scene: &mut Scene, labels: &mut Vec<Prim>, c: &Cx<'_>, r: &Relation) {
    let route = relation_route(c, r);
    if route.len() < 2 {
        return;
    }
    let t = &c.t;
    let stroke = Stroke {
        color: t.line,
        width: if c.cx.lod == Lod::Plain { 1.0 } else { t.edge_width },
        dash: (r.line == Line::Dashed).then_some((6.0, 4.0)),
    };
    let radius = if c.cx.lod == Lod::Plain { 0.0 } else { 5.0 };
    let (start, end) = if c.cx.lod == Lod::Plain { (Marker::None, Marker::None) } else { (marker(r.left), marker(r.right)) };
    for p in edge_prims(&route, stroke, start, end, radius, t.node_fill) {
        scene.push(p);
    }
    if c.cx.lod == Lod::Plain {
        return;
    }
    let mut put = |text: &str, at: Point| {
        let s = c.cx.measurer.measure(text, EDGE_FONT, false);
        let rect = Rect::from_center_size(at, Size::new(s.width + 8.0, s.height + 4.0));
        labels.push(Prim::Path { path: rect.to_path(0.1), fill: Some(t.label_bg), stroke: None });
        if c.cx.lod == Lod::Full {
            labels.extend(text_prims(text, at, EDGE_FONT, t.text, false));
        } else {
            labels.push(bar(at, s.width, t.text));
        }
    };
    if let Some(l) = r.label.as_ref().filter(|l| !l.is_empty()) {
        let at = c.g.label_pos.get(&r.eid).copied().unwrap_or_else(|| midpoint(&route));
        put(&display_text(l), at);
    }
    if let Some(card) = &r.card_from {
        put(card, end_label_pos(&route, true, 22.0));
    }
    if let Some(card) = &r.card_to {
        put(card, end_label_pos(&route, false, 22.0));
    }
}

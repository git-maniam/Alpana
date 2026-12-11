//! ER scene builder (`DiagramKind::build_scene`): model plus geometry in, drawable primitives
//! out. Entities are tables with alternating rows, relationships carry crow's-foot markers.

use super::model::{Entity, Er, Relationship, Subgraph};
use super::syntax::Card;
use alp_core::ElementId;
use alp_core::layout::{Geometry, SceneContext};
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::{self as mt, Css, Paint, Theme};
use alp_render::text::TextMeasurer;
use alp_render::uml::{BoxLine, Table};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Size};

/// Entity text size in px.
pub const FONT: f64 = 14.0;
/// Padding inside entity cells.
pub const PAD: f64 = 10.0;
/// Relationship label text size.
pub const LABEL_FONT: f64 = 13.0;
/// Subgraph title text size.
pub const TITLE_FONT: f64 = 14.0;
/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
const LINE: f64 = 1.3;
/// Smallest width of an entity box, so an empty entity is not a sliver.
const MIN_WIDTH: f64 = 80.0;

/// Label text as drawn: `<br/>` becomes a line break.
pub fn display_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let lower: String = tail.chars().take(6).collect::<String>().to_ascii_lowercase();
        let n = ["<br/>", "<br />", "<br>"].iter().find(|t| lower.starts_with(*t)).map(|t| t.len());
        match n {
            Some(n) => {
                out.push('\n');
                rest = &tail[n..];
            }
            None => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The table an entity draws as: its title, then one row per attribute (type, name, keys,
/// comment).
pub fn table_of(e: &Entity) -> Table {
    let rows = e
        .attrs
        .iter()
        .map(|a| vec![a.ty.clone(), a.name.clone(), a.keys.join(","), a.comment.clone().unwrap_or_default()])
        .collect();
    Table { title: vec![BoxLine::bold(display_text(e.display()))], rows }
}

/// Size an entity box needs.
pub fn entity_size(e: &Entity, m: &dyn TextMeasurer) -> Size {
    let s = table_of(e).size(m, FONT, PAD);
    Size::new(s.width.max(MIN_WIDTH), s.height.max(FONT * LINE + PAD))
}

/// Size a subgraph title needs.
pub fn title_size(s: &Subgraph, m: &dyn TextMeasurer) -> Size {
    let t = m.measure(&display_text(s.display()), TITLE_FONT, true);
    Size::new(t.width, t.height + 10.0)
}

/// Size of a relationship label (`None` for an empty one).
pub fn label_size(r: &Relationship, m: &dyn TextMeasurer) -> Option<Size> {
    if r.label.is_empty() {
        return None;
    }
    let s = m.measure(&display_text(&r.label), LABEL_FONT, false);
    Some(Size::new(s.width + 8.0, s.height + 4.0))
}

fn marker_of(c: Card) -> Marker {
    match c {
        Card::ExactlyOne => Marker::CrowExactlyOne,
        Card::ZeroOrOne => Marker::CrowZeroOrOne,
        Card::OneOrMore => Marker::CrowOneOrMore,
        Card::ZeroOrMore => Marker::CrowZeroOrMore,
    }
}

/// The CSS of `name`: the `default` class, its classes, then `style` statements.
fn css_for(er: &Er, name: &str, own: &[String]) -> Css {
    let mut css = Css::default();
    for cd in er.class_defs.iter().filter(|cd| cd.names.iter().any(|n| n == "default")) {
        css.merge(&mt::parse_css(&cd.css));
    }
    let assigned = er
        .class_assigns
        .iter()
        .filter(|a| a.targets.iter().any(|(t, _)| t == name))
        .map(|a| &a.class);
    for c in own.iter().chain(assigned) {
        for cd in er.class_defs.iter().filter(|cd| cd.names.contains(c)) {
            css.merge(&mt::parse_css(&cd.css));
        }
    }
    for s in er.styles.iter().filter(|s| s.target.0 == name) {
        css.merge(&mt::parse_css(&s.css));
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

fn label_bar(rect: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(rect.x0, rect.center().y - 2.0, rect.x1, rect.center().y + 2.0).to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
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

/// The polyline of a relationship: the laid-out route, or a straight line between the end
/// rectangles when an end is being dragged or no route exists.
fn route_of(er: &Er, g: &Geometry, cx: &SceneContext<'_>, r: &Relationship) -> Vec<Point> {
    let (a, b) = (er.resolve(&r.from), er.resolve(&r.to));
    let moved = [a, b].iter().flatten().any(|id| cx.preview.contains_key(id));
    if !moved {
        if let Some(route) = g.routes.get(&r.eid).filter(|p| p.len() >= 2) {
            return route.clone();
        }
    }
    let rect = |id: Option<ElementId>| id.and_then(|i| cx.preview.get(&i).or_else(|| g.rects.get(&i)).copied());
    match (rect(a), rect(b)) {
        (Some(ra), Some(rb)) if a != b => vec![boundary(ra, rb.center()), boundary(rb, ra.center())],
        (Some(ra), _) if a == b => {
            let (x, y) = (ra.x1, ra.center().y);
            vec![
                Point::new(x, y - 10.0),
                Point::new(x + 28.0, y - 10.0),
                Point::new(x + 28.0, y + 10.0),
                Point::new(x, y + 10.0),
            ]
        }
        _ => Vec::new(),
    }
}

/// Build the scene of `er` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(er: &Er, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();

    let mut subs: Vec<(usize, &Subgraph)> =
        er.subgraphs.iter().map(|s| (er.ancestors_of(&s.name).len(), s)).collect();
    subs.sort_by_key(|(d, _)| *d);
    for (_, s) in subs {
        if let (true, Some(r)) = (visible(s.eid), rect_of(s.eid)) {
            scene_subgraph(&mut scene, er, s, r, &theme, cx.lod);
        }
    }

    let mut labels: Vec<Prim> = Vec::new();
    for r in &er.relationships {
        if !visible(r.eid) {
            continue;
        }
        let route = route_of(er, g, cx, r);
        if route.len() < 2 {
            continue;
        }
        if cx.lod == Lod::Plain {
            scene.push(Prim::Path {
                path: edge::rounded_polyline(&route, 0.0),
                fill: None,
                stroke: Some(Stroke { color: theme.line, width: 1.0, dash: None }),
            });
            continue;
        }
        let stroke = Stroke {
            color: theme.line,
            width: theme.edge_width,
            dash: if r.op.identifying { None } else { Some((8.0, 6.0)) },
        };
        let (start, end) = (marker_of(r.op.left), marker_of(r.op.right));
        for p in edge::edge_prims(&route, stroke, start, end, 5.0, theme.node_fill) {
            scene.push(p);
        }
        if !r.label.is_empty() {
            let at = g.label_pos.get(&r.eid).copied().unwrap_or_else(|| midpoint(&route));
            let size = cx.measurer.measure(&display_text(&r.label), LABEL_FONT, false);
            let rect = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
            labels.push(Prim::Path { path: rect.to_path(0.1), fill: Some(theme.label_bg), stroke: None });
            if cx.lod == Lod::Full {
                labels.extend(text_prims(&display_text(&r.label), at, LABEL_FONT, theme.text, false));
            } else {
                labels.push(label_bar(rect, theme.text));
            }
        }
    }

    for e in er.entities.values() {
        if let (true, Some(r)) = (visible(e.eid), rect_of(e.eid)) {
            scene_entity(&mut scene, er, e, r, &theme, cx);
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

fn scene_subgraph(scene: &mut Scene, er: &Er, s: &Subgraph, r: Rect, t: &Theme, lod: Lod) {
    let css = css_for(er, &s.name, &[]);
    let fill = css.fill.or(Some(t.cluster_fill));
    let stroke = css.stroke.or(Some(t.cluster_stroke));
    scene.push(Prim::Path {
        path: r.to_path(0.1),
        fill,
        stroke: stroke.map(|color| Stroke { color, width: css.stroke_width.unwrap_or(t.stroke_width), dash: css.dash }),
    });
    let title = display_text(s.display());
    if lod == Lod::Plain || title.is_empty() {
        return;
    }
    let center = Point::new(r.center().x, r.y0 + TITLE_FONT * LINE * 0.5 + 6.0);
    let color = css.color.or(Some(t.text)).unwrap_or(t.text);
    if lod == Lod::Full {
        for p in text_prims(&title, center, TITLE_FONT, color, true) {
            scene.push(p);
        }
    } else {
        let w = (title.len() as f64 * TITLE_FONT * 0.55).min(r.width() - 8.0).max(8.0);
        scene.push(label_bar(Rect::from_center_size(center, Size::new(w, 4.0)), color));
    }
}

fn scene_entity(scene: &mut Scene, er: &Er, e: &Entity, r: Rect, t: &Theme, cx: &SceneContext<'_>) {
    let css = css_for(er, &e.name, &e.classes);
    let mut th = *t;
    match css.fill {
        Paint::Unset => {}
        Paint::None => {
            let f = th.node_fill;
            th.node_fill = Color(f.0, f.1, f.2, 0);
            th.row_odd = th.node_fill;
            th.row_even = th.node_fill;
        }
        Paint::Color(c) => {
            th.node_fill = c;
            th.row_odd = c;
            th.row_even = c;
        }
    }
    if let Some(c) = css.stroke.or(Some(t.node_stroke)) {
        th.node_stroke = c;
    }
    if let Some(c) = css.color.or(Some(t.text)) {
        th.text = c;
    }
    if let Some(w) = css.stroke_width {
        th.stroke_width = w;
    }
    for p in table_of(e).prims_with(r, &th, cx.measurer, FONT, PAD, cx.lod) {
        scene.push(p);
    }
}

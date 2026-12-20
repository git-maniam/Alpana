//! Use Case scene builder (`DiagramKind::build_scene`) and the element sizes the layout needs.
//! The same scene feeds the canvas and the SVG export; colours come from the Mermaid theme.

use super::doc::Usecase;
use super::draw::{bar_for, boundary_point, css_for, label_text, midpoint, text_prims};
use super::json;
use super::model::{
    ActorType, Arrow, BType, Boundary, EKind, Entity, Json, Note, RelKind, Relation, Shape,
};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_render::basic_shapes::{ellipse, note, package, stick_figure};
use alp_render::edge::{edge_prims, Marker};
use alp_render::mermaid_theme::Theme;
use alp_render::text::TextMeasurer;
use alp_render::uml::{BoxLine, Table};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, Shape as _, Size};

/// Node text size in px.
pub const FONT: f64 = 16.0;
/// Edge label text size.
pub const EDGE_FONT: f64 = 14.0;
/// Boundary title and note text size.
pub const SMALL_FONT: f64 = 14.0;
/// Height of the stick figure of an actor, label excluded.
const FIGURE_H: f64 = 56.0;
/// Width of the stick figure.
const FIGURE_W: f64 = 40.0;

fn entity_text(e: &Entity) -> String {
    let label = label_text(&e.label);
    match &e.stereotype {
        Some(s) => format!("\u{ab}{s}\u{bb}\n{label}"),
        None => label,
    }
}

/// Size an actor or use case needs.
pub fn entity_size(e: &Entity, m: &dyn TextMeasurer) -> Size {
    let t = m.measure(&entity_text(e), FONT, false);
    match (e.kind, e.shape) {
        (EKind::Actor, _) => Size::new((t.width + 12.0).max(FIGURE_W + 16.0), FIGURE_H + t.height + 10.0),
        (EKind::UseCase, Shape::Ellipse) => {
            Size::new((t.width * 1.3 + 28.0).max(110.0), (t.height + 30.0).max(50.0))
        }
        (EKind::UseCase, Shape::Rect) => Size::new((t.width + 32.0).max(100.0), (t.height + 24.0).max(44.0)),
    }
}

/// Size a note needs.
pub fn note_size(n: &Note, m: &dyn TextMeasurer) -> Size {
    let t = m.measure(&label_text(&n.label), SMALL_FONT, false);
    Size::new((t.width + 28.0).max(80.0), (t.height + 20.0).max(40.0))
}

/// The table of a JSON element: the id as title, one row per key.
pub fn json_table(j: &Json) -> Table {
    let rows = json::parse_object(&j.raw)
        .map(|v| json::rows(&v))
        .unwrap_or_default();
    Table {
        title: vec![BoxLine::bold(j.id.clone())],
        rows: rows.into_iter().map(|(k, v)| vec![k, v]).collect(),
    }
}

/// Size a JSON table needs.
pub fn json_size(j: &Json, m: &dyn TextMeasurer) -> Size {
    json_table(j).size(m, SMALL_FONT, 6.0)
}

/// Size a boundary title needs (with room below it).
pub fn title_size(b: &Boundary, m: &dyn TextMeasurer) -> Size {
    let s = m.measure(&label_text(&b.label), SMALL_FONT, true);
    Size::new(s.width, s.height + 10.0)
}

/// What an edge says about itself: label text and the markers at both ends.
pub fn edge_label(r: &Relation) -> Option<String> {
    match r.kind {
        RelKind::Include => Some("\u{ab}include\u{bb}".to_string()),
        RelKind::Extend => Some("\u{ab}extend\u{bb}".to_string()),
        RelKind::Generalization => None,
        RelKind::Association => r.label.as_ref().map(label_text).filter(|t| !t.is_empty()),
    }
}

/// Size of an edge label.
pub fn edge_label_size(r: &Relation, m: &dyn TextMeasurer) -> Option<Size> {
    let t = edge_label(r)?;
    let s = m.measure(&t, EDGE_FONT, false);
    Some(Size::new(s.width + 8.0, s.height + 4.0))
}

fn markers(r: &Relation) -> (Marker, Marker) {
    match r.kind {
        RelKind::Include | RelKind::Extend => (Marker::None, Marker::OpenArrow),
        RelKind::Generalization => (Marker::None, Marker::TriangleHollow),
        RelKind::Association => match r.arrow {
            Arrow::Forward => (Marker::None, Marker::Arrow),
            Arrow::Back => (Marker::Arrow, Marker::None),
            Arrow::Line => (Marker::None, Marker::None),
            Arrow::CircleEnd => (Marker::None, Marker::Circle),
            Arrow::CrossEnd => (Marker::None, Marker::Cross),
            Arrow::CircleStart => (Marker::Circle, Marker::None),
            Arrow::CrossStart => (Marker::Cross, Marker::None),
        },
    }
}

fn stroke_of(css: &alp_render::mermaid_theme::Css, fill_stroke: Color, t: &Theme) -> Stroke {
    Stroke {
        color: css.stroke.or(Some(fill_stroke)).unwrap_or(fill_stroke),
        width: css.stroke_width.unwrap_or(t.stroke_width),
        dash: css.dash,
    }
}

struct Ctx<'a> {
    t: Theme,
    cx: &'a SceneContext<'a>,
}

/// Build the scene of `u` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(u: &Usecase, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let c = Ctx {
        t: cx.theme(),
        cx,
    };
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();
    for b in &u.boundaries {
        if let (true, Some(r)) = (visible(b.eid), rect_of(b.eid)) {
            scene_boundary(&mut scene, u, b, r, &c);
        }
    }
    let mut labels: Vec<Prim> = Vec::new();
    for (i, r) in u.rels.iter().enumerate() {
        if !visible(r.eid) {
            continue;
        }
        scene_relation(&mut scene, &mut labels, u, g, i, &c);
    }
    for n in &u.notes {
        if let (true, Some(r)) = (visible(n.eid), rect_of(n.eid)) {
            if let Some(tr) = u.eid_of(&n.target).and_then(rect_of) {
                scene_connector(&mut scene, r, tr, &c);
            }
        }
    }
    for e in u.entities.values() {
        if let (true, Some(r)) = (visible(e.eid), rect_of(e.eid)) {
            scene_entity(&mut scene, u, e, r, &c);
        }
    }
    for n in &u.notes {
        if let (true, Some(r)) = (visible(n.eid), rect_of(n.eid)) {
            scene_note(&mut scene, n, r, &c);
        }
    }
    for j in &u.jsons {
        if let (true, Some(r)) = (visible(j.eid), rect_of(j.eid)) {
            for p in json_table(j).prims_with(r, &c.t, cx.measurer, SMALL_FONT, 6.0, cx.lod) {
                scene.push(p);
            }
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

fn scene_boundary(scene: &mut Scene, u: &Usecase, b: &Boundary, r: Rect, c: &Ctx) {
    let css = css_for(u, &b.id);
    let t = &c.t;
    let fill = css.fill.or(Some(t.boundary_fill));
    let stroke = stroke_of(&css, t.boundary_stroke, t);
    match b.btype {
        BType::Package if c.cx.lod != Lod::Plain => {
            let tab = Size::new((r.width() * 0.3).clamp(40.0, 120.0), 22.0);
            for p in package(r, tab, fill.unwrap_or(t.boundary_fill), stroke) {
                scene.push(p);
            }
        }
        _ => scene.push(Prim::Path {
            path: r.to_path(0.1),
            fill,
            stroke: Some(stroke),
        }),
    }
    if c.cx.lod == Lod::Plain {
        return;
    }
    let text = label_text(&b.label);
    let color = css.color.or(Some(t.text)).unwrap_or(t.text);
    let top = if b.btype == BType::Package { 34.0 } else { 14.0 };
    let at = Point::new(r.center().x, r.y0 + top);
    if c.cx.lod == Lod::Full {
        text_prims(&text, at, SMALL_FONT, color, true).into_iter().for_each(|p| scene.push(p));
    } else {
        scene.push(bar_for(&text, at, SMALL_FONT, r.width() - 8.0, color));
    }
}

/// The figure of an actor: its icon (`@{ icon: "pack:name" }`) when a bundled pack has it, the
/// `awesome` figure with a solid body, or the stick figure (hollow or filled), plus the slash
/// through the head of a business actor.
fn actor_look(scene: &mut Scene, e: &Entity, fig: Rect, stroke: Stroke, fill: Color, t: &Theme) {
    let icon = e
        .icon
        .as_deref()
        .filter(|code| alp_icons::registry().resolve(code).is_some());
    if let Some(code) = icon {
        let side = FIGURE_H.min(fig.width().max(FIGURE_W));
        let c = fig.center();
        scene.push(Prim::Icon {
            code: code.to_owned(),
            rect: Rect::new(c.x - side / 2.0, fig.y0, c.x + side / 2.0, fig.y0 + side),
            dark: t.dark_mode,
            tint: stroke.color,
            plate: t.composite_bg,
        });
        return;
    }
    let head = if e.actor_type == ActorType::Hollow { t.composite_bg } else { fill };
    if e.actor_type == ActorType::Awesome {
        let cx = fig.center().x;
        let hr = fig.height() * 0.15;
        let neck = fig.y0 + 2.0 * hr;
        let hip = fig.y0 + fig.height() * 0.62;
        let mut body = BezPath::new();
        body.move_to((cx - hr * 0.9, neck));
        body.line_to((cx + hr * 0.9, neck));
        body.line_to((cx + hr * 2.0, hip));
        body.line_to((cx - hr * 2.0, hip));
        body.close_path();
        let mut legs = BezPath::new();
        legs.move_to((cx - hr, hip));
        legs.line_to((cx - hr, fig.y1));
        legs.move_to((cx + hr, hip));
        legs.line_to((cx + hr, fig.y1));
        let solid = Some(stroke.color);
        scene.push(Prim::Path { path: Circle::new((cx, fig.y0 + hr), hr).to_path(0.1), fill: solid, stroke: Some(stroke) });
        scene.push(Prim::Path { path: body, fill: solid, stroke: Some(stroke) });
        scene.push(Prim::Path { path: legs, fill: None, stroke: Some(stroke) });
    } else {
        stick_figure(fig, stroke, head).into_iter().for_each(|p| scene.push(p));
    }
    if e.business {
        let (cx, hr) = (fig.center().x, fig.height() * 0.15);
        let mut slash = BezPath::new();
        slash.move_to((cx - hr - 3.0, fig.y0 + hr * 1.7));
        slash.line_to((cx + hr + 3.0, fig.y0 + hr * 0.3));
        scene.push(Prim::Path { path: slash, fill: None, stroke: Some(stroke) });
    }
}

fn scene_entity(scene: &mut Scene, u: &Usecase, e: &Entity, r: Rect, c: &Ctx) {
    let css = css_for(u, &e.id);
    let t = &c.t;
    let color = css.color.or(Some(t.text)).unwrap_or(t.text);
    let text = entity_text(e);
    let (base_fill, base_stroke) = match e.kind {
        EKind::Actor => (t.actor_fill, t.actor_stroke),
        EKind::UseCase => (t.usecase_fill, t.usecase_stroke),
    };
    let fill = css.fill.or(Some(base_fill));
    let stroke = stroke_of(&css, base_stroke, t);
    let text_at = match e.kind {
        EKind::Actor => {
            let fig = Rect::new(
                r.center().x - FIGURE_W / 2.0,
                r.y0,
                r.center().x + FIGURE_W / 2.0,
                r.y0 + FIGURE_H,
            );
            if c.cx.lod == Lod::Plain {
                scene.push(Prim::Path {
                    path: r.to_path(0.1),
                    fill,
                    stroke: Some(stroke),
                });
            } else {
                actor_look(scene, e, fig, stroke, fill.unwrap_or(base_fill), t);
            }
            Point::new(r.center().x, (r.y0 + FIGURE_H + r.y1) / 2.0 + 2.0)
        }
        EKind::UseCase => {
            let path = if e.shape == Shape::Rect || c.cx.lod == Lod::Plain {
                r.to_path(0.1)
            } else {
                ellipse(r)
            };
            scene.push(Prim::Path {
                path,
                fill,
                stroke: Some(stroke),
            });
            r.center()
        }
    };
    if c.cx.lod == Lod::Plain {
        return;
    }
    if c.cx.lod == Lod::Full {
        text_prims(&text, text_at, FONT, color, false).into_iter().for_each(|p| scene.push(p));
    } else {
        scene.push(bar_for(&text, text_at, FONT, r.width() - 8.0, color));
    }
}

fn scene_note(scene: &mut Scene, n: &Note, r: Rect, c: &Ctx) {
    let t = &c.t;
    let stroke = Stroke {
        color: t.note_stroke,
        width: t.stroke_width,
        dash: None,
    };
    if c.cx.lod == Lod::Plain {
        scene.push(Prim::Path {
            path: r.to_path(0.1),
            fill: Some(t.note_fill),
            stroke: Some(stroke),
        });
        return;
    }
    note(r, 10.0, t.note_fill, stroke).into_iter().for_each(|p| scene.push(p));
    let text = label_text(&n.label);
    if c.cx.lod == Lod::Full {
        text_prims(&text, r.center(), SMALL_FONT, t.note_text, false)
            .into_iter()
            .for_each(|p| scene.push(p));
    } else {
        scene.push(bar_for(&text, r.center(), SMALL_FONT, r.width() - 8.0, t.note_text));
    }
}

/// The dotted line from a note to its target.
fn scene_connector(scene: &mut Scene, note: Rect, target: Rect, c: &Ctx) {
    let route = vec![
        boundary_point(note, target.center()),
        boundary_point(target, note.center()),
    ];
    let stroke = Stroke {
        color: c.t.note_stroke,
        width: c.t.edge_width.min(1.5),
        dash: Some((3.0, 4.0)),
    };
    edge_prims(&route, stroke, Marker::None, Marker::None, 0.0, c.t.composite_bg)
        .into_iter()
        .for_each(|p| scene.push(p));
}

/// The polyline of an edge: the laid-out route, or a straight line between the endpoint
/// rectangles when an endpoint is being dragged or no route exists.
fn edge_route(u: &Usecase, g: &Geometry, cx: &SceneContext<'_>, r: &Relation) -> Vec<Point> {
    let (a, b) = (u.eid_of(&r.from), u.eid_of(&r.to));
    let moved = [a, b].iter().flatten().any(|id| cx.preview.contains_key(id));
    if !moved {
        if let Some(route) = g.routes.get(&r.eid).filter(|p| p.len() >= 2) {
            return route.clone();
        }
    }
    let rect = |id: Option<ElementId>| id.and_then(|i| cx.preview.get(&i).or_else(|| g.rects.get(&i)).copied());
    match (rect(a), rect(b)) {
        (Some(ra), Some(rb)) if r.from != r.to => vec![
            boundary_point(ra, rb.center()),
            boundary_point(rb, ra.center()),
        ],
        (Some(ra), _) if r.from == r.to => {
            let (x, y) = (ra.x1, ra.center().y);
            vec![
                Point::new(x, y - 8.0),
                Point::new(x + 24.0, y - 8.0),
                Point::new(x + 24.0, y + 8.0),
                Point::new(x, y + 8.0),
            ]
        }
        _ => Vec::new(),
    }
}

fn scene_relation(scene: &mut Scene, labels: &mut Vec<Prim>, u: &Usecase, g: &Geometry, i: usize, c: &Ctx) {
    let r = &u.rels[i];
    let route = edge_route(u, g, c.cx, r);
    if route.len() < 2 {
        return;
    }
    let t = &c.t;
    let css = r.id.as_deref().map(|id| css_for(u, id)).unwrap_or_default();
    let base = match r.kind {
        RelKind::Include => t.include_line,
        RelKind::Extend => t.extend_line,
        _ => t.line,
    };
    let dash = match r.kind {
        RelKind::Include | RelKind::Extend => Some((6.0, 4.0)),
        _ => None,
    };
    let stroke = Stroke {
        color: css.stroke.or(Some(base)).unwrap_or(base),
        width: css.stroke_width.unwrap_or(t.edge_width),
        dash: css.dash.or(dash),
    };
    if c.cx.lod == Lod::Plain {
        scene.push(Prim::Path {
            path: alp_render::edge::rounded_polyline(&route, 0.0),
            fill: None,
            stroke: Some(Stroke {
                width: 1.0,
                dash: None,
                ..stroke
            }),
        });
        return;
    }
    let (start, end) = markers(r);
    edge_prims(&route, stroke, start, end, 5.0, t.composite_bg)
        .into_iter()
        .for_each(|p| scene.push(p));
    if let Some(text) = edge_label(r) {
        let at = g.label_pos.get(&r.eid).copied().unwrap_or_else(|| midpoint(&route));
        let size = c.cx.measurer.measure(&text, EDGE_FONT, false);
        let rect = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
        labels.push(Prim::Path {
            path: rect.to_path(0.1),
            fill: Some(t.label_bg),
            stroke: None,
        });
        if c.cx.lod == Lod::Full {
            labels.extend(text_prims(&text, at, EDGE_FONT, t.text, false));
        } else {
            labels.push(bar_for(&text, at, EDGE_FONT, rect.width(), t.text));
        }
    }
}

//! Scene builder (`DiagramKind::build_scene`): model plus geometry in, drawable
//! primitives out. The same scene feeds the canvas and the SVG export.

use super::model::{Edge, GraphModel, LineStyle, LinkTarget, Marker, Node, Subgraph};
use super::shape_paths;
use super::shapes::{self, ShapeGeom};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_mermaid_common::text::display_text;
use alp_render::edge as edge_draw;
use alp_render::mermaid_theme::{self as style, Css, Theme};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Size};

/// Node text size in px (Mermaid's default font size).
pub const FONT: f64 = 16.0;
/// Edge label text size.
pub const EDGE_FONT: f64 = 14.0;
/// Subgraph title text size.
pub const TITLE_FONT: f64 = 14.0;
/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
const LINE: f64 = 1.3;

/// The drawn form of an edge end.
fn end_marker(m: Marker) -> edge_draw::Marker {
    match m {
        Marker::None => edge_draw::Marker::None,
        Marker::Arrow => edge_draw::Marker::Arrow,
        Marker::Circle => edge_draw::Marker::Circle,
        Marker::Cross => edge_draw::Marker::Cross,
    }
}

/// The shape geometry of a node (unknown shapes draw as a rectangle).
pub fn geom_of(n: &Node) -> ShapeGeom {
    shapes::lookup(&n.shape).map_or(ShapeGeom::Rect, |d| d.geom)
}

/// Widest a node label runs on one line before it is split in two.
const WRAP_WIDTH: f64 = 160.0;

/// The label of a node as drawn: a long single line is split in two at the space nearest its
/// middle, so the shape stays small. Labels that already have line breaks are left alone.
fn node_label(n: &Node, m: &dyn TextMeasurer) -> String {
    let text = display_text(n.display_text());
    if text.contains('\n') || m.measure(&text, FONT, false).width <= WRAP_WIDTH {
        return text;
    }
    let mid = text.len() / 2;
    let split = text
        .match_indices(' ')
        .map(|(i, _)| i)
        .min_by_key(|&i| i.abs_diff(mid));
    match split {
        Some(i) => format!("{}\n{}", &text[..i], &text[i + 1..]),
        None => text,
    }
}

/// Size a node needs for its label.
pub fn node_size(n: &Node, m: &dyn TextMeasurer) -> Size {
    let geom = geom_of(n);
    let hides = shapes::lookup(&n.shape).is_some_and(|d| d.hides_label);
    let text = if hides {
        Size::ZERO
    } else {
        let t = node_label(n, m);
        m.measure(&t, FONT, false)
    };
    let mut s = shape_paths::node_size(geom, text);
    for (key, horizontal) in [("w", true), ("h", false)] {
        if let Some(v) = n
            .meta
            .get(key)
            .and_then(|v| v.text.trim().parse::<f64>().ok())
        {
            if v.is_finite() && (8.0..=4000.0).contains(&v) {
                if horizontal {
                    s.width = v;
                } else {
                    s.height = v;
                }
            }
        }
    }
    s
}

/// Size a subgraph title needs.
pub fn title_size(s: &Subgraph, m: &dyn TextMeasurer) -> Size {
    let s = m.measure(&display_text(&s.title.text), TITLE_FONT, true);
    // Extra room below the title so the first row of members does not touch it.
    Size::new(s.width, s.height + 10.0)
}

/// Size of an edge label.
pub fn edge_label_size(e: &Edge, m: &dyn TextMeasurer) -> Option<Size> {
    let l = e.label.as_ref().filter(|l| !l.text.is_empty())?;
    let s = m.measure(&display_text(&l.text), EDGE_FONT, false);
    Some(Size::new(s.width + 8.0, s.height + 4.0))
}

fn css_for(f: &GraphModel, name: &str, classes: &[String]) -> Css {
    let mut css = Css::default();
    for cd in &f.class_defs {
        if cd.names.iter().any(|n| n == "default") {
            css.merge(&style::parse_css(&cd.css));
        }
    }
    for c in classes {
        for cd in f.class_defs.iter().filter(|cd| cd.names.contains(c)) {
            css.merge(&style::parse_css(&cd.css));
        }
    }
    for s in f.styles_of(name) {
        css.merge(&style::parse_css(&s.css));
    }
    css
}

fn link_css(f: &GraphModel, index: usize) -> Css {
    let mut css = Css::default();
    for ls in &f.link_styles {
        let hit = match &ls.target {
            LinkTarget::Default => true,
            LinkTarget::Indices(ix) => ix.contains(&index),
        };
        if hit {
            css.merge(&style::parse_css(&ls.css));
        }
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
        path: Rect::new(
            rect.x0,
            rect.center().y - 2.0,
            rect.x1,
            rect.center().y + 2.0,
        )
        .to_path(0.1),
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
    let sx = if d.x.abs() > 1e-9 {
        (r.width() / 2.0) / d.x.abs()
    } else {
        f64::INFINITY
    };
    let sy = if d.y.abs() > 1e-9 {
        (r.height() / 2.0) / d.y.abs()
    } else {
        f64::INFINITY
    };
    c + d * sx.min(sy).min(1.0)
}

/// How a kind restyles a container.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContainerStyle {
    /// Fill; `None` keeps the theme's cluster fill.
    pub fill: Option<Color>,
    /// Outline colour; `None` keeps the theme's cluster stroke.
    pub stroke: Option<Color>,
    /// Draw the outline dashed.
    pub dashed: bool,
    /// Title to draw instead of the container's own title.
    pub title: Option<String>,
}

/// Draws primitives under the whole scene.
pub type UnderlayFn = fn(&GraphModel, &Geometry, &SceneContext<'_>, &Theme) -> Vec<Prim>;

/// The places where a kind adds to or restyles the common scene.
#[derive(Clone, Copy, Default)]
pub struct SceneHooks {
    /// Primitives drawn before everything else (lane bands, grid guides).
    pub underlay: Option<UnderlayFn>,
    /// Small pills drawn above a node (`model`, `connectorRef`).
    pub node_badges: Option<fn(&GraphModel, &Node) -> Vec<String>>,
    /// Restyle a container (fill, outline, dashed border, title).
    pub container_style: Option<fn(&GraphModel, &Subgraph, &Theme) -> ContainerStyle>,
}

impl SceneHooks {
    /// No hooks: the plain scene.
    pub const NONE: SceneHooks = SceneHooks {
        underlay: None,
        node_badges: None,
        container_style: None,
    };
}

/// Build the scene of `f` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(
    f: &GraphModel,
    g: &Geometry,
    cx: &SceneContext<'_>,
    hooks: &SceneHooks,
) -> Scene {
    let theme = cx.theme();
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();
    if let Some(underlay) = hooks.underlay {
        for p in underlay(f, g, cx, &theme) {
            scene.push(p);
        }
    }

    let mut subs: Vec<(usize, &Subgraph)> = f
        .subgraphs
        .iter()
        .filter(|s| s.semantic)
        .map(|s| (f.ancestors_of_subgraph(&s.name).len(), s))
        .collect();
    subs.sort_by_key(|(d, _)| *d);
    for (_, s) in subs {
        if visible(s.eid) {
            if let Some(r) = rect_of(s.eid) {
                let cs = hooks.container_style.map(|h| h(f, s, &theme));
                scene_subgraph(&mut scene, f, s, r, &theme, cx, cs.as_ref());
            }
        }
    }

    let mut labels: Vec<Prim> = Vec::new();
    for (i, e) in f.edges.iter().enumerate() {
        if !visible(e.eid) || e.line == LineStyle::Invisible {
            continue;
        }
        let route = edge_route(f, g, cx, e);
        if route.len() < 2 {
            continue;
        }
        let css = link_css(f, i);
        let color = css.stroke.or(Some(theme.line)).unwrap_or(theme.line);
        let width = css.stroke_width.unwrap_or(match e.line {
            LineStyle::Thick => theme.edge_width * 1.75,
            _ => theme.edge_width,
        });
        let dash = css.dash.or(match e.line {
            LineStyle::Dotted => Some((3.0, 4.0)),
            _ => None,
        });
        if cx.lod == Lod::Plain {
            scene.push(Prim::Path {
                path: edge_draw::rounded_polyline(&route, 0.0),
                fill: None,
                stroke: Some(Stroke {
                    color,
                    width: 1.0,
                    dash: None,
                }),
            });
            continue;
        }
        for p in edge_draw::edge_prims(
            &route,
            Stroke { color, width, dash },
            end_marker(e.start),
            end_marker(e.end),
            5.0,
            theme.node_fill,
        ) {
            scene.push(p);
        }
        if let Some(l) = e.label.as_ref().filter(|l| !l.text.is_empty()) {
            let at = g
                .label_pos
                .get(&e.eid)
                .copied()
                .unwrap_or_else(|| midpoint(&route));
            let size = cx
                .measurer
                .measure(&display_text(&l.text), EDGE_FONT, false);
            let r = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
            labels.push(Prim::Path {
                path: r.to_path(0.1),
                fill: Some(theme.label_bg),
                stroke: None,
            });
            if cx.lod == Lod::Full {
                labels.extend(text_prims(
                    &display_text(&l.text),
                    at,
                    EDGE_FONT,
                    theme.text,
                    false,
                ));
            } else {
                labels.push(label_bar(r, theme.text));
            }
        }
    }

    for n in f.nodes.values() {
        if visible(n.eid) {
            if let Some(r) = rect_of(n.eid) {
                scene_node(&mut scene, f, n, r, &theme, cx);
                if let (Some(badges), Lod::Full) = (hooks.node_badges, cx.lod) {
                    for p in badge_prims(&badges(f, n), r, &theme) {
                        scene.push(p);
                    }
                }
            }
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

/// Pills with `badges` above the top edge of `r`, right-aligned.
fn badge_prims(badges: &[String], r: Rect, t: &Theme) -> Vec<Prim> {
    const SIZE: f64 = 11.0;
    const HEIGHT: f64 = 16.0;
    let mut out = Vec::new();
    let mut right = r.x1;
    for b in badges.iter().filter(|b| !b.is_empty()) {
        let w = (b.chars().count() as f64 * SIZE * 0.6 + 12.0).min(r.width().max(24.0));
        let pill = Rect::new(right - w, r.y0 - HEIGHT - 2.0, right, r.y0 - 2.0);
        out.push(Prim::Path {
            path: pill.to_path(0.1),
            fill: Some(t.cluster_fill),
            stroke: Some(Stroke {
                color: t.cluster_stroke,
                width: 1.0,
                dash: None,
            }),
        });
        out.extend(text_prims(b, pill.center(), SIZE, t.text, false));
        right -= w + 4.0;
    }
    out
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

/// The polyline of an edge: the laid-out route, or a straight line between the endpoint
/// rectangles when an endpoint is being dragged or no route exists.
fn edge_route(f: &GraphModel, g: &Geometry, cx: &SceneContext<'_>, e: &Edge) -> Vec<Point> {
    let (a, b) = (f.resolve(&e.from), f.resolve(&e.to));
    let moved = [a, b]
        .iter()
        .flatten()
        .any(|id| cx.preview.contains_key(id));
    if !moved {
        if let Some(r) = g.routes.get(&e.eid).filter(|r| r.len() >= 2) {
            return r.clone();
        }
    }
    let rect = |id: Option<ElementId>| {
        id.and_then(|i| cx.preview.get(&i).or_else(|| g.rects.get(&i)).copied())
    };
    match (rect(a), rect(b)) {
        (Some(ra), Some(rb)) if e.from != e.to => {
            vec![boundary(ra, rb.center()), boundary(rb, ra.center())]
        }
        (Some(ra), _) if e.from == e.to => {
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

fn scene_subgraph(
    scene: &mut Scene,
    f: &GraphModel,
    s: &Subgraph,
    r: Rect,
    t: &Theme,
    cx: &SceneContext<'_>,
    cs: Option<&ContainerStyle>,
) {
    let css = css_for(f, &s.name, &f.effective_classes(&s.name));
    let fill = css
        .fill
        .or(cs.and_then(|c| c.fill))
        .or(Some(t.cluster_fill));
    let stroke = css
        .stroke
        .or(cs.and_then(|c| c.stroke))
        .or(Some(t.cluster_stroke));
    let dash = css.dash.or(cs.filter(|c| c.dashed).map(|_| (6.0, 4.0)));
    scene.push(Prim::Path {
        path: r.to_path(0.1),
        fill,
        stroke: stroke.map(|color| Stroke {
            color,
            width: css.stroke_width.unwrap_or(t.stroke_width),
            dash,
        }),
    });
    let title = cs.and_then(|c| c.title.as_deref()).unwrap_or(&s.title.text);
    if cx.lod != Lod::Plain && !title.is_empty() {
        let center = Point::new(r.center().x, r.y0 + TITLE_FONT * LINE * 0.5 + 6.0);
        let color = css.color.or(Some(t.text)).unwrap_or(t.text);
        let text = display_text(title);
        if cx.lod == Lod::Full {
            for p in text_prims(&text, center, TITLE_FONT, color, true) {
                scene.push(p);
            }
        } else {
            let w = (text.len() as f64 * TITLE_FONT * 0.55)
                .min(r.width() - 8.0)
                .max(8.0);
            scene.push(label_bar(
                Rect::from_center_size(center, Size::new(w, 4.0)),
                color,
            ));
        }
    }
}

fn scene_node(
    scene: &mut Scene,
    f: &GraphModel,
    n: &Node,
    r: Rect,
    t: &Theme,
    cx: &SceneContext<'_>,
) {
    let lod = cx.lod;
    let measurer = cx.measurer;
    let overrides = cx.styles.get(&n.name);
    let setting = |key: &str| overrides.and_then(|s| s.get(key)).map(String::as_str);
    let mut css = css_for(f, &n.name, &f.effective_classes(&n.name));
    let explicit_fill = setting("fill").and_then(style::parse_color);
    if let Some(fill) = explicit_fill {
        css.fill = style::Paint::Color(fill);
    }
    if let Some(stroke) = setting("stroke").and_then(style::parse_color) {
        css.stroke = style::Paint::Color(stroke);
    }
    if let Some(width) = setting("width")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| (1.0..=8.0).contains(v))
    {
        css.stroke_width = Some(width);
    }
    css.dash = match setting("dash") {
        Some("solid") => None,
        Some("dashed") => Some((6.0, 4.0)),
        Some("dotted") => Some((1.5, 3.0)),
        _ => css.dash,
    };
    if css.color == style::Paint::Unset {
        if let Some(Color(r, g, b, _)) = explicit_fill {
            let luminance = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
            css.color = style::Paint::Color(if luminance < 128 {
                Color(255, 255, 255, 255)
            } else {
                Color(28, 34, 46, 255)
            });
        }
    }
    let fill = css.fill.or(Some(t.node_fill));
    let stroke_color = css.stroke.or(Some(t.node_stroke));
    let stroke = stroke_color.map(|color| Stroke {
        color,
        width: css.stroke_width.unwrap_or(t.stroke_width),
        dash: css.dash,
    });
    let geom = geom_of(n);
    if lod == Lod::Plain {
        scene.push(Prim::Path {
            path: r.to_path(0.1),
            fill,
            stroke,
        });
        return;
    }
    let shape = shape_paths::outline(geom, r);
    scene.push(Prim::Path {
        path: shape.outline,
        fill,
        stroke,
    });
    let detail_stroke = stroke.or(Some(Stroke {
        color: t.node_stroke,
        width: t.stroke_width,
        dash: None,
    }));
    for d in shape.details {
        scene.push(Prim::Path {
            path: d,
            fill: None,
            stroke: detail_stroke.map(|s| Stroke { dash: None, ..s }),
        });
    }
    for a in shape.accents {
        scene.push(Prim::Path {
            path: a,
            fill: stroke_color,
            stroke: None,
        });
    }
    let hides = shapes::lookup(&n.shape).is_some_and(|d| d.hides_label);
    if hides {
        return;
    }
    let text = node_label(n, measurer);
    let color = css.color.or(Some(t.text)).unwrap_or(t.text);
    let area = shape_paths::label_rect(geom, r);
    if lod == Lod::Full {
        let bold = setting("weight") == Some("bold");
        let size = match setting("fontSize") {
            Some("12") => 12.0,
            Some("14") => 14.0,
            Some("15") => 15.0,
            _ => FONT,
        };
        for mut p in text_prims(&text, area.center(), size, color, bold) {
            if let (Some(align @ ("left" | "right")), Prim::Text { center, text, .. }) =
                (setting("align"), &mut p)
            {
                let margin = (area.width() - measurer.measure(text, size, bold).width) / 2.0 - 4.0;
                center.x += if align == "left" {
                    -margin.max(0.0)
                } else {
                    margin.max(0.0)
                };
            }
            scene.push(p);
        }
    } else {
        let w = (text.chars().count() as f64 * FONT * 0.55)
            .min(area.width())
            .max(6.0);
        scene.push(label_bar(
            Rect::from_center_size(area.center(), Size::new(w, 4.0)),
            color,
        ));
    }
}

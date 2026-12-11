//! Block scene builder (`DiagramKind::build_scene`): composites, links, blocks drawn with the
//! shape outlines of `alp-graphlike`, block arrows as arrow polygons, spaces as dashed cells and
//! faint column guides. Colours come only from `alp_render::mermaid_theme`.

use super::layout::{self, ARROW_HEAD};
use super::model::{Block, Item, Kind};
use super::syntax::{ArrowDir, Head, Line};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_graphlike::{shape_paths, shapes};
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::{self as mt, Css, Theme};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Size};

pub use alp_mermaid_common::text::display_text;

/// Block text size in px.
pub const FONT: f64 = 14.0;
/// Link label text size.
pub const LABEL_FONT: f64 = 13.0;
/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
const LINE: f64 = 1.3;

/// The CSS of the item with id `id`: the `default` class, its `class` statements, then `style`.
fn css_for(b: &Block, id: &str) -> Css {
    let mut css = Css::default();
    for cd in b.class_defs.iter().filter(|c| c.name == "default" || c.name == "DEFAULT") {
        css.merge(&mt::parse_css(&cd.css));
    }
    for a in b.class_assigns.iter().filter(|a| a.targets.iter().any(|(t, _)| t == id)) {
        for cd in b.class_defs.iter().filter(|c| c.name == a.class) {
            css.merge(&mt::parse_css(&cd.css));
        }
    }
    for s in b.styles.iter().filter(|s| s.targets.iter().any(|(t, _)| t == id)) {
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

fn label_bar(rect: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(rect.x0, rect.center().y - 2.0, rect.x1, rect.center().y + 2.0).to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

/// The outline of a block arrow with the heads of `dirs` inside `r`: one closed path per axis.
pub fn arrow_paths(r: Rect, dirs: &[ArrowDir]) -> Vec<BezPath> {
    let flag = |d: ArrowDir| dirs.contains(&d);
    let (left, right) = (flag(ArrowDir::Left) || flag(ArrowDir::X), flag(ArrowDir::Right) || flag(ArrowDir::X));
    let (up, down) = (flag(ArrowDir::Up) || flag(ArrowDir::Y), flag(ArrowDir::Down) || flag(ArrowDir::Y));
    let mut out = Vec::new();
    // `axis` runs along the arrow from `a0` to `a1`; `cross` across it from `c0` to `c1`.
    let build = |a0: f64, a1: f64, c0: f64, c1: f64, back: bool, fwd: bool, horizontal: bool| {
        let head = ARROW_HEAD.min((a1 - a0) / 2.5).max(4.0);
        let mid = (c0 + c1) / 2.0;
        let t = (c1 - c0) * 0.5;
        let (lo, hi) = (a0 + if back { head } else { 0.0 }, a1 - if fwd { head } else { 0.0 });
        let mut pts: Vec<(f64, f64)> = vec![(lo, mid - t / 2.0), (hi, mid - t / 2.0)];
        if fwd {
            pts.extend([(hi, c0), (a1, mid), (hi, c1)]);
        }
        pts.extend([(hi, mid + t / 2.0), (lo, mid + t / 2.0)]);
        if back {
            pts.extend([(lo, c1), (a0, mid), (lo, c0)]);
        }
        let mut p = BezPath::new();
        for (i, (u, v)) in pts.iter().enumerate() {
            let pt = if horizontal { Point::new(*u, *v) } else { Point::new(*v, *u) };
            if i == 0 {
                p.move_to(pt);
            } else {
                p.line_to(pt);
            }
        }
        p.close_path();
        p
    };
    if left || right || (!up && !down) {
        out.push(build(r.x0, r.x1, r.y0, r.y1, left, right || !left, true));
    }
    if up || down {
        out.push(build(r.y0, r.y1, r.x0, r.x1, up, down, false));
    }
    out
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

fn marker_of(h: Head) -> Marker {
    match h {
        Head::None => Marker::None,
        Head::Arrow => Marker::Arrow,
        Head::Circle => Marker::Circle,
        Head::Cross => Marker::Cross,
    }
}

/// Build the scene of `b` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(b: &Block, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();

    // Composites, outermost first.
    let mut comps: Vec<(usize, &Item)> = b
        .items
        .values()
        .filter(|i| i.kind == Kind::Composite)
        .map(|i| (b.ancestors(i.eid), i))
        .collect();
    comps.sort_by_key(|(d, i)| (*d, i.seq));
    for (_, it) in &comps {
        if let (true, Some(r)) = (visible(it.eid), rect_of(it.eid)) {
            let css = it.id.as_deref().map(|id| css_for(b, id)).unwrap_or_default();
            let fill = css.fill.or(Some(theme.cluster_fill));
            let stroke = css.stroke.or(Some(theme.cluster_stroke)).map(|color| Stroke {
                color,
                width: css.stroke_width.unwrap_or(theme.stroke_width),
                dash: css.dash,
            });
            scene.push(Prim::Path { path: r.to_path(0.1), fill, stroke });
        }
    }
    if cx.lod == Lod::Full {
        guides(&mut scene, b, g, cx, &theme);
    }

    // Links under the blocks.
    let mut labels: Vec<Prim> = Vec::new();
    for e in &b.edges {
        if !visible(e.eid) {
            continue;
        }
        let route = route_of(g, cx, e.eid, rect_of(e.from), rect_of(e.to), e.from == e.to, [e.from, e.to]);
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
        let (width, dash) = match e.style.line {
            Line::Solid => (theme.edge_width, None),
            Line::Thick => (theme.edge_width * 2.0, None),
            Line::Dotted => (theme.edge_width, Some((2.0, 4.0))),
        };
        let stroke = Stroke { color: theme.line, width, dash };
        let start = if e.style.start_arrow { Marker::Arrow } else { Marker::None };
        for p in edge::edge_prims(&route, stroke, start, marker_of(e.style.end), 5.0, theme.node_fill) {
            scene.push(p);
        }
        if let Some(l) = e.label.as_deref().filter(|l| !l.is_empty()) {
            let at = g.label_pos.get(&e.eid).copied().unwrap_or_else(|| midpoint(&route));
            let text = display_text(l);
            let size = cx.measurer.measure(&text, LABEL_FONT, false);
            let rect = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
            labels.push(Prim::Path { path: rect.to_path(0.1), fill: Some(theme.label_bg), stroke: None });
            if cx.lod == Lod::Full {
                labels.extend(text_prims(&text, at, LABEL_FONT, theme.text));
            } else {
                labels.push(label_bar(rect, theme.text));
            }
        }
    }

    for it in b.items.values() {
        let (true, Some(r)) = (visible(it.eid), rect_of(it.eid)) else { continue };
        match it.kind {
            Kind::Composite => {}
            Kind::Space => {
                if cx.lod == Lod::Full {
                    let stroke = Stroke {
                        color: Color(theme.cluster_stroke.0, theme.cluster_stroke.1, theme.cluster_stroke.2, 120),
                        width: 1.0,
                        dash: Some((3.0, 3.0)),
                    };
                    scene.push(Prim::Path { path: r.inset(-1.0).to_path(0.1), fill: None, stroke: Some(stroke) });
                }
            }
            Kind::Node | Kind::Arrow => scene_block(&mut scene, b, it, r, &theme, cx.lod),
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

fn route_of(
    g: &Geometry,
    cx: &SceneContext<'_>,
    eid: ElementId,
    a: Option<Rect>,
    b: Option<Rect>,
    same: bool,
    ends: [ElementId; 2],
) -> Vec<Point> {
    let moved = ends.iter().any(|id| cx.preview.contains_key(id));
    if !moved {
        if let Some(route) = g.routes.get(&eid).filter(|p| p.len() >= 2) {
            return route.clone();
        }
    }
    match (a, b) {
        (Some(ra), Some(rb)) if !same => vec![boundary(ra, rb.center()), boundary(rb, ra.center())],
        (Some(ra), _) if same => {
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

/// Faint vertical lines on the column boundaries of every container.
fn guides(scene: &mut Scene, b: &Block, g: &Geometry, cx: &SceneContext<'_>, t: &Theme) {
    let l = layout::layout(b, cx.measurer);
    let color = Color(t.cluster_stroke.0, t.cluster_stroke.1, t.cluster_stroke.2, 50);
    for (parent, grid) in &l.grids {
        if grid.cols_used < 2 {
            continue;
        }
        // Only guides of containers that are where the geometry says (not while dragging).
        if parent.is_some_and(|p| !g.rects.contains_key(&p)) {
            continue;
        }
        let (y0, y1) = (grid.inner.y0 - 2.0, grid.inner.y1 + 2.0);
        for c in 1..grid.cols_used {
            let x = grid.inner.x0 + c as f64 * (grid.col_w + layout::GAP) - layout::GAP / 2.0;
            let mut p = BezPath::new();
            p.move_to(Point::new(x, y0));
            p.line_to(Point::new(x, y1));
            scene.push(Prim::Path {
                path: p,
                fill: None,
                stroke: Some(Stroke { color, width: 1.0, dash: Some((2.0, 4.0)) }),
            });
        }
    }
}

fn scene_block(scene: &mut Scene, b: &Block, it: &Item, r: Rect, t: &Theme, lod: Lod) {
    let css = it.id.as_deref().map(|id| css_for(b, id)).unwrap_or_default();
    let fill = css.fill.or(Some(t.node_fill));
    let stroke_color = css.stroke.or(Some(t.node_stroke));
    let stroke = stroke_color.map(|color| Stroke {
        color,
        width: css.stroke_width.unwrap_or(t.stroke_width),
        dash: css.dash,
    });
    if lod == Lod::Plain {
        scene.push(Prim::Path { path: r.to_path(0.1), fill, stroke });
        return;
    }
    let mut area = r;
    if it.kind == Kind::Arrow {
        for path in arrow_paths(r, &it.dirs) {
            scene.push(Prim::Path { path, fill, stroke });
        }
    } else {
        let geom = shapes::by_key(&it.shape).map_or(shapes::ShapeGeom::Rect, |d| d.geom);
        let shape = shape_paths::outline(geom, r);
        scene.push(Prim::Path { path: shape.outline, fill, stroke });
        let detail = stroke.map(|s| Stroke { dash: None, ..s });
        for d in shape.details {
            scene.push(Prim::Path { path: d, fill: None, stroke: detail });
        }
        for a in shape.accents {
            scene.push(Prim::Path { path: a, fill: stroke_color, stroke: None });
        }
        area = shape_paths::label_rect(geom, r);
    }
    let text = display_text(it.display());
    if text.is_empty() {
        return;
    }
    let color = css.color.or(Some(t.text)).unwrap_or(t.text);
    if lod == Lod::Full {
        for p in text_prims(&text, area.center(), FONT, color) {
            scene.push(p);
        }
    } else {
        let w = (text.chars().count() as f64 * FONT * 0.55).min(area.width()).max(6.0);
        scene.push(label_bar(Rect::from_center_size(area.center(), Size::new(w, 4.0)), color));
    }
}

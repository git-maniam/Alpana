//! Architecture scene builder (`DiagramKind::build_scene`). A service is its icon (80 px, Mermaid's
//! `iconSize`) with the title below; a group is a dashed frame with its icon and title at the top
//! left; a junction is a small dot; an edge is an orthogonal line between the ports it names, with
//! arrow heads for `<` and `>` and its `-[label]-` at the middle of its longest segment.
//!
//! Icons are [`Prim::Icon`]: pack codes resolve through `alp-icons`; Mermaid's built-in names
//! (`cloud`, `database`, …) and unknown codes draw the placeholder until the built-in set is
//! bundled (M-HLD step 5). A text icon (`service x "λ"`) is its text in a rounded square.
//! Colours come from the Mermaid theme; `dark` follows the theme's `darkMode`.
//!
//! Canvas-only styles (the layout block's `style`, spec §5), by layout key: on an edge `line`
//! (`solid`, `dashed`, `dotted`), `curve` (`orthogonal`, `straight`, `curved`), `width`, `color`
//! (`#RRGGBB`) and `labelT` (0 to 1 along the line); on a group `frame.stroke`, `frame.dash` and
//! `frame.fill` (`#RRGGBB` or `#RRGGBBAA`); on a `shape:` service `shape.stroke`. Vendor icons carry
//! no style (their colours are fixed by the vendor's terms).

use super::model::{Architecture, Icon, Service};
use super::syntax::Port;
use alp_core::layout::{Geometry, SceneContext, StyleMap};
use alp_core::ElementId;
use alp_render::basic_shapes::{circle, rounded_rect};
use alp_render::edge::{edge_prims, Marker};
use alp_render::mermaid_theme::{self as mt, Theme};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Size};

/// Icon size (Mermaid `architecture.iconSize`).
pub const ICON: f64 = 80.0;
/// Title text size.
pub const FONT: f64 = 14.0;
/// Edge label size.
pub const LABEL_FONT: f64 = 12.0;
/// Junction size.
pub const JUNCTION: f64 = 12.0;
/// Group icon size and frame padding.
const GROUP_ICON: f64 = 24.0;
const GROUP_PAD: f64 = 6.0;
/// Gap between a service's icon and its title.
const TITLE_GAP: f64 = 4.0;

/// Size of a service: the icon square and, below it, the title.
pub fn service_size(s: &Service, meas: &dyn TextMeasurer) -> Size {
    match s.title.as_deref().filter(|t| !t.is_empty()) {
        Some(t) => {
            let ts = meas.measure(t, FONT, false);
            Size::new(ICON.max(ts.width), ICON + TITLE_GAP + ts.height)
        }
        None => Size::new(ICON, ICON),
    }
}

/// The icon square at the top centre of a service rectangle.
pub fn icon_box(r: Rect) -> Rect {
    let s = ICON.min(r.width()).min(r.height());
    let x0 = r.center().x - s / 2.0;
    Rect::new(x0, r.y0, x0 + s, r.y0 + s)
}

struct Pal {
    text: Color,
    line: Color,
    frame: Color,
    icon_fill: Color,
    icon_text: Color,
    tint: Color,
    plate: Color,
    dark: bool,
}

fn pal(t: &Theme) -> Pal {
    Pal {
        text: t.text,
        line: t.line,
        frame: t.cluster_stroke,
        icon_fill: t.primary,
        icon_text: t.primary_text,
        tint: t.text,
        // A light backing for vendor art in dark mode: the light text colour of a dark theme.
        plate: t.text,
        dark: t.dark_mode,
    }
}

fn icon_prim(code: &str, rect: Rect, p: &Pal) -> Prim {
    Prim::Icon { code: code.to_owned(), rect, dark: p.dark, tint: p.tint, plate: p.plate }
}

fn text(center: Point, s: &str, size: f64, color: Color) -> Prim {
    Prim::Text { center, text: s.to_owned(), size, color, bold: false }
}

/// One style property of the element with layout key `key`.
fn prop<'a>(styles: &'a StyleMap, key: &str, name: &str) -> Option<&'a str> {
    styles.get(key)?.get(name).map(String::as_str)
}

fn color_prop(styles: &StyleMap, key: &str, name: &str) -> Option<Color> {
    mt::parse_color(prop(styles, key, name)?)
}

/// Dash pattern of a `line` style (same values as the graph kinds): `None` is solid.
fn dash_of(line: Option<&str>) -> Option<(f64, f64)> {
    match line {
        Some("dashed") => Some((6.0, 4.0)),
        Some("dotted") => Some((1.5, 3.0)),
        _ => None,
    }
}

fn outward(p: Port) -> (f64, f64) {
    match p {
        Port::L => (-1.0, 0.0),
        Port::R => (1.0, 0.0),
        Port::T => (0.0, -1.0),
        Port::B => (0.0, 1.0),
    }
}

/// A cubic curve from the first to the last point of `route`, leaving and entering along the
/// port normals with control points 0.4 × the distance out, sampled into a polyline.
fn curved(route: &[Point], from: Port, to: Port) -> Vec<Point> {
    let (p0, p3) = (route[0], route[route.len() - 1]);
    let d = p0.distance(p3) * 0.4;
    let (n0, n1) = (outward(from), outward(to));
    let c1 = Point::new(p0.x + n0.0 * d, p0.y + n0.1 * d);
    let c2 = Point::new(p3.x + n1.0 * d, p3.y + n1.1 * d);
    (0..=24)
        .map(|i| {
            let t = f64::from(i) / 24.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            Point::new(
                w[0] * p0.x + w[1] * c1.x + w[2] * c2.x + w[3] * p3.x,
                w[0] * p0.y + w[1] * c1.y + w[2] * c2.y + w[3] * p3.y,
            )
        })
        .collect()
}

/// The point at fraction `t` of the length of `route`.
fn along(route: &[Point], t: f64) -> Option<Point> {
    let total: f64 = route.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * t.clamp(0.0, 1.0);
    for w in route.windows(2) {
        let l = w[0].distance(w[1]);
        if left <= l || l == 0.0 {
            return Some(w[0].lerp(w[1], if l == 0.0 { 0.0 } else { left / l }));
        }
        left -= l;
    }
    route.last().copied()
}

/// Build the scene of `m` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(m: &Architecture, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = cx.theme();
    let p = pal(&theme);
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let mut scene = Scene::new();

    // Groups, outermost first, so nested frames draw on top.
    let depth = |id: &str| {
        let mut d = 0;
        let mut cur = m.parent_of(id);
        while let Some(pid) = cur {
            d += 1;
            if d > 64 {
                break;
            }
            cur = m.parent_of(pid);
        }
        d
    };
    let mut groups: Vec<_> = m.groups.iter().collect();
    groups.sort_by_key(|grp| depth(&grp.id));
    for grp in groups {
        let (Some(r), true) = (rect_of(grp.eid), visible(grp.eid)) else { continue };
        let key = grp.id.as_str();
        let dash = match prop(cx.styles, key, "frame.dash") {
            Some("solid") => None,
            _ => Some((8.0, 4.0)),
        };
        scene.push(Prim::Path {
            path: rounded_rect(r, 4.0),
            fill: color_prop(cx.styles, key, "frame.fill"),
            stroke: Some(Stroke {
                color: color_prop(cx.styles, key, "frame.stroke").unwrap_or(p.frame),
                width: 1.5,
                dash,
            }),
        });
        if cx.lod == Lod::Plain {
            continue;
        }
        let mut x = r.x0 + GROUP_PAD;
        if let Some(code) = &grp.icon {
            let ir = Rect::from_origin_size((x, r.y0 + GROUP_PAD), (GROUP_ICON, GROUP_ICON));
            scene.push(icon_prim(code, ir, &p));
            x = ir.x1 + GROUP_PAD;
        }
        if let Some(t) = grp.title.as_deref().filter(|t| !t.is_empty()) {
            let w = cx.measurer.measure(t, FONT, false).width;
            scene.push(text(Point::new(x + w / 2.0, r.y0 + GROUP_PAD + GROUP_ICON / 2.0), t, FONT, p.text));
        }
    }

    // Edges. Draw label backgrounds after all lines so another edge cannot cross the text.
    let mut labels = Vec::new();
    for (i, e) in m.edges.iter().enumerate() {
        let Some(route) = g.routes.get(&e.eid) else { continue };
        if !visible(e.eid) || route.len() < 2 {
            continue;
        }
        let key = m.edge_key(i);
        let drawn: Vec<Point> = match prop(cx.styles, &key, "curve") {
            Some("straight") => vec![route[0], route[route.len() - 1]],
            Some("curved") => curved(route, e.lhs.port, e.rhs.port),
            _ => route.clone(),
        };
        let line = color_prop(cx.styles, &key, "color").unwrap_or(p.line);
        let width = prop(cx.styles, &key, "width")
            .and_then(|w| w.parse::<f64>().ok())
            .filter(|w| w.is_finite())
            .map_or(1.5, |w| w.clamp(0.5, 6.0));
        let marker = |on: bool| if on { Marker::Arrow } else { Marker::None };
        scene.prims.extend(edge_prims(
            &drawn,
            Stroke { color: line, width, dash: dash_of(prop(cx.styles, &key, "line")) },
            marker(e.lhs.arrow),
            marker(e.rhs.arrow),
            0.0,
            line,
        ));
        let at = match prop(cx.styles, &key, "labelT").and_then(|t| t.parse::<f64>().ok()) {
            Some(t) if t.is_finite() => along(&drawn, t),
            _ => g.label_pos.get(&e.eid).copied(),
        };
        if let (Some(t), Some(at), true) = (e.title.as_deref(), at, cx.lod == Lod::Full) {
            let size = cx.measurer.measure(t, LABEL_FONT, false);
            let rect = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
            let bg = theme.label_bg;
            labels.push(Prim::Path { path: rect.to_path(0.1), fill: Some(Color(bg.0, bg.1, bg.2, 255)), stroke: None });
            labels.push(text(at, t, LABEL_FONT, p.text));
        }
    }
    scene.prims.extend(labels);

    // Junctions.
    for j in &m.junctions {
        let (Some(r), true) = (rect_of(j.eid), visible(j.eid)) else { continue };
        scene.push(Prim::Path { path: circle(r.center(), JUNCTION / 4.0), fill: Some(p.line), stroke: None });
    }

    // Services.
    for s in &m.services {
        let (Some(r), true) = (rect_of(s.eid), visible(s.eid)) else { continue };
        let ib = icon_box(r);
        match &s.icon {
            Some(Icon::Code(code)) => {
                let mut prim = icon_prim(code, ib, &p);
                if let (Prim::Icon { tint, .. }, Some(c)) = (&mut prim, color_prop(cx.styles, &s.id, "shape.stroke")) {
                    *tint = c;
                }
                scene.push(prim);
            }
            Some(Icon::Text(raw)) => {
                scene.push(Prim::Path { path: rounded_rect(ib, 8.0), fill: Some(p.icon_fill), stroke: None });
                let t = raw.get(1..raw.len().saturating_sub(1)).unwrap_or("");
                if cx.lod != Lod::Plain && !t.is_empty() {
                    scene.push(text(ib.center(), t, ICON * 0.4, p.icon_text));
                }
            }
            None => scene.push(Prim::Path {
                path: ib.to_path(0.1),
                fill: None,
                stroke: Some(Stroke { color: p.frame, width: 1.0, dash: None }),
            }),
        }
        if let (Some(t), false) = (s.title.as_deref().filter(|t| !t.is_empty()), cx.lod == Lod::Plain) {
            let h = cx.measurer.measure(t, FONT, false).height;
            scene.push(text(Point::new(r.center().x, ib.y1 + TITLE_GAP + h / 2.0), t, FONT, p.text));
        }
    }
    scene
}

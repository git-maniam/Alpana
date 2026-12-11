//! Architecture scene builder (`DiagramKind::build_scene`). A service is its icon (80 px, Mermaid's
//! `iconSize`) with the title below; a group is a dashed frame with its icon and title at the top
//! left; a junction is a small dot; an edge is an orthogonal line between the ports it names, with
//! arrow heads for `<` and `>` and its `-[label]-` at the middle of its longest segment.
//!
//! Icons are [`Prim::Icon`]: pack codes resolve through `alp-icons`; Mermaid's built-in names
//! (`cloud`, `database`, …) and unknown codes draw the placeholder until the built-in set is
//! bundled (M-HLD step 5). A text icon (`service x "λ"`) is its text in a rounded square.
//! Colours come from the Mermaid theme; `dark` follows the theme's `darkMode`.

use super::model::{Architecture, Icon, Service};
use alp_core::layout::{Geometry, SceneContext};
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

pub fn label_size(text: &str, meas: &dyn TextMeasurer) -> Size {
    let s = meas.measure(text, LABEL_FONT, false);
    Size::new(s.width + 8.0, s.height + 4.0)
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

/// Build the scene of `m` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(m: &Architecture, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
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
        scene.push(Prim::Path {
            path: rounded_rect(r, 4.0),
            fill: None,
            stroke: Some(Stroke { color: p.frame, width: 1.5, dash: Some((8.0, 4.0)) }),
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

    // Edges.
    for e in &m.edges {
        let Some(route) = g.routes.get(&e.eid) else { continue };
        if !visible(e.eid) {
            continue;
        }
        let marker = |on: bool| if on { Marker::Arrow } else { Marker::None };
        scene.prims.extend(edge_prims(
            route,
            Stroke { color: p.line, width: 1.5, dash: None },
            marker(e.lhs.arrow),
            marker(e.rhs.arrow),
            0.0,
            p.line,
        ));
        if let (Some(t), Some(at), true) = (e.title.as_deref(), g.label_pos.get(&e.eid), cx.lod == Lod::Full) {
            scene.push(text(*at, t, LABEL_FONT, p.text));
        }
    }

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
            Some(Icon::Code(code)) => scene.push(icon_prim(code, ib, &p)),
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

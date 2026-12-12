//! C4: header `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment`.
//!
//! Official docs: <https://mermaid.js.org/syntax/c4.html>
//!
//! Supported: the headers `C4Context`, `C4Container`, `C4Component`, `C4Dynamic` and
//! `C4Deployment`; `title`; people, systems, containers and components (every `_Ext`, `Db` and
//! `Queue` form); `Boundary`, `Enterprise_Boundary`, `System_Boundary`, `Container_Boundary`,
//! `Deployment_Node`, `Node`, `Node_L` and `Node_R` with their `{ }` bodies; `Rel`, `BiRel`,
//! `Rel_U/D/L/R`, `Rel_Back` and `RelIndex`; `UpdateElementStyle`, `UpdateRelStyle` and
//! `UpdateLayoutConfig` (kept as written, `$name=` arguments included); `%%` comments.
//! Canvas (Framework, derived geometry): shapes flow in rows in statement order inside their
//! boundaries, as Mermaid's own C4 layout does, so a drag changes statement order or the
//! boundary an element belongs to and never stores a position. Drop elements and boundaries from
//! the Palette (onto a boundary to nest them), connect two elements for a `Rel`, edit label,
//! technology and description in the Inspector (or rename the alias, which rewrites every
//! relationship that uses it). Removing an element removes its relationships.
//! Unsupported: sprites, tags, links and legends (Mermaid has none), `Lay_*` layout statements,
//! drawing `UpdateRelStyle` offsets; per-element colours need the Python (DAC) route.
//!
//! Gallery: hand-authored illustration
use crate::linedoc::LineKind;
use alp_core::DiagramKind;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, RoundedRect, Shape};

mod grammar;
mod scene;
#[cfg(test)]
mod canvas_tests;

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &LineKind::<grammar::C4>::NEW;

// ---- Gallery illustration ----------------------------------------------------------------

/// Colours of the illustration: the classic C4 blues and greys.
struct Pal {
    person: (Color, Color),
    system: (Color, Color),
    container: (Color, Color),
    external: (Color, Color),
    line: Color,
    muted: Color,
    on_fill: Color,
}

fn pal(dark: bool) -> Pal {
    let c = |r, g, b| Color(r, g, b, 255);
    if dark {
        Pal {
            person: (c(26, 74, 132), c(110, 160, 225)),
            system: (c(36, 104, 186), c(130, 180, 240)),
            container: (c(62, 124, 196), c(150, 195, 245)),
            external: (c(98, 98, 108), c(170, 170, 180)),
            line: c(205, 200, 190),
            muted: c(160, 155, 145),
            on_fill: c(250, 250, 250),
        }
    } else {
        Pal {
            person: (c(8, 66, 123), c(5, 46, 88)),
            system: (c(17, 104, 189), c(11, 74, 140)),
            container: (c(67, 141, 213), c(44, 106, 170)),
            external: (c(124, 124, 134), c(92, 92, 102)),
            line: c(68, 68, 76),
            muted: c(120, 116, 108),
            on_fill: c(255, 255, 255),
        }
    }
}

fn path(s: &mut Scene, path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) {
    s.push(Prim::Path { path, fill, stroke });
}

fn stroke(color: Color, dash: Option<(f64, f64)>) -> Option<Stroke> {
    Some(Stroke {
        color,
        width: 1.5,
        dash,
    })
}

fn rrect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> BezPath {
    RoundedRect::new(x0, y0, x1, y1, r).to_path(0.1)
}

/// `p` cut into dashes (the canvas painter draws solid strokes only).
fn dashed(p: &BezPath, on: f64, off: f64) -> BezPath {
    kurbo::dash(p.iter(), 0.0, &[on, off]).collect()
}

fn polyline(pts: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, &pt) in pts.iter().enumerate() {
        if i == 0 {
            p.move_to(pt);
        } else {
            p.line_to(pt);
        }
    }
    p
}

fn label(s: &mut Scene, x: f64, y: f64, text: &str, size: f64, color: Color, bold: bool) {
    s.push(Prim::Text {
        center: (x, y).into(),
        text: text.to_owned(),
        size,
        color,
        bold,
    });
}

/// A rounded box; `text` (if any) is centred in it.
fn boxed(s: &mut Scene, r: (f64, f64, f64, f64), col: (Color, Color), text: &str, ink: Color) {
    path(
        s,
        rrect(r.0, r.1, r.2, r.3, 4.0),
        Some(col.0),
        stroke(col.1, None),
    );
    if !text.is_empty() {
        label(s, (r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0, text, 12.0, ink, true);
    }
}

/// A line along `pts` ending in an arrow head.
fn arrow(s: &mut Scene, pts: &[(f64, f64)], color: Color) {
    let n = pts.len();
    let (x1, y1) = pts[n - 1];
    let (x0, y0) = pts[n - 2];
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = dx.hypot(dy).max(1e-9);
    let (ux, uy) = (dx / len, dy / len);
    let mut line = pts.to_vec();
    line[n - 1] = (x1 - ux * 4.0, y1 - uy * 4.0);
    path(s, polyline(&line), None, stroke(color, None));
    let (bx, by) = (x1 - ux * 6.5, y1 - uy * 6.5);
    let head = [
        (x1, y1),
        (bx - uy * 3.2, by + ux * 3.2),
        (bx + uy * 3.2, by - ux * 3.2),
        (x1, y1),
    ];
    path(s, polyline(&head), Some(color), None);
}

/// A C4 diagram: a person, the system, external systems, and a boundary with two containers.
fn art(dark: bool) -> Scene {
    let p = pal(dark);
    let mut s = Scene::new();
    // Boundary with its two containers (drawn first so arrows run over its edge).
    path(
        &mut s,
        dashed(&rrect(38.0, 76.0, 204.0, 120.0, 6.0), 5.0, 3.5),
        None,
        stroke(p.muted, None),
    );
    label(&mut s, 68.0, 84.0, "Boundary", 9.5, p.muted, false);
    boxed(&mut s, (52.0, 92.0, 108.0, 114.0), p.container, "Web", p.on_fill);
    boxed(&mut s, (132.0, 92.0, 188.0, 114.0), p.container, "API", p.on_fill);
    // The system links down to the boundary that opens it up.
    path(
        &mut s,
        dashed(&polyline(&[(122.0, 62.0), (122.0, 76.0)]), 2.5, 3.0),
        None,
        stroke(p.muted, None),
    );
    // Person: a box with a head on top.
    boxed(&mut s, (2.0, 22.0, 52.0, 62.0), p.person, "", p.on_fill);
    path(
        &mut s,
        Circle::new((27.0, 15.0), 9.0).to_path(0.1),
        Some(p.person.0),
        stroke(p.person.1, None),
    );
    label(&mut s, 27.0, 46.0, "User", 12.0, p.on_fill, true);
    // The system and its neighbours.
    boxed(&mut s, (92.0, 18.0, 152.0, 62.0), p.system, "System", p.on_fill);
    boxed(&mut s, (186.0, 2.0, 236.0, 30.0), p.external, "Email", p.on_fill);
    boxed(&mut s, (186.0, 38.0, 236.0, 66.0), p.external, "Bank", p.on_fill);
    // Relationships.
    arrow(&mut s, &[(52.0, 44.0), (92.0, 44.0)], p.line);
    label(&mut s, 72.0, 36.0, "uses", 9.5, p.line, false);
    arrow(
        &mut s,
        &[(152.0, 34.0), (169.0, 34.0), (169.0, 16.0), (186.0, 16.0)],
        p.line,
    );
    arrow(&mut s, &[(27.0, 62.0), (27.0, 103.0), (52.0, 103.0)], p.line);
    arrow(&mut s, &[(108.0, 103.0), (132.0, 103.0)], p.line);
    arrow(
        &mut s,
        &[(188.0, 103.0), (211.0, 103.0), (211.0, 66.0)],
        p.line,
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finite(prims: &[Prim]) -> bool {
        prims.iter().all(|p| match p {
            Prim::Path { path, .. } => {
                let b = path.bounding_box();
                [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())
            }
            Prim::Text { center, size, .. } | Prim::RotatedText { center, size, .. } => {
                center.x.is_finite() && center.y.is_finite() && size.is_finite()
            }
            Prim::Group { children, .. } => finite(children),
            Prim::Icon { rect, .. } => [rect.x0, rect.y0, rect.x1, rect.y1].iter().all(|v| v.is_finite()),
        })
    }

    #[test]
    fn gallery_art_exists_for_both_appearances() {
        for dark in [false, true] {
            let scene = KIND.gallery_art(dark).expect("art");
            assert!(!scene.is_empty());
            assert!(finite(&scene.prims));
        }
    }
}

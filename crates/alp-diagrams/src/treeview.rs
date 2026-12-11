//! TreeView: header `treeView-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/treeView.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//!
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;

/// The TreeView diagram type.
struct Treeview;

impl DiagramKind for Treeview {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("treeview")
    }
    fn display_name(&self) -> &'static str {
        "TreeView"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Hierarchy
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["treeView-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["folder tree", "file tree", "directory"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "treeView",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 14, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/treeView.html"
    }
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        Some(illustration(dark))
    }
}

/// A file-explorer style tree: panel, striped rows, folder and file glyphs, elbow connectors.
fn illustration(dark: bool) -> Scene {
    use kurbo::BezPath;
    let p = art::pal(dark);
    let mut s = Scene::new();
    let panel = art::Hue {
        fill: p.soft,
        line: p.ink,
    };
    art::rrect(&mut s, (120.0, 65.0), 236.0, 130.0, 9.0, panel);
    // (depth, is folder, label)
    let rows = [
        (0usize, true, "project"),
        (1, true, "src"),
        (2, false, "main.rs"),
        (2, false, "lib.rs"),
        (1, false, "README"),
    ];
    let row_y = |i: usize| 17.0 + 24.0 * i as f64;
    let gx = |d: usize| 28.0 + 26.0 * d as f64;
    // Selected row highlight.
    art::rrect(&mut s, (120.0, row_y(3)), 222.0, 22.0, 6.0, p.lavender);
    // Connectors first, so glyphs sit on top.
    for (i, &(d, _, _)) in rows.iter().enumerate() {
        if d == 0 {
            continue;
        }
        let parent = (0..i).rev().find(|&j| rows[j].0 + 1 == d).unwrap_or(0);
        let vx = gx(d - 1);
        art::line(&mut s, (vx, row_y(parent) + 8.0), (vx, row_y(i)), p.ink, 1.5);
        art::line(&mut s, (vx, row_y(i)), (gx(d) - 9.0, row_y(i)), p.ink, 1.5);
    }
    for (i, &(d, folder, label)) in rows.iter().enumerate() {
        let (x, y) = (gx(d), row_y(i));
        if folder {
            art::rrect(&mut s, (x - 5.0, y - 5.5), 8.0, 5.0, 1.5, p.yellow);
            art::rrect(&mut s, (x, y + 1.0), 18.0, 12.0, 2.5, p.yellow);
        } else {
            let mut page = BezPath::new();
            page.move_to((x - 6.0, y - 7.5));
            page.line_to((x + 2.0, y - 7.5));
            page.line_to((x + 6.0, y - 3.5));
            page.line_to((x + 6.0, y + 7.5));
            page.line_to((x - 6.0, y + 7.5));
            page.close_path();
            art::path(&mut s, page, Some(p.blue.fill), art::stroke(p.blue.line, 1.5));
            art::line(&mut s, (x + 2.0, y - 7.5), (x + 2.0, y - 3.5), p.blue.line, 1.2);
            art::line(&mut s, (x + 2.0, y - 3.5), (x + 6.0, y - 3.5), p.blue.line, 1.2);
        }
        let w = 13.0 * 0.58 * label.len() as f64;
        art::text(&mut s, (x + 16.0 + w / 2.0, y), label, 13.0, p.text, folder);
    }
    s
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Treeview;

/// Small drawing helpers for the gallery illustration (kept private to this kind).
#[allow(dead_code)]
mod art {
    use alp_render::{Color, Prim, Scene, Stroke};
    use kurbo::{BezPath, Circle, Point, RoundedRect, Shape};

    /// Hue families: a soft fill and a darker stroke of the same hue.
    #[derive(Clone, Copy)]
    pub struct Hue {
        pub fill: Color,
        pub line: Color,
    }

    pub struct Pal {
        pub lavender: Hue,
        pub green: Hue,
        pub yellow: Hue,
        pub pink: Hue,
        pub blue: Hue,
        /// Label colour.
        pub text: Color,
        /// Neutral lines.
        pub ink: Color,
        /// Neutral soft fill.
        pub soft: Color,
    }

    const fn hue(f: (u8, u8, u8), l: (u8, u8, u8)) -> Hue {
        Hue {
            fill: Color(f.0, f.1, f.2, 255),
            line: Color(l.0, l.1, l.2, 255),
        }
    }

    pub fn pal(dark: bool) -> Pal {
        if dark {
            Pal {
                lavender: hue((78, 66, 128), (178, 158, 242)),
                green: hue((38, 90, 60), (112, 202, 142)),
                yellow: hue((116, 92, 30), (238, 198, 84)),
                pink: hue((118, 48, 74), (242, 134, 174)),
                blue: hue((38, 74, 118), (112, 172, 242)),
                text: Color(244, 240, 232, 255),
                ink: Color(196, 186, 174, 255),
                soft: Color(62, 56, 50, 255),
            }
        } else {
            Pal {
                lavender: hue((232, 230, 255), (140, 108, 214)),
                green: hue((214, 244, 222), (66, 156, 96)),
                yellow: hue((255, 244, 200), (206, 158, 30)),
                pink: hue((255, 224, 235), (216, 84, 126)),
                blue: hue((212, 234, 254), (60, 128, 204)),
                text: Color(51, 46, 42, 255),
                ink: Color(122, 112, 102, 255),
                soft: Color(240, 234, 224, 255),
            }
        }
    }

    pub fn stroke(color: Color, width: f64) -> Option<Stroke> {
        Some(Stroke {
            color,
            width,
            dash: None,
        })
    }

    pub fn dashed(color: Color, width: f64, on: f64, off: f64) -> Option<Stroke> {
        Some(Stroke {
            color,
            width,
            dash: Some((on, off)),
        })
    }

    pub fn path(s: &mut Scene, p: BezPath, fill: Option<Color>, st: Option<Stroke>) {
        s.push(Prim::Path {
            path: p,
            fill,
            stroke: st,
        });
    }

    pub fn rrect(s: &mut Scene, c: (f64, f64), w: f64, h: f64, r: f64, hue: Hue) {
        let rr = RoundedRect::new(c.0 - w / 2.0, c.1 - h / 2.0, c.0 + w / 2.0, c.1 + h / 2.0, r);
        path(s, rr.to_path(0.1), Some(hue.fill), stroke(hue.line, 1.5));
    }

    pub fn circle(s: &mut Scene, c: (f64, f64), r: f64, hue: Hue) {
        path(
            s,
            Circle::new(Point::new(c.0, c.1), r).to_path(0.1),
            Some(hue.fill),
            stroke(hue.line, 1.5),
        );
    }

    pub fn line(s: &mut Scene, a: (f64, f64), b: (f64, f64), col: Color, w: f64) {
        let mut p = BezPath::new();
        p.move_to(a);
        p.line_to(b);
        path(s, p, None, stroke(col, w));
    }

    pub fn curve(
        s: &mut Scene,
        a: (f64, f64),
        c1: (f64, f64),
        c2: (f64, f64),
        b: (f64, f64),
        col: Color,
        w: f64,
    ) {
        let mut p = BezPath::new();
        p.move_to(a);
        p.curve_to(c1, c2, b);
        path(s, p, None, stroke(col, w));
    }

    /// A horizontal S-curve from `a` to `b` (tangents horizontal at both ends).
    pub fn s_curve(s: &mut Scene, a: (f64, f64), b: (f64, f64), col: Color, w: f64) {
        let mx = (a.0 + b.0) / 2.0;
        curve(s, a, (mx, a.1), (mx, b.1), b, col, w);
    }

    pub fn text(s: &mut Scene, c: (f64, f64), t: &str, size: f64, col: Color, bold: bool) {
        s.push(Prim::Text {
            center: Point::new(c.0, c.1),
            text: t.to_string(),
            size,
            color: col,
            bold,
        });
    }
}

#[cfg(test)]
mod gallery_tests {
    use super::*;
    use alp_render::Prim;

    fn finite(p: &Prim) -> bool {
        use kurbo::Shape;
        match p {
            Prim::Path { path, .. } => {
                let b = path.bounding_box();
                [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())
            }
            Prim::Text { center, size, .. } | Prim::RotatedText { center, size, .. } => {
                center.x.is_finite() && center.y.is_finite() && *size >= 9.0
            }
            Prim::Group { children, .. } => children.iter().all(finite),
            Prim::Icon { rect, .. } => [rect.x0, rect.y0, rect.x1, rect.y1].iter().all(|v| v.is_finite()),
        }
    }

    #[test]
    fn gallery_art_is_drawn_for_both_appearances() {
        for dark in [false, true] {
            let scene = KIND.gallery_art(dark).expect("art");
            assert!(!scene.is_empty());
            assert!(scene.prims.iter().all(finite));
        }
    }
}

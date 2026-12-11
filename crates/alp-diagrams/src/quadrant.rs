//! Quadrant Chart: header `quadrantChart`.
//!
//! Official docs: <https://mermaid.js.org/syntax/quadrantChart.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Quadrant Chart diagram type.
struct Quadrant;

impl DiagramKind for Quadrant {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("quadrant")
    }
    fn display_name(&self) -> &'static str {
        "Quadrant Chart"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["quadrantChart"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "x-axis", "y-axis", "quadrant-1", "quadrant-2", "quadrant-3", "quadrant-4", "classDef"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["quadrant", "matrix", "priority matrix"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "quadrantChart",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn gallery_art(&self, dark: bool) -> Option<alp_render::Scene> {
        Some(art::scene(dark))
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/quadrantChart.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Quadrant;

/// Gallery illustration: a hand-authored schematic, about 240 x 130 world units around the
/// origin, drawn with the Mermaid pastel palette (light) or deeper fills (dark).
mod art {
    use alp_render::{Color, Prim, Scene, Stroke};
    use kurbo::{BezPath, Circle, Point, RoundedRect, Shape};

    /// Fill of hue `i` (lavender, blue, green, yellow, pink, peach).
    pub(super) fn fill(dark: bool, i: usize) -> Color {
        const L: [(u8, u8, u8); 6] = [
            (222, 214, 250),
            (198, 224, 250),
            (200, 236, 212),
            (252, 236, 178),
            (250, 208, 222),
            (252, 218, 188),
        ];
        const D: [(u8, u8, u8); 6] = [
            (96, 80, 166),
            (50, 100, 164),
            (46, 122, 88),
            (156, 124, 32),
            (164, 66, 104),
            (178, 98, 44),
        ];
        let (r, g, b) = if dark { D[i % 6] } else { L[i % 6] };
        Color(r, g, b, 255)
    }

    /// Stroke colour of hue `i`: darker than the fill on light, lighter on dark.
    pub(super) fn edge(dark: bool, i: usize) -> Color {
        const L: [(u8, u8, u8); 6] = [
            (122, 102, 204),
            (62, 128, 202),
            (56, 150, 100),
            (206, 160, 34),
            (206, 84, 128),
            (214, 124, 52),
        ];
        const D: [(u8, u8, u8); 6] = [
            (180, 164, 244),
            (132, 184, 244),
            (122, 204, 152),
            (242, 204, 92),
            (242, 144, 180),
            (246, 170, 108),
        ];
        let (r, g, b) = if dark { D[i % 6] } else { L[i % 6] };
        Color(r, g, b, 255)
    }

    /// Text and axis colour.
    pub(super) fn ink(dark: bool) -> Color {
        if dark {
            Color(238, 230, 218, 255)
        } else {
            Color(66, 56, 50, 255)
        }
    }


    pub(super) fn alpha(c: Color, a: u8) -> Color {
        Color(c.0, c.1, c.2, a)
    }

    pub(super) fn stroke(color: Color, width: f64) -> Stroke {
        Stroke {
            color,
            width,
            dash: None,
        }
    }

    pub(super) fn add(s: &mut Scene, path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) {
        s.push(Prim::Path { path, fill, stroke });
    }

    pub(super) fn label(s: &mut Scene, x: f64, y: f64, text: &str, size: f64, color: Color) {
        s.push(Prim::Text {
            center: Point::new(x, y),
            text: text.to_string(),
            size,
            color,
            bold: false,
        });
    }

    pub(super) fn line(s: &mut Scene, a: (f64, f64), b: (f64, f64), st: Stroke) {
        let mut p = BezPath::new();
        p.move_to(a);
        p.line_to(b);
        add(s, p, None, Some(st));
    }

    pub(super) fn rrect(
        s: &mut Scene,
        (x0, y0, x1, y1): (f64, f64, f64, f64),
        r: f64,
        fill: Option<Color>,
        st: Option<Stroke>,
    ) {
        let p = RoundedRect::new(x0, y0, x1, y1, r).to_path(0.05);
        add(s, p, fill, st);
    }

    pub(super) fn circle(
        s: &mut Scene,
        (cx, cy): (f64, f64),
        r: f64,
        fill: Option<Color>,
        st: Option<Stroke>,
    ) {
        add(s, Circle::new((cx, cy), r).to_path(0.05), fill, st);
    }

    /// A closed polygon through `pts`.
    pub(super) fn poly(s: &mut Scene, pts: &[(f64, f64)], fill: Option<Color>, st: Option<Stroke>) {
        let mut p = BezPath::new();
        for (i, &pt) in pts.iter().enumerate() {
            if i == 0 {
                p.move_to(pt);
            } else {
                p.line_to(pt);
            }
        }
        p.close_path();
        add(s, p, fill, st);
    }

    /// A filled arrow head at `tip` pointing along (`dx`, `dy`).
    fn head(s: &mut Scene, tip: (f64, f64), (dx, dy): (f64, f64), color: Color) {
        let (nx, ny) = (-dy, dx);
        poly(
            s,
            &[
                tip,
                (tip.0 - 6.0 * dx + 3.0 * nx, tip.1 - 6.0 * dy + 3.0 * ny),
                (tip.0 - 6.0 * dx - 3.0 * nx, tip.1 - 6.0 * dy - 3.0 * ny),
            ],
            Some(color),
            None,
        );
    }

    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        let (x0, x1, y0, y1) = (-96.0, 116.0, -62.0, 50.0);
        let (xm, ym) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        // Quadrants: top right, top left, bottom left, bottom right.
        let quads = [
            ((xm, y0, x1, ym), 2, "Expand"),
            ((x0, y0, xm, ym), 1, "Promote"),
            ((x0, ym, xm, y1), 4, "Re-evaluate"),
            ((xm, ym, x1, y1), 3, "Improve"),
        ];
        for &(r, hue, name) in &quads {
            let tint = if dark { 120 } else { 190 };
            let f = alpha(fill(dark, hue), tint);
            rrect(&mut s, r, 2.0, Some(f), None);
            label(&mut s, (r.0 + r.2) / 2.0, r.1 + 8.0, name, 11.0, ink(dark));
        }
        // Cross hairs.
        let cross = stroke(alpha(ink(dark), 110), 1.0);
        line(&mut s, (xm, y0), (xm, y1), cross);
        line(&mut s, (x0, ym), (x1, ym), cross);
        // Axes with arrow heads.
        let ax = stroke(ink(dark), 1.5);
        line(&mut s, (x0 - 7.0, y1 + 7.0), (x0 - 7.0, y0 - 2.0), ax);
        line(&mut s, (x0 - 7.0, y1 + 7.0), (x1 + 2.0, y1 + 7.0), ax);
        head(&mut s, (x0 - 7.0, y0 - 6.0), (0.0, -1.0), ink(dark));
        head(&mut s, (x1 + 6.0, y1 + 7.0), (1.0, 0.0), ink(dark));
        // Points.
        let pts = [
            (64.0, -42.0, 2),
            (92.0, -22.0, 2),
            (28.0, -26.0, 1),
            (-30.0, -34.0, 1),
            (-62.0, -14.0, 1),
            (-60.0, 22.0, 4),
            (-20.0, 34.0, 4),
            (40.0, 30.0, 3),
            (86.0, 18.0, 3),
        ];
        for &(x, y, hue) in &pts {
            circle(
                &mut s,
                (x, y),
                4.5,
                Some(edge(dark, hue)),
                Some(stroke(fill(dark, hue), 1.5)),
            );
        }
        s
    }
}

#[cfg(test)]
mod gallery_art_tests {
    use super::*;

    #[test]
    fn gallery_art_is_finite_and_not_empty() {
        for dark in [false, true] {
            let scene = KIND.gallery_art(dark).expect("art");
            assert!(!scene.prims.is_empty());
            for prim in &scene.prims {
                if let alp_render::Prim::Path { path, .. } = prim {
                    let b = kurbo::Shape::bounding_box(path);
                    assert!([b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite()));
                }
            }
        }
    }
}

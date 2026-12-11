//! Pie: header `pie`.
//!
//! Official docs: <https://mermaid.js.org/syntax/pie.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Pie diagram type.
struct Pie;

impl DiagramKind for Pie {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("pie")
    }
    fn display_name(&self) -> &'static str {
        "Pie"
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
        &["pie"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["showData", "title"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["pie chart", "donut", "share"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "pie",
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
        "https://mermaid.js.org/syntax/pie.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Pie;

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

    /// Faint structure (grid lines, placeholder text bars).
    pub(super) fn soft(dark: bool) -> Color {
        if dark {
            Color(238, 230, 218, 70)
        } else {
            Color(66, 56, 50, 56)
        }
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


    /// A wedge of the circle at `c` with radius `r` from angle `a0` to `a1` (radians, clockwise
    /// from the +x axis because y points down).
    fn wedge(c: (f64, f64), r: f64, a0: f64, a1: f64) -> BezPath {
        let mut p = BezPath::new();
        p.move_to(c);
        p.line_to((c.0 + r * a0.cos(), c.1 + r * a0.sin()));
        let arc = kurbo::Arc::new(c, (r, r), a0, a1 - a0, 0.0);
        for el in arc.append_iter(0.05) {
            p.push(el);
        }
        p.close_path();
        p
    }

    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        let centre = (-46.0, 1.0);
        let r = 56.0;
        // Share, hue; the second wedge is pulled out of the pie.
        let parts: [(f64, usize); 5] = [(0.38, 1), (0.24, 4), (0.17, 2), (0.12, 3), (0.09, 0)];
        let mut a = -std::f64::consts::FRAC_PI_2;
        for (i, &(share, hue)) in parts.iter().enumerate() {
            let sweep = share * std::f64::consts::TAU;
            let mid = a + sweep / 2.0;
            let pull = if i == 1 { 7.0 } else { 0.0 };
            let c = (centre.0 + pull * mid.cos(), centre.1 + pull * mid.sin());
            add(
                &mut s,
                wedge(c, r, a, a + sweep),
                Some(fill(dark, hue)),
                Some(stroke(edge(dark, hue), 1.5)),
            );
            if share >= 0.17 {
                let t = (c.0 + r * 0.62 * mid.cos(), c.1 + r * 0.62 * mid.sin());
                let text = format!("{:.0}%", share * 100.0);
                label(&mut s, t.0, t.1, &text, 11.0, ink(dark));
            }
            a += sweep;
        }
        // Legend: a dot and a placeholder text bar per slice.
        for (i, &(_, hue)) in parts.iter().enumerate() {
            let y = -40.0 + 20.0 * i as f64;
            circle(
                &mut s,
                (44.0, y),
                5.0,
                Some(fill(dark, hue)),
                Some(stroke(edge(dark, hue), 1.5)),
            );
            let w = [52.0, 40.0, 58.0, 34.0, 46.0][i];
            rrect(&mut s, (56.0, y - 3.0, 56.0 + w, y + 3.0), 3.0, Some(soft(dark)), None);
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

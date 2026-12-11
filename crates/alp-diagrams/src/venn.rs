//! Venn: header `venn-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/venn.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Venn diagram type.
struct Venn;

impl DiagramKind for Venn {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("venn")
    }
    fn display_name(&self) -> &'static str {
        "Venn"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["venn-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["sets", "overlap", "intersection"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "venn",
            theme: "redux-color",
            look: "neo",
            layout: "dagre",
        }
    }
    fn gallery_art(&self, dark: bool) -> Option<alp_render::Scene> {
        Some(art::scene(dark))
    }
    fn since(&self) -> Since {
        Since::new(11, 12, 3)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/venn.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Venn;

/// Gallery illustration: a hand-authored schematic, about 240 x 130 world units around the
/// origin, drawn with the Mermaid pastel palette (light) or deeper fills (dark).
mod art {
    use alp_render::{Color, Prim, Scene, Stroke};
    use kurbo::{BezPath, Circle, Point, Shape};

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



    pub(super) fn circle(
        s: &mut Scene,
        (cx, cy): (f64, f64),
        r: f64,
        fill: Option<Color>,
        st: Option<Stroke>,
    ) {
        add(s, Circle::new((cx, cy), r).to_path(0.05), fill, st);
    }


    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        let r = 44.0;
        // Circles: centre and hue.
        let sets = [((-30.0, -12.0), 1), ((30.0, -12.0), 4), ((0.0, 30.0), 3)];
        for &(c, hue) in &sets {
            circle(
                &mut s,
                c,
                r,
                Some(alpha(fill(dark, hue), if dark { 150 } else { 175 })),
                Some(stroke(edge(dark, hue), 1.8)),
            );
        }
        label(&mut s, -50.0, -22.0, "A", 12.0, ink(dark));
        label(&mut s, 50.0, -22.0, "B", 12.0, ink(dark));
        label(&mut s, 0.0, 50.0, "C", 12.0, ink(dark));
        // The shared centre.
        circle(&mut s, (0.0, 3.0), 3.0, Some(ink(dark)), None);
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

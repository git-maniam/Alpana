//! Treemap: header `treemap-beta`, `treemap`.
//!
//! Official docs: <https://mermaid.js.org/syntax/treemap.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Treemap diagram type.
struct Treemap;

impl DiagramKind for Treemap {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("treemap")
    }
    fn display_name(&self) -> &'static str {
        "Treemap"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Hierarchy
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["treemap-beta", "treemap"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["classDef"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["tree map", "hierarchy", "nested boxes"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "treemap",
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
        "https://mermaid.js.org/syntax/treemap.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Treemap;

/// Gallery illustration: a hand-authored schematic, about 240 x 130 world units around the
/// origin, drawn with the Mermaid pastel palette (light) or deeper fills (dark).
mod art {
    use alp_render::{Color, Prim, Scene, Stroke};
    use kurbo::{BezPath, Point, RoundedRect, Shape};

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



    fn mix(a: Color, b: Color, t: f64) -> Color {
        let m = |x: u8, y: u8| (f64::from(x) * (1.0 - t) + f64::from(y) * t).round() as u8;
        Color(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2), 255)
    }

    /// A section box with a title strip and leaf tiles laid out in `leaves` (fractions of the
    /// content area: x0, y0, x1, y1).
    fn section(
        s: &mut Scene,
        dark: bool,
        (x0, y0, x1, y1): (f64, f64, f64, f64),
        hue: usize,
        title: &str,
        leaves: &[(f64, f64, f64, f64)],
    ) {
        rrect(
            s,
            (x0, y0, x1, y1),
            3.0,
            Some(fill(dark, hue)),
            Some(stroke(edge(dark, hue), 1.5)),
        );
        label(s, (x0 + x1) / 2.0, y0 + 7.5, title, 11.0, ink(dark));
        let (cx0, cy0, cx1, cy1) = (x0 + 3.0, y0 + 15.0, x1 - 3.0, y1 - 3.0);
        let leaf = mix(fill(dark, hue), edge(dark, hue), 0.38);
        for &(a, b, c, d) in leaves {
            let w = cx1 - cx0;
            let h = cy1 - cy0;
            let r = (cx0 + a * w + 1.0, cy0 + b * h + 1.0, cx0 + c * w - 1.0, cy0 + d * h - 1.0);
            rrect(s, r, 2.0, Some(leaf), Some(stroke(edge(dark, hue), 1.0)));
        }
    }

    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        section(
            &mut s,
            dark,
            (-118.0, -62.0, -8.0, 62.0),
            1,
            "Apps",
            &[
                (0.0, 0.0, 0.58, 0.5),
                (0.58, 0.0, 1.0, 0.5),
                (0.0, 0.5, 0.4, 1.0),
                (0.4, 0.5, 1.0, 0.76),
                (0.4, 0.76, 1.0, 1.0),
            ],
        );
        section(
            &mut s,
            dark,
            (-4.0, -62.0, 118.0, 6.0),
            2,
            "Data",
            &[
                (0.0, 0.0, 0.5, 1.0),
                (0.5, 0.0, 1.0, 0.55),
                (0.5, 0.55, 0.75, 1.0),
                (0.75, 0.55, 1.0, 1.0),
            ],
        );
        section(
            &mut s,
            dark,
            (-4.0, 10.0, 54.0, 62.0),
            4,
            "Ops",
            &[(0.0, 0.0, 0.6, 1.0), (0.6, 0.0, 1.0, 0.5), (0.6, 0.5, 1.0, 1.0)],
        );
        section(
            &mut s,
            dark,
            (58.0, 10.0, 118.0, 62.0),
            3,
            "Docs",
            &[(0.0, 0.0, 1.0, 0.56), (0.0, 0.56, 0.5, 1.0), (0.5, 0.56, 1.0, 1.0)],
        );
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

//! XY Chart: header `xychart`, `xychart-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/xyChart.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The XY Chart diagram type.
struct Xychart;

impl DiagramKind for Xychart {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("xychart")
    }
    fn display_name(&self) -> &'static str {
        "XY Chart"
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
        &["xychart", "xychart-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "x-axis", "y-axis", "line", "bar"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["xy", "bar chart", "line chart", "plot"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "xyChart",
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
        "https://mermaid.js.org/syntax/xyChart.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Xychart;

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


    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        let (x0, x1, y0, y1) = (-100.0, 112.0, -42.0, 50.0);
        // Horizontal grid.
        for i in 0..5 {
            let y = y1 - (y1 - y0) * f64::from(i) / 4.0;
            line(&mut s, (x0, y), (x1, y), stroke(soft(dark), 1.0));
        }
        // Bars.
        let vals = [0.38, 0.55, 0.46, 0.74, 0.62, 0.9];
        let slot = (x1 - x0) / vals.len() as f64;
        let mut tops = Vec::new();
        for (i, v) in vals.iter().enumerate() {
            let cx = x0 + slot * (i as f64 + 0.5);
            let top = y1 - (y1 - y0) * v;
            rrect(
                &mut s,
                (cx - slot * 0.3, top, cx + slot * 0.3, y1),
                2.0,
                Some(fill(dark, 1)),
                Some(stroke(edge(dark, 1), 1.5)),
            );
            tops.push((cx, y1 - (y1 - y0) * (v * 0.82 + 0.1)));
        }
        // Line with markers.
        let mut p = BezPath::new();
        for (i, &pt) in tops.iter().enumerate() {
            if i == 0 {
                p.move_to(pt);
            } else {
                p.line_to(pt);
            }
        }
        add(&mut s, p, None, Some(stroke(edge(dark, 4), 2.0)));
        for &pt in &tops {
            circle(
                &mut s,
                pt,
                3.8,
                Some(fill(dark, 4)),
                Some(stroke(edge(dark, 4), 1.5)),
            );
        }
        // Axes.
        let ax = stroke(ink(dark), 1.5);
        line(&mut s, (x0, y0 - 6.0), (x0, y1), ax);
        line(&mut s, (x0, y1), (x1 + 4.0, y1), ax);
        label(&mut s, 0.0, -58.0, "Revenue", 11.0, ink(dark));
        // Tick labels as placeholder bars.
        for i in 0..vals.len() {
            let cx = x0 + slot * (i as f64 + 0.5);
            rrect(&mut s, (cx - 7.0, y1 + 6.0, cx + 7.0, y1 + 9.0), 1.5, Some(soft(dark)), None);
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

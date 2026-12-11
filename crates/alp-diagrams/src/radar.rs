//! Radar: header `radar-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/radar.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Radar diagram type.
struct Radar;

impl DiagramKind for Radar {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("radar")
    }
    fn display_name(&self) -> &'static str {
        "Radar"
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
        &["radar-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["axis", "curve", "max", "min", "showLegend", "ticks", "graticule", "title"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["spider", "web chart", "star chart"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "radar",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn gallery_art(&self, dark: bool) -> Option<alp_render::Scene> {
        Some(art::scene(dark))
    }
    fn since(&self) -> Since {
        Since::new(11, 6, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/radar.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Radar;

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

    /// Vertex `i` of the 5-spoke radar at fraction `f` of the radius.
    fn spoke(c: (f64, f64), r: f64, i: usize, f: f64) -> (f64, f64) {
        let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * i as f64 / 5.0;
        (c.0 + r * f * a.cos(), c.1 + r * f * a.sin())
    }

    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        let c = (-8.0, 4.0);
        let r = 48.0;
        let grid = stroke(alpha(ink(dark), 90), 1.0);
        for ring in 1..=4 {
            let f = f64::from(ring) / 4.0;
            let pts: Vec<_> = (0..5).map(|i| spoke(c, r, i, f)).collect();
            poly(&mut s, &pts, None, Some(grid));
        }
        for i in 0..5 {
            line(&mut s, c, spoke(c, r, i, 1.0), grid);
        }
        let series = [([0.86, 0.6, 0.92, 0.5, 0.72], 1), ([0.5, 0.86, 0.56, 0.82, 0.42], 4)];
        for (vals, hue) in series {
            let pts: Vec<_> = vals.iter().enumerate().map(|(i, &v)| spoke(c, r, i, v)).collect();
            poly(
                &mut s,
                &pts,
                Some(alpha(fill(dark, hue), if dark { 150 } else { 170 })),
                Some(stroke(edge(dark, hue), 1.8)),
            );
            for &p in &pts {
                circle(&mut s, p, 2.6, Some(edge(dark, hue)), None);
            }
        }
        // Spoke names.
        let names = ["Speed", "Power", "Range", "Cost", "Grip"];
        for (i, name) in names.iter().enumerate() {
            let p = spoke(c, r + 10.0, i, 1.0);
            let dx = if i == 0 { 0.0 } else if i < 3 { 12.0 } else { -12.0 };
            label(&mut s, p.0 + dx, p.1, name, 10.5, ink(dark));
        }
        // Legend.
        for (i, hue) in [1, 4].into_iter().enumerate() {
            let y = -12.0 + 20.0 * i as f64;
            circle(
                &mut s,
                (98.0, y),
                5.0,
                Some(fill(dark, hue)),
                Some(stroke(edge(dark, hue), 1.5)),
            );
            rrect(&mut s, (108.0, y - 3.0, 128.0, y + 3.0), 3.0, Some(soft(dark)), None);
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

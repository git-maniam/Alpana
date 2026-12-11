//! Sankey: header `sankey`, `sankey-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/sankey.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
//! Gallery: hand-authored illustration
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Sankey diagram type.
struct Sankey;

impl DiagramKind for Sankey {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("sankey")
    }
    fn display_name(&self) -> &'static str {
        "Sankey"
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
        &["sankey", "sankey-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["flow", "flows"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "sankey",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn gallery_art(&self, dark: bool) -> Option<alp_render::Scene> {
        Some(art::scene(dark))
    }
    fn since(&self) -> Since {
        Since::new(10, 3, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/sankey.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Sankey;

/// Gallery illustration: a hand-authored schematic, about 240 x 130 world units around the
/// origin, drawn with the Mermaid pastel palette (light) or deeper fills (dark).
mod art {
    use alp_render::{Color, Prim, Scene, Stroke};
    use kurbo::{BezPath, Point, RoundedRect, Shape};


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



    /// A flow ribbon from the slot `a0..a1` at x = `xa` to the slot `b0..b1` at x = `xb`.
    fn ribbon(s: &mut Scene, (xa, a0, a1): (f64, f64, f64), (xb, b0, b1): (f64, f64, f64), f: Color) {
        let xm = (xa + xb) / 2.0;
        let mut p = BezPath::new();
        p.move_to((xa, a0));
        p.curve_to((xm, a0), (xm, b0), (xb, b0));
        p.line_to((xb, b1));
        p.curve_to((xm, b1), (xm, a1), (xa, a1));
        p.close_path();
        add(s, p, Some(f), None);
    }

    pub(super) fn scene(dark: bool) -> Scene {
        let mut s = Scene::new();
        let k = 0.88;
        let gap = 6.0;
        let nw = 8.0;
        let xs = [-100.0, -4.0, 92.0];
        // Nodes per column: (value, hue). Flows: (from, to, value), sorted by source then target.
        let cols: [&[(f64, usize)]; 3] = [
            &[(60.0, 1), (36.0, 2)],
            &[(40.0, 0), (34.0, 3), (22.0, 4)],
            &[(50.0, 5), (46.0, 1)],
        ];
        let flows: [(usize, usize, f64); 12] = [
            (0, 2, 30.0),
            (0, 3, 20.0),
            (0, 4, 10.0),
            (1, 2, 10.0),
            (1, 3, 14.0),
            (1, 4, 12.0),
            (2, 5, 28.0),
            (2, 6, 12.0),
            (3, 5, 16.0),
            (3, 6, 18.0),
            (4, 5, 6.0),
            (4, 6, 16.0),
        ];
        // Node top, bottom and the running offsets for flows leaving and entering.
        let mut nodes: Vec<(usize, f64, f64, f64, f64, usize)> = Vec::new();
        for (ci, col) in cols.iter().enumerate() {
            let total: f64 = col.iter().map(|n| n.0 * k).sum::<f64>() + gap * (col.len() - 1) as f64;
            let mut y = -total / 2.0 + 5.0;
            for &(v, hue) in col.iter() {
                nodes.push((ci, y, y + v * k, y, y, hue));
                y += v * k + gap;
            }
        }
        for &(from, to, v) in &flows {
            let h = v * k;
            let (ca, ya0, hue) = (nodes[from].0, nodes[from].3, nodes[from].5);
            let yb0 = nodes[to].4;
            let cb = nodes[to].0;
            nodes[from].3 += h;
            nodes[to].4 += h;
            let f = alpha(edge(dark, hue), if dark { 150 } else { 125 });
            ribbon(
                &mut s,
                (xs[ca] + nw, ya0, ya0 + h),
                (xs[cb], yb0, yb0 + h),
                f,
            );
        }
        for &(ci, top, bottom, _, _, hue) in &nodes {
            rrect(
                &mut s,
                (xs[ci], top, xs[ci] + nw, bottom),
                2.0,
                Some(edge(dark, hue)),
                None,
            );
        }
        for (ci, name) in ["Source", "Process", "Result"].iter().enumerate() {
            label(&mut s, xs[ci] + nw / 2.0, -58.0, name, 11.0, ink(dark));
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

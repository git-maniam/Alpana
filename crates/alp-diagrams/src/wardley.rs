//! Wardley Map: header `wardley-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/wardley.html>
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

/// The Wardley Map diagram type.
struct Wardley;

impl DiagramKind for Wardley {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("wardley")
    }
    fn display_name(&self) -> &'static str {
        "Wardley Map"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["wardley-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["wardley", "value chain", "strategy map"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "wardley-beta",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 14, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/wardley.html"
    }
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        Some(illustration(dark))
    }
}

/// Evolution bands, a value chain of linked components and a dashed evolution arrow.
fn illustration(dark: bool) -> Scene {
    use kurbo::BezPath;
    let p = art::pal(dark);
    let mut s = Scene::new();
    let (x0, x1, top, base) = (14.0, 238.0, 8.0, 100.0);
    // Alternating band backgrounds.
    for (i, x) in [14.0, 70.0, 126.0, 182.0].iter().enumerate() {
        let mut band = BezPath::new();
        band.move_to((*x, top));
        band.line_to((x + 56.0, top));
        band.line_to((x + 56.0, base));
        band.line_to((*x, base));
        band.close_path();
        let fill = if i % 2 == 0 { Some(p.soft) } else { None };
        art::path(&mut s, band, fill, None);
        let label = ["Genesis", "Custom", "Product", "Commodity"][i];
        art::text(&mut s, (x + 28.0, 112.0), label, 11.0, p.ink, false);
    }
    for x in [70.0, 126.0, 182.0] {
        let mut d = BezPath::new();
        d.move_to((x, top));
        d.line_to((x, base));
        art::path(&mut s, d, None, art::dashed(p.ink, 1.0, 3.0, 3.0));
    }
    // Axes with arrowheads.
    art::line(&mut s, (x0, base), (x1 + 2.0, base), p.ink, 1.8);
    art::line(&mut s, (x0, base), (x0, top - 2.0), p.ink, 1.8);
    for pts in [
        [(x1 + 6.0, base), (x1 - 2.0, base - 3.5), (x1 - 2.0, base + 3.5)],
        [(x0, top - 6.0), (x0 - 3.5, top + 2.0), (x0 + 3.5, top + 2.0)],
    ] {
        let mut a = BezPath::new();
        a.move_to(pts[0]);
        a.line_to(pts[1]);
        a.line_to(pts[2]);
        a.close_path();
        art::path(&mut s, a, Some(p.ink), None);
    }
    // Value chain.
    let a = (108.0, 24.0);
    let b = (72.0, 50.0);
    let c = (152.0, 48.0);
    let d = (44.0, 80.0);
    let e = (152.0, 82.0);
    let f = (208.0, 72.0);
    for (u, v) in [(a, b), (a, c), (b, d), (b, e), (c, e), (c, f)] {
        art::line(&mut s, u, v, p.ink, 1.5);
    }
    // Evolution arrow from d to its future position.
    let target = (100.0, 80.0);
    art::path(
        &mut s,
        {
            let mut l = BezPath::new();
            l.move_to((d.0 + 8.0, d.1));
            l.line_to((target.0 - 9.0, target.1));
            l
        },
        None,
        art::dashed(p.pink.line, 1.8, 4.0, 3.0),
    );
    let mut head = BezPath::new();
    head.move_to((target.0 - 8.0, target.1));
    head.line_to((target.0 - 14.0, target.1 - 3.5));
    head.line_to((target.0 - 14.0, target.1 + 3.5));
    head.close_path();
    art::path(&mut s, head, Some(p.pink.line), None);
    art::circle(&mut s, target, 8.0, art::Hue { fill: p.soft, ..p.pink });
    art::circle(&mut s, a, 9.5, p.lavender);
    art::circle(&mut s, b, 8.0, p.blue);
    art::circle(&mut s, c, 8.0, p.green);
    art::circle(&mut s, d, 8.0, p.pink);
    art::circle(&mut s, e, 8.0, p.yellow);
    art::circle(&mut s, f, 8.0, p.green);
    art::text(&mut s, (a.0 - 24.0, a.1 - 5.0), "User", 11.0, p.text, true);
    s
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Wardley;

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

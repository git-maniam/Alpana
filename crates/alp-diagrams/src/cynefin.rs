//! Cynefin: header `cynefin-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/cynefin.html>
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

/// The Cynefin diagram type.
struct Cynefin;

impl DiagramKind for Cynefin {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("cynefin")
    }
    fn display_name(&self) -> &'static str {
        "Cynefin"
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
        &["cynefin-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["complexity", "sense making", "domains"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "cynefin",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 16, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/cynefin.html"
    }
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        Some(illustration(dark))
    }
}

/// A closed, softly wobbling superellipse through 16 points, smoothed with Catmull-Rom curves.
fn blob(c: (f64, f64), rx: f64, ry: f64, phase: f64, e: f64) -> kurbo::BezPath {
    const N: usize = 16;
    let pts: Vec<(f64, f64)> = (0..N)
        .map(|k| {
            let t = k as f64 / N as f64 * std::f64::consts::TAU;
            let (sn, cs) = t.sin_cos();
            let wave = 1.0 + 0.045 * (3.0 * t + phase).sin();
            let ex = cs.signum() * cs.abs().powf(e);
            let ey = sn.signum() * sn.abs().powf(e);
            (c.0 + rx * ex * wave, c.1 + ry * ey * wave)
        })
        .collect();
    let at = |i: usize| pts[i % N];
    let mut path = kurbo::BezPath::new();
    path.move_to(at(0));
    for i in 0..N {
        let (p0, p1, p2, p3) = (at(i + N - 1), at(i), at(i + 1), at(i + 2));
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        path.curve_to(c1, c2, p2);
    }
    path.close_path();
    path
}

/// Four domains around a central confusion area, with soft wavy boundaries.
fn illustration(dark: bool) -> Scene {
    let p = art::pal(dark);
    let mut s = Scene::new();
    let domains = [
        ((62.0, 34.0), p.blue, "Complex", 0.0),
        ((178.0, 34.0), p.green, "Complicated", 1.7),
        ((62.0, 96.0), p.pink, "Chaotic", 3.1),
        ((178.0, 96.0), p.yellow, "Clear", 4.6),
    ];
    for (c, hue, _, phase) in domains {
        art::path(
            &mut s,
            blob(c, 56.0, 31.0, phase, 0.72),
            Some(hue.fill),
            art::stroke(hue.line, 1.8),
        );
    }
    art::path(
        &mut s,
        blob((120.0, 65.0), 33.0, 16.0, 2.2, 1.0),
        Some(p.lavender.fill),
        art::stroke(p.lavender.line, 1.8),
    );
    for (c, _, label, _) in domains {
        let off = if c.1 < 65.0 { -3.0 } else { 3.0 };
        let dx = if c.0 < 120.0 { -8.0 } else { 8.0 };
        art::text(&mut s, (c.0 + dx, c.1 + off), label, 11.0, p.text, true);
    }
    art::text(&mut s, (120.0, 65.0), "Confusion", 11.0, p.text, false);
    s
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Cynefin;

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

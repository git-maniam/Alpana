//! Ishikawa: header `ishikawa-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/ishikawa.html>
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

/// The Ishikawa diagram type.
struct Ishikawa;

impl DiagramKind for Ishikawa {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("ishikawa")
    }
    fn display_name(&self) -> &'static str {
        "Ishikawa"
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
        &["ishikawa-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["fishbone", "cause and effect", "root cause"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "ishikawa",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 12, 3)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/ishikawa.html"
    }
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        Some(illustration(dark))
    }
}

/// A fishbone: spine, fish-head "Effect" box, three bones above and below with sub-bones.
fn illustration(dark: bool) -> Scene {
    use kurbo::BezPath;
    let p = art::pal(dark);
    let mut s = Scene::new();
    let y = 65.0;
    // Tail fork and spine.
    art::line(&mut s, (6.0, y - 14.0), (20.0, y), p.ink, 2.5);
    art::line(&mut s, (6.0, y + 14.0), (20.0, y), p.ink, 2.5);
    art::line(&mut s, (20.0, y), (178.0, y), p.ink, 2.5);
    let top = [p.blue, p.green, p.pink];
    let bottom = [p.yellow, p.lavender, p.blue];
    let labels = ["People", "Method", "Tools"];
    for (i, &j) in [66.0, 118.0, 170.0].iter().enumerate() {
        for (up, hue) in [(true, top[i]), (false, bottom[i])] {
            let dir = if up { -1.0 } else { 1.0 };
            let end = (j - 26.0, y + dir * 42.0);
            art::line(&mut s, end, (j, y), hue.line, 2.0);
            for t in [0.42, 0.74] {
                let px = end.0 + (j - end.0) * t;
                let py = end.1 + (y - end.1) * t;
                art::line(&mut s, (px - 19.0, py), (px, py), hue.line, 1.4);
                art::circle(&mut s, (px - 19.0, py), 2.0, hue);
            }
            art::rrect(&mut s, (end.0 - 2.0, y + dir * 53.0), 46.0, 17.0, 8.5, hue);
            if up {
                art::text(&mut s, (end.0 - 2.0, y + dir * 53.0), labels[i], 11.0, p.text, false);
            }
        }
    }
    // Fish head.
    let mut head = BezPath::new();
    head.move_to((174.0, 40.0));
    head.line_to((208.0, 40.0));
    head.curve_to((228.0, 42.0), (240.0, 54.0), (242.0, y));
    head.curve_to((240.0, 76.0), (228.0, 88.0), (208.0, 90.0));
    head.line_to((174.0, 90.0));
    head.close_path();
    art::path(&mut s, head, Some(p.lavender.fill), art::stroke(p.lavender.line, 2.0));
    art::text(&mut s, (206.0, y), "Effect", 13.0, p.text, true);
    s
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Ishikawa;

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

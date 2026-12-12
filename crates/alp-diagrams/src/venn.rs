//! Venn: header `venn-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/venn.html>
//!
//! Supported: the `venn-beta` header; `title`, `set A["Label"]:size`, `union A,B["Label"]:size`
//! (any number of sets), indented `text` nodes under a set or union, `style` lines (kept as
//! written); `%%` comments.
//! Canvas (DataChart, derived geometry): sets are circles on a ring sized by their `size`;
//! overlaps sit at the centroid of their sets. Drop Sets, Overlaps, Text and a Title from the
//! Palette (Text onto a set), resize a set or overlap to change its size, drag a text node onto
//! another set to move it. Removing a set removes the overlaps that use it.
//! Unsupported: exact area-proportional overlaps (the layout is a ring, not an Euler fit); style
//! lines are preserved but not drawn.
//! Gallery: hand-authored illustration
use crate::linedoc::LineKind;
use alp_core::DiagramKind;
#[allow(unused_imports)]
use alp_render::Scene;

mod grammar;
mod scene;
#[cfg(test)]
mod tests;

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &LineKind::<grammar::Venn>::NEW;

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

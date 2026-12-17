//! Scene primitives shared by the canvas painter and the SVG writer (spec §8.11).
//! No UI toolkit types appear here.

pub mod bands;
pub mod basic_shapes;
pub mod edge;
pub mod lifeline;
pub mod mermaid_theme;
pub mod rough;
pub mod svg;
pub mod text;
mod theme_base;
mod theme_tables;
mod theme_vars;
pub mod uml;

use kurbo::{BezPath, Point, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
    pub dash: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    Path {
        path: BezPath,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Text {
        center: Point,
        text: String,
        size: f64,
        color: Color,
        bold: bool,
    },
    RotatedText {
        center: Point,
        text: String,
        size: f64,
        color: Color,
        bold: bool,
        angle: f64,
    },
    Group {
        clip: Option<Rect>,
        children: Vec<Prim>,
    },
    /// An icon from a bundled pack (`alp-icons`), drawn inside `rect` keeping its aspect ratio.
    /// `code` is the Mermaid code (`prefix:name`). `dark` selects the dark-appearance rule:
    /// dark artwork when the pack has it, else the light artwork on a `plate` backing.
    /// `tint` resolves `currentColor` (basic shapes) and draws the placeholder for an unknown
    /// code. Both colours come from theme tokens.
    Icon {
        code: String,
        rect: Rect,
        dark: bool,
        tint: Color,
        plate: Color,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub prims: Vec<Prim>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, p: Prim) {
        self.prims.push(p);
    }

    pub fn len(&self) -> usize {
        self.prims.len()
    }

    pub fn is_empty(&self) -> bool {
        self.prims.is_empty()
    }

    /// The path outlines of the scene, scaled to fit inside `rect` (aspect ratio kept, centred),
    /// every one drawn as an outline of `color` with stroke width `width`. Text and icons are
    /// left out: this is for the small stroke drawings of palette items. Empty when the scene has
    /// no path or `rect` is degenerate.
    pub fn fitted(&self, rect: Rect, color: Color, width: f64) -> Scene {
        fn bounds(prims: &[Prim], acc: &mut Option<Rect>, depth: usize) {
            if depth > 64 {
                return;
            }
            for p in prims {
                match p {
                    Prim::Path { path, .. } => {
                        let b = kurbo::Shape::bounding_box(path);
                        if [b.x0, b.y0, b.x1, b.y1].iter().all(|n| n.is_finite()) {
                            *acc = Some(acc.map_or(b, |a| a.union(b)));
                        }
                    }
                    Prim::Group { children, .. } => bounds(children, acc, depth + 1),
                    _ => {}
                }
            }
        }
        fn outline(p: &Prim, color: Color, width: f64, out: &mut Vec<Prim>, depth: usize) {
            if depth > 64 {
                return;
            }
            match p {
                Prim::Path { path, .. } => out.push(Prim::Path {
                    path: path.clone(),
                    fill: None,
                    stroke: Some(Stroke {
                        color,
                        width,
                        dash: None,
                    }),
                }),
                Prim::Group { children, .. } => {
                    for c in children {
                        outline(c, color, width, out, depth + 1);
                    }
                }
                _ => {}
            }
        }
        let mut b = None;
        bounds(&self.prims, &mut b, 0);
        let Some(b) = b else {
            return Scene::new();
        };
        let (bw, bh) = (b.width().max(1e-6), b.height().max(1e-6));
        let scale = (rect.width() / bw).min(rect.height() / bh);
        if !scale.is_finite() || scale <= 0.0 {
            return Scene::new();
        }
        let a = kurbo::Affine::translate(rect.center().to_vec2())
            * kurbo::Affine::scale(scale)
            * kurbo::Affine::translate(-b.center().to_vec2());
        let mut flat = Vec::new();
        for p in &self.prims {
            outline(p, color, width / scale, &mut flat, 0);
        }
        Scene {
            prims: flat.iter().map(|p| p.transformed(a)).collect(),
        }
    }

    /// A copy moved by `(dx, dy)` (world units). Used to place one scene inside another.
    pub fn translated(&self, dx: f64, dy: f64) -> Scene {
        Scene {
            prims: self.prims.iter().map(|p| p.translated(dx, dy)).collect(),
        }
    }
}

impl Prim {
    /// A copy under `a`, which is taken to be a scale and a translation. Sizes (text, stroke
    /// widths) grow with the scale.
    pub fn transformed(&self, a: kurbo::Affine) -> Prim {
        let k = a.determinant().abs().sqrt();
        match self {
            Prim::Path { path, fill, stroke } => {
                let mut path = path.clone();
                path.apply_affine(a);
                Prim::Path {
                    path,
                    fill: *fill,
                    stroke: stroke.map(|s| Stroke {
                        width: s.width * k,
                        dash: s.dash.map(|(d, g)| (d * k, g * k)),
                        ..s
                    }),
                }
            }
            Prim::Text {
                center,
                text,
                size,
                color,
                bold,
            } => Prim::Text {
                center: a * *center,
                text: text.clone(),
                size: size * k,
                color: *color,
                bold: *bold,
            },
            Prim::RotatedText {
                center,
                text,
                size,
                color,
                bold,
                angle,
            } => Prim::RotatedText {
                center: a * *center,
                text: text.clone(),
                size: size * k,
                color: *color,
                bold: *bold,
                angle: *angle,
            },
            Prim::Group { clip, children } => Prim::Group {
                clip: clip.map(|r| a.transform_rect_bbox(r)),
                children: children.iter().map(|c| c.transformed(a)).collect(),
            },
            Prim::Icon {
                code,
                rect,
                dark,
                tint,
                plate,
            } => Prim::Icon {
                code: code.clone(),
                rect: a.transform_rect_bbox(*rect),
                dark: *dark,
                tint: *tint,
                plate: *plate,
            },
        }
    }

    /// A copy moved by `(dx, dy)`.
    pub fn translated(&self, dx: f64, dy: f64) -> Prim {
        let by = kurbo::Vec2::new(dx, dy);
        match self {
            Prim::Path { path, fill, stroke } => {
                let mut path = path.clone();
                path.apply_affine(kurbo::Affine::translate(by));
                Prim::Path {
                    path,
                    fill: *fill,
                    stroke: *stroke,
                }
            }
            Prim::Text {
                center,
                text,
                size,
                color,
                bold,
            } => Prim::Text {
                center: *center + by,
                text: text.clone(),
                size: *size,
                color: *color,
                bold: *bold,
            },
            Prim::RotatedText {
                center,
                text,
                size,
                color,
                bold,
                angle,
            } => Prim::RotatedText {
                center: *center + by,
                text: text.clone(),
                size: *size,
                color: *color,
                bold: *bold,
                angle: *angle,
            },
            Prim::Group { clip, children } => Prim::Group {
                clip: clip.map(|r| r + by),
                children: children.iter().map(|c| c.translated(dx, dy)).collect(),
            },
            Prim::Icon {
                code,
                rect,
                dark,
                tint,
                plate,
            } => Prim::Icon {
                code: code.clone(),
                rect: *rect + by,
                dark: *dark,
                tint: *tint,
                plate: *plate,
            },
        }
    }
}

/// Level of detail (spec §8.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lod {
    /// Zoom >= 25 %: everything drawn.
    Full,
    /// Zoom < 25 %: labels become grey bars.
    Bars,
    /// Zoom < 8 %: plain rectangles.
    Plain,
}

impl Lod {
    pub fn for_zoom(zoom: f64) -> Lod {
        if zoom < 0.08 {
            Lod::Plain
        } else if zoom < 0.25 {
            Lod::Bars
        } else {
            Lod::Full
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_moves_every_primitive() {
        let mut inner = Scene::new();
        inner.push(Prim::Text {
            center: Point::new(1.0, 2.0),
            text: "a".into(),
            size: 10.0,
            color: Color(0, 0, 0, 255),
            bold: false,
        });
        let mut s = Scene::new();
        s.push(Prim::Group {
            clip: Some(Rect::new(0.0, 0.0, 4.0, 4.0)),
            children: inner.prims,
        });
        let moved = s.translated(10.0, 20.0);
        let Prim::Group { clip, children } = &moved.prims[0] else {
            panic!("group expected")
        };
        assert_eq!(*clip, Some(Rect::new(10.0, 20.0, 14.0, 24.0)));
        assert!(
            matches!(&children[0], Prim::Text { center, .. } if *center == Point::new(11.0, 22.0))
        );
        assert_eq!(s.translated(0.0, 0.0), s);
    }

    #[test]
    fn lod_thresholds() {
        assert_eq!(Lod::for_zoom(1.0), Lod::Full);
        assert_eq!(Lod::for_zoom(0.25), Lod::Full);
        assert_eq!(Lod::for_zoom(0.249), Lod::Bars);
        assert_eq!(Lod::for_zoom(0.08), Lod::Bars);
        assert_eq!(Lod::for_zoom(0.0799), Lod::Plain);
    }
}

#[cfg(test)]
mod fitted_tests {
    use super::*;

    #[test]
    fn fitted_scales_into_the_rect_and_keeps_the_width() {
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        path.line_to((10.0, 0.0));
        path.line_to((10.0, 5.0));
        let mut scene = Scene::new();
        scene.push(Prim::Path {
            path,
            fill: None,
            stroke: None,
        });
        scene.push(Prim::Text {
            center: Point::new(1.0, 1.0),
            text: "x".into(),
            size: 4.0,
            color: Color(0, 0, 0, 255),
            bold: false,
        });
        let r = Rect::new(100.0, 100.0, 120.0, 120.0);
        let out = scene.fitted(r, Color(1, 2, 3, 255), 1.5);
        assert_eq!(out.len(), 1);
        let Prim::Path { path, stroke, .. } = &out.prims[0] else {
            panic!("path");
        };
        let b = kurbo::Shape::bounding_box(path);
        assert!((b.width() - 20.0).abs() < 1e-9);
        assert!((b.center().x - 110.0).abs() < 1e-9);
        assert!((stroke.unwrap().width - 1.5).abs() < 1e-9);
        assert!(Scene::new().fitted(r, Color(0, 0, 0, 255), 1.0).is_empty());
    }
}

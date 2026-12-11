//! Scene primitives shared by the canvas painter and the SVG writer (spec §8.11).
//! No UI toolkit types appear here.

pub mod bands;
pub mod basic_shapes;
pub mod edge;
pub mod lifeline;
pub mod mermaid_theme;
pub mod svg;
pub mod text;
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
    fn lod_thresholds() {
        assert_eq!(Lod::for_zoom(1.0), Lod::Full);
        assert_eq!(Lod::for_zoom(0.25), Lod::Full);
        assert_eq!(Lod::for_zoom(0.249), Lod::Bars);
        assert_eq!(Lod::for_zoom(0.08), Lod::Bars);
        assert_eq!(Lod::for_zoom(0.0799), Lod::Plain);
    }
}

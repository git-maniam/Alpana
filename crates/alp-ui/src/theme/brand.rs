//! Typed brand constants and palettes generated from `resources/brand/tokens.json`.
//!
//! The values come from `build.rs`; there are no colour literals in this file. To change a
//! colour, edit `tokens.json` and rebuild (see `resources/brand/README.md`).

/// An sRGB colour with straight (unmultiplied) alpha, usable in `const` contexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
    /// Alpha, 0 (transparent) to 255 (opaque), not premultiplied.
    pub a: u8,
}

impl Rgba {
    /// Builds a colour from its four channels.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Converts to an egui colour (premultiplied internally by egui).
    pub fn color32(self) -> egui::Color32 {
        egui::Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }

    /// WCAG relative luminance of the colour, ignoring alpha.
    pub fn luminance(self) -> f64 {
        fn lin(c: u8) -> f64 {
            let v = f64::from(c) / 255.0;
            if v <= 0.039_28 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// Composites `self` over an opaque `bg` and returns the opaque result.
    pub fn over(self, bg: Rgba) -> Rgba {
        let a = u32::from(self.a);
        let mix = |f: u8, b: u8| ((u32::from(f) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
        Rgba::new(mix(self.r, bg.r), mix(self.g, bg.g), mix(self.b, bg.b), 255)
    }

    /// WCAG contrast ratio (1.0 to 21.0) between two colours, alpha ignored.
    pub fn contrast(self, other: Rgba) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

include!(concat!(env!("OUT_DIR"), "/brand_tokens.rs"));

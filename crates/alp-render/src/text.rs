//! Text measurement shared by layout, scene building and export, so the canvas and exports agree
//! (spec §8.11). The UI supplies a measurer backed by the real fonts; [`ApproxMeasurer`] is the
//! deterministic fallback for tests and headless export.

use kurbo::Size;

/// Measures single- or multi-line text. Lines are separated by `\n`.
pub trait TextMeasurer {
    /// Width and height of `text` set at `size` points (regular or bold).
    fn measure(&self, text: &str, size: f64, bold: bool) -> Size;
}

/// A deterministic estimate: every character is `0.55 em` wide (`0.6 em` bold), line height
/// `1.3 em`. Good enough for tests and layout when no font metrics are available.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApproxMeasurer;

impl TextMeasurer for ApproxMeasurer {
    fn measure(&self, text: &str, size: f64, bold: bool) -> Size {
        let per_char = if bold { 0.6 } else { 0.55 } * size;
        let mut lines = 0usize;
        let mut widest = 0usize;
        for l in text.split('\n') {
            lines += 1;
            widest = widest.max(l.chars().count());
        }
        Size::new(widest as f64 * per_char, lines.max(1) as f64 * size * 1.3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approx_is_deterministic_and_multiline() {
        let m = ApproxMeasurer;
        let one = m.measure("abcd", 10.0, false);
        let two = m.measure("abcd\nab", 10.0, false);
        assert_eq!(one.width, 22.0);
        assert_eq!(two.width, 22.0);
        assert!((two.height - 2.0 * one.height).abs() < 1e-9);
        assert_eq!(m.measure("", 10.0, false).height, 13.0);
    }
}

//! Text measurement with the real egui fonts, so layout and scene building agree with what the
//! canvas paints.

use alp_render::text::TextMeasurer;
use egui::Color32;
use kurbo::Size;

/// Measures text with the fonts loaded into an egui [`egui::Context`], using the diagram font
/// family ([`crate::diagram_font`]) so layout agrees with what the canvas paints.
///
/// When no bold face is registered, bold text is measured as regular text widened by 8 %.
#[derive(Clone)]
pub struct EguiMeasurer {
    ctx: egui::Context,
}

impl EguiMeasurer {
    /// A measurer backed by `ctx`'s fonts. `Context` is a cheap shared handle.
    pub fn new(ctx: &egui::Context) -> Self {
        Self { ctx: ctx.clone() }
    }
}

impl TextMeasurer for EguiMeasurer {
    fn measure(&self, text: &str, size: f64, bold: bool) -> Size {
        let size = if size.is_finite() {
            size.clamp(1.0, 1000.0)
        } else {
            14.0
        };
        let font = crate::diagram_font_weight(&self.ctx, size as f32, bold);
        let has_bold = font.family == egui::FontFamily::Name(crate::DIAGRAM_FONT_BOLD.into());
        let galley = self
            .ctx
            .fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, Color32::WHITE));
        let s = galley.size();
        let widen = if bold && !has_bold { 1.08 } else { 1.0 };
        Size::new(f64::from(s.x) * widen, f64::from(s.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measurer() -> EguiMeasurer {
        let ctx = egui::Context::default();
        // Fonts are available after the first pass.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        EguiMeasurer::new(&ctx)
    }

    #[test]
    fn wider_text_and_more_lines_measure_larger() {
        let m = measurer();
        let a = m.measure("ab", 14.0, false);
        let b = m.measure("abcdefgh", 14.0, false);
        assert!(b.width > a.width && a.width > 0.0);
        let two = m.measure("ab\nab", 14.0, false);
        assert!(two.height > a.height * 1.5, "{two:?} vs {a:?}");
        assert!((two.width - a.width).abs() < 0.5);
    }

    #[test]
    fn size_scales_and_bold_is_wider() {
        let m = measurer();
        let s = m.measure("Hello", 10.0, false);
        let l = m.measure("Hello", 20.0, false);
        assert!(l.width > s.width * 1.8);
        assert!(m.measure("Hello", 10.0, true).width > s.width);
    }

    #[test]
    fn empty_and_absurd_input_do_not_panic() {
        let m = measurer();
        let _ = m.measure("", 14.0, false);
        let _ = m.measure("x", f64::NAN, false);
        let _ = m.measure("x", -5.0, true);
        let _ = m.measure("x", 1e9, false);
    }
}

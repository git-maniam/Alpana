//! The Mermaid and Python icons under every gallery card (spec §7.2).
//!
//! Two sketches (`resources/ui/`), decoded once per state and cached as textures. The greyed
//! state is the same drawing in grey and faded, so a card can show at a glance which formats
//! it can produce.

use egui::{Color32, Context, TextureHandle};

const MERMAID: &[u8] = include_bytes!("../../../resources/ui/format-mermaid.png");
const PYTHON: &[u8] = include_bytes!("../../../resources/ui/format-python.png");

/// A format a gallery entry can produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Mermaid text.
    Mermaid,
    /// Generated Python (spec §9.8).
    Python,
}

fn image(format: Format, enabled: bool) -> Option<egui::ColorImage> {
    let mut image = crate::badge::decode(match format {
        Format::Mermaid => MERMAID,
        Format::Python => PYTHON,
    })?;
    if !enabled {
        for p in image.pixels_mut() {
            let [r, g, b, a] = p.to_srgba_unmultiplied();
            let luma = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) as u8;
            *p = Color32::from_rgba_unmultiplied(luma, luma, luma, (f32::from(a) * 0.3) as u8);
        }
    }
    Some(image)
}

/// The texture of `format`'s icon, in full colour when `enabled` and greyed out otherwise.
pub fn texture(ctx: &Context, format: Format, enabled: bool) -> Option<TextureHandle> {
    let id = egui::Id::NULL.with(("alp_format_icon", format, enabled));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let t = ctx.load_texture(
        format!("format-{format:?}-{enabled}"),
        image(format, enabled)?,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_icons_decode_in_both_states() {
        for format in [Format::Mermaid, Format::Python] {
            for enabled in [false, true] {
                let img = image(format, enabled).expect("decodes");
                assert_eq!(img.resolution(), [128, 128]);
            }
        }
    }

    #[test]
    fn the_greyed_icon_has_no_colour_and_is_fainter() {
        let on = image(Format::Python, true).unwrap();
        let off = image(Format::Python, false).unwrap();
        for (a, b) in on.pixels().iter().zip(off.pixels()) {
            let [r, g, bl, alpha] = b.to_srgba_unmultiplied();
            assert!(r == g && g == bl);
            assert!(alpha <= a.to_srgba_unmultiplied()[3]);
        }
    }
}

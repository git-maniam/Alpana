//! The small "Make in India" mark at the foot of the palette. One artwork per appearance (dark
//! art on light panels, light art on dark ones), decoded once and cached as a texture.

use egui::{TextureHandle, Ui};

const LIGHT: &[u8] = include_bytes!("../../../resources/brand/make-in-india/light.png");
const DARK: &[u8] = include_bytes!("../../../resources/brand/make-in-india/dark.png");

/// Width of the mark on screen, in points. Small enough to sit quietly under the palette.
const WIDTH: f32 = 60.0;
/// Gap from the panel edge, matching the palette tiles.
const LEFT: f32 = 4.0;
/// Height of the strip that holds it, in points.
pub const STRIP_H: f32 = 50.0;

pub(crate) fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &buf[..info.buffer_size()],
    ))
}

fn texture(ui: &Ui, dark: bool) -> Option<TextureHandle> {
    let id = egui::Id::NULL.with(("alp_make_in_india", dark));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let image = decode(if dark { DARK } else { LIGHT })?;
    let t = ui.ctx().load_texture(
        format!("make-in-india-{dark}"),
        image,
        egui::TextureOptions::LINEAR,
    );
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// Draw the mark in the left corner of the space `ui` has left, in line with the palette tiles.
pub fn make_in_india(ui: &mut Ui, dark: bool) {
    let Some(tex) = texture(ui, dark) else { return };
    let size = tex.resolution_vec2();
    let scale = WIDTH / size.x;
    ui.add_space(((STRIP_H - size.y * scale) / 2.0).max(0.0));
    ui.horizontal(|ui| {
        ui.add_space(LEFT);
        ui.add(egui::Image::new((tex.id(), size * scale)))
            .on_hover_text("Make in India");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_artworks_decode() {
        for bytes in [LIGHT, DARK] {
            let image = decode(bytes).expect("decodes to RGBA");
            assert_eq!(image.resolution(), [256, 165]);
        }
    }
}

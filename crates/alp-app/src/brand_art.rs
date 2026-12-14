//! Brand artwork for the About window and the welcome screen: the Latin wordmark, rasterised
//! from `resources/brand/wordmark/` for the current appearance and cached as a texture.

use egui::{Context, TextureHandle};
use resvg::{tiny_skia, usvg};

const LIGHT_SVG: &str = include_str!("../../../resources/brand/wordmark/alpana-latin-light.svg");
const DARK_SVG: &str = include_str!("../../../resources/brand/wordmark/alpana-latin-dark.svg");

/// Raster width in pixels: enough for a 2x display at the widest size the app draws.
const RASTER_W: u32 = 960;

/// The wordmark textures, one per appearance, built on first use.
#[derive(Default)]
pub struct Wordmark {
    light: Option<TextureHandle>,
    dark: Option<TextureHandle>,
}

/// Render `svg` at [`RASTER_W`] pixels wide, keeping its aspect ratio. Straight-alpha RGBA.
pub fn rasterize(svg: &str) -> Option<([usize; 2], Vec<u8>)> {
    let tree =
        usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let size = tree.size();
    let scale = RASTER_W as f32 / size.width();
    let height = (size.height() * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(RASTER_W, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = Vec::with_capacity((RASTER_W * height * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(([RASTER_W as usize, height as usize], rgba))
}

impl Wordmark {
    /// The wordmark for the appearance: dark ink on light surfaces, rice ink on dark ones.
    pub fn texture(&mut self, ctx: &Context, dark: bool) -> Option<&TextureHandle> {
        let (slot, svg) = if dark {
            (&mut self.dark, DARK_SVG)
        } else {
            (&mut self.light, LIGHT_SVG)
        };
        if slot.is_none() {
            let (size, rgba) = rasterize(svg)?;
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
            *slot = Some(ctx.load_texture(
                if dark {
                    "wordmark-dark"
                } else {
                    "wordmark-light"
                },
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        slot.as_ref()
    }

    /// Height for a given display width, from the artwork's aspect ratio (710 x 232).
    pub fn height_for(width: f32) -> f32 {
        width * 232.0 / 710.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_wordmarks_rasterise_with_visible_ink_and_transparent_corners() {
        for svg in [LIGHT_SVG, DARK_SVG] {
            let ([w, h], rgba) = rasterize(svg).expect("renders");
            assert_eq!(w, RASTER_W as usize);
            assert_eq!(rgba.len(), w * h * 4);
            assert_eq!(rgba[3], 0, "the corner is transparent");
            assert!(rgba.chunks(4).filter(|p| p[3] > 200).count() > 2000);
        }
    }

    #[test]
    fn the_two_variants_use_different_ink() {
        let ink = |svg| {
            let (_, rgba) = rasterize(svg).unwrap();
            let p = rgba.chunks(4).find(|p| p[3] == 255).unwrap();
            (p[0], p[1], p[2])
        };
        assert_ne!(ink(LIGHT_SVG), ink(DARK_SVG));
    }
}

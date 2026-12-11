//! SVG → RGBA with resvg (feature `raster`).

use crate::Pick;
use resvg::tiny_skia::{self, FillRule, Paint, PathBuilder, Pixmap, Transform};
use resvg::usvg;

/// Straight-alpha (not premultiplied) RGBA8 pixels, row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Largest side [`rasterize`] accepts, in pixels.
pub const MAX_PX: u32 = 2048;

/// Render `pick` into a `width` × `height` image. The icon keeps its aspect ratio and is centred.
/// `tint` resolves `currentColor`; `plate` is the backing-plate colour drawn when
/// [`Pick::plate`] is set (a rounded rectangle filling the image).
pub fn rasterize(
    pick: Pick<'_>,
    width: u32,
    height: u32,
    tint: [u8; 3],
    plate: [u8; 4],
) -> Result<Rgba, String> {
    if width == 0 || height == 0 || width > MAX_PX || height > MAX_PX {
        return Err(format!("bad raster size {width}x{height}"));
    }
    let icon = pick.icon;
    let doc = icon.svg_document(tint);
    let tree = usvg::Tree::from_str(&doc, &usvg::Options::default(), &usvg::Resolvers::default())
        .map_err(|e| e.to_string())?;
    let mut pixmap = Pixmap::new(width, height).ok_or("pixmap allocation failed")?;
    let (w, h) = (width as f32, height as f32);
    let mut inset = 0.0;
    if pick.plate {
        let r = w.min(h) * 0.12;
        if let Some(path) = rounded_rect(0.0, 0.0, w, h, r) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(plate[0], plate[1], plate[2], plate[3]);
            paint.anti_alias = true;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        inset = w.min(h) * 0.1;
    }
    let size = tree.size();
    let (avail_w, avail_h) = (w - 2.0 * inset, h - 2.0 * inset);
    let scale = (avail_w / size.width()).min(avail_h / size.height());
    let tx = inset + (avail_w - size.width() * scale) / 2.0;
    let ty = inset + (avail_h - size.height() * scale) / 2.0;
    resvg::render(
        &tree,
        Transform::from_row(scale, 0.0, 0.0, scale, tx, ty),
        &mut pixmap.as_mut(),
    );
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        pixels.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;

    const TINT: [u8; 3] = [0x33, 0x33, 0x33];
    const PLATE: [u8; 4] = [0xf2, 0xf2, 0xf2, 0xff];

    fn alpha_pixels(img: &Rgba) -> usize {
        img.pixels.chunks(4).filter(|p| p[3] > 0).count()
    }

    /// usvg is stricter than browsers: every bundled icon, light and dark, must parse and draw.
    #[test]
    fn every_bundled_icon_rasterizes() {
        let r = registry();
        let mut count = 0;
        let mut failures = Vec::new();
        for prefix in r.prefixes() {
            for name in r.names(prefix) {
                let code = format!("{prefix}:{name}");
                let res = r.resolve(&code).unwrap();
                for dark in [false, true] {
                    let pick = res.pick(dark);
                    match rasterize(pick, 64, 64, TINT, PLATE) {
                        Ok(img) if alpha_pixels(&img) > 0 => count += 1,
                        Ok(_) => failures.push(format!("{code} (dark={dark}): blank")),
                        Err(e) => failures.push(format!("{code} (dark={dark}): {e}")),
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} failures:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert!(count > 3000, "{count}");
    }

    #[test]
    fn keeps_aspect_ratio_and_centres() {
        let res = registry().resolve("shape:circle").unwrap();
        let img = rasterize(res.pick(false), 100, 50, TINT, PLATE).unwrap();
        // The circle fits the 50 px height: columns near the left and right edges stay empty.
        let col_alpha = |x: u32| {
            (0..50)
                .map(|y| img.pixels[((y * 100 + x) * 4 + 3) as usize] as u32)
                .sum::<u32>()
        };
        assert_eq!(col_alpha(5), 0);
        assert_eq!(col_alpha(94), 0);
        assert!(col_alpha(30) > 0, "stroke starts near x = 29");
    }

    #[test]
    fn tint_and_plate() {
        let shape = registry().resolve("shape:rect").unwrap();
        let img = rasterize(shape.pick(false), 48, 48, [255, 0, 0], PLATE).unwrap();
        let px = img
            .pixels
            .chunks(4)
            .find(|p| p[3] == 255)
            .expect("opaque stroke pixel");
        assert_eq!(&px[..3], &[255, 0, 0], "currentColor follows the tint");

        let gcp = registry().resolve("gcp:cloud-run").unwrap();
        let img = rasterize(gcp.pick(true), 48, 48, TINT, PLATE).unwrap();
        assert_eq!(
            &img.pixels[(24 * 48 + 2) * 4..(24 * 48 + 2) * 4 + 4],
            &PLATE,
            "plate edge"
        );
    }

    /// Spec §13.3: a cold first draw of 300 distinct icons takes 150 ms or less (release build).
    /// The registry is fresh, so the time includes decompressing and parsing each pack. Run with
    /// `cargo test -p alp-icons --release -- --ignored --nocapture cold_first_draw`.
    #[test]
    #[ignore = "perf"]
    fn cold_first_draw_of_300_icons() {
        let r = crate::Registry::from_parts(crate::packs::PACKS, crate::packs::ALIASES);
        let start = std::time::Instant::now();
        let mut codes = Vec::new();
        for prefix in r.prefixes() {
            codes.extend(r.names(prefix).into_iter().map(|n| format!("{prefix}:{n}")));
        }
        let step = (codes.len() / 300).max(1);
        let picked: Vec<&String> = codes.iter().step_by(step).take(300).collect();
        for code in &picked {
            let res = r.resolve(code).unwrap();
            rasterize(res.pick(false), 80, 80, TINT, PLATE).unwrap();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "cold first draw of {} icons at 80 px: {ms:.1} ms",
            picked.len()
        );
        if !cfg!(debug_assertions) {
            assert!(ms <= 150.0, "{ms:.1} ms > 150 ms");
        }
    }

    #[test]
    fn rejects_bad_sizes() {
        let res = registry().resolve("shape:rect").unwrap();
        assert!(rasterize(res.pick(false), 0, 10, TINT, PLATE).is_err());
        assert!(rasterize(res.pick(false), MAX_PX + 1, 10, TINT, PLATE).is_err());
    }
}

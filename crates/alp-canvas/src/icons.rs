//! Drawing [`Prim::Icon`] (spec `docs/ENTERPRISE_HLD_SPEC.md` §7, ADR-0014).
//!
//! Icons are rasterised by `alp-icons` (resvg) and uploaded as egui textures. Textures are kept
//! in an LRU keyed by code, pixel size, artwork and colours, with a byte budget; sizes are rounded
//! up to a few buckets so zooming does not rasterise every frame. An unknown code draws a neutral
//! placeholder: a dashed square with `?` and the code.
//!
//! PNG export cannot sample egui textures (its software rasteriser reads only the font atlas), so
//! [`composite_icons`] draws icons straight into the export buffer, on top of the other shapes.

use crate::camera::Camera;
use alp_render::{Color, Prim, Scene};
use egui::{Align2, Pos2, Shape};
use kurbo::Rect;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Texture budget (RGBA bytes held on the GPU) before least-recently-used icons are dropped.
const BUDGET_BYTES: usize = 64 * 1024 * 1024;
/// Raster sizes (longest side, physical pixels).
const BUCKETS: [u32; 11] = [16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512];
/// Icons smaller than this on screen (points) are skipped.
const MIN_PX: f32 = 2.0;

fn rgb(c: Color) -> [u8; 3] {
    [c.0, c.1, c.2]
}

fn rgba(c: Color) -> [u8; 4] {
    [c.0, c.1, c.2, c.3]
}

fn color32(c: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3)
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    code: String,
    w: u32,
    h: u32,
    dark_art: bool,
    plate: bool,
    tint: [u8; 3],
    plate_color: [u8; 4],
}

struct Entry {
    /// `None` when rasterising failed (remembered so it is not retried every frame).
    tex: Option<egui::TextureHandle>,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
struct Cache {
    map: HashMap<Key, Entry>,
    bytes: usize,
    tick: u64,
}

impl Cache {
    fn evict(&mut self) {
        while self.bytes > BUDGET_BYTES {
            let Some(oldest) = self
                .map
                .iter()
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(e) = self.map.remove(&oldest) {
                self.bytes -= e.bytes;
            }
        }
    }
}

/// The per-context texture cache, kept in egui's temporary data.
#[derive(Clone, Default)]
struct Textures(Arc<Mutex<Cache>>);

fn textures(ctx: &egui::Context) -> Textures {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Textures>(egui::Id::unique("alp-icon-textures"))
            .clone()
    })
}

/// Raster size for an on-screen size in physical pixels: the longest side rounded up to a bucket,
/// the other side in proportion.
fn raster_size(w: f32, h: f32) -> (u32, u32) {
    let long = w.max(h).max(1.0);
    let bucket = BUCKETS
        .iter()
        .copied()
        .find(|b| *b as f32 >= long)
        .unwrap_or(BUCKETS[BUCKETS.len() - 1]);
    let s = bucket as f32 / long;
    (
        ((w * s).round() as u32).clamp(1, bucket),
        ((h * s).round() as u32).clamp(1, bucket),
    )
}

fn texture(
    ctx: &egui::Context,
    res: &alp_icons::Resolved,
    pick: alp_icons::Pick<'_>,
    size: (u32, u32),
    tint: Color,
    plate: Color,
) -> Option<egui::TextureHandle> {
    let key = Key {
        code: res.code.clone(),
        w: size.0,
        h: size.1,
        dark_art: pick.dark_art,
        plate: pick.plate,
        tint: rgb(tint),
        plate_color: rgba(plate),
    };
    let cache = textures(ctx);
    let mut c = cache.0.lock().ok()?;
    c.tick += 1;
    let tick = c.tick;
    if let Some(e) = c.map.get_mut(&key) {
        e.used = tick;
        return e.tex.clone();
    }
    let tex = alp_icons::rasterize(pick, size.0, size.1, rgb(tint), rgba(plate))
        .ok()
        .map(|img| {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [img.width as usize, img.height as usize],
                &img.pixels,
            );
            ctx.load_texture(
                format!("icon:{}:{}x{}", res.code, size.0, size.1),
                image,
                egui::TextureOptions::LINEAR,
            )
        });
    let bytes = (size.0 * size.1 * 4) as usize;
    c.bytes += bytes;
    c.map.insert(
        key,
        Entry {
            tex: tex.clone(),
            bytes,
            used: tick,
        },
    );
    c.evict();
    tex
}

/// Paint one icon (or its placeholder) in screen space.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_icon(
    ctx: &egui::Context,
    cam: &Camera,
    origin: Pos2,
    code: &str,
    rect: Rect,
    dark: bool,
    tint: Color,
    plate: Color,
    out: &mut Vec<Shape>,
) {
    let (x0, y0) = cam.world_to_screen(rect.origin());
    let (x1, y1) = cam.world_to_screen(kurbo::Point::new(rect.x1, rect.y1));
    let screen = egui::Rect::from_min_max(
        Pos2::new(origin.x + x0, origin.y + y0),
        Pos2::new(origin.x + x1, origin.y + y1),
    );
    paint_icon_rect(ctx, screen, code, dark, tint, plate, out);
}

/// Paint one icon (or its placeholder) into a screen rectangle, for UI that has no camera (the
/// palette tiles).
pub fn paint_icon_rect(
    ctx: &egui::Context,
    screen: egui::Rect,
    code: &str,
    dark: bool,
    tint: Color,
    plate: Color,
    out: &mut Vec<Shape>,
) {
    if screen.width() < MIN_PX || screen.height() < MIN_PX {
        return;
    }
    let Some(res) = alp_icons::registry().resolve(code) else {
        placeholder(ctx, screen, code, tint, out);
        return;
    };
    let pick = res.pick(dark);
    let ppp = ctx.pixels_per_point();
    let size = raster_size(screen.width() * ppp, screen.height() * ppp);
    match texture(ctx, &res, pick, size, tint, plate) {
        Some(tex) => out.push(Shape::image(
            tex.id(),
            screen,
            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        )),
        None => placeholder(ctx, screen, code, tint, out),
    }
}

/// Dashed square, `?` and (when it fits) the code.
fn placeholder(ctx: &egui::Context, r: egui::Rect, code: &str, tint: Color, out: &mut Vec<Shape>) {
    let stroke = egui::Stroke::new(1.0, color32(tint));
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    out.extend(Shape::dashed_line(&pts, stroke, 4.0, 3.0));
    let q_px = (r.height() * 0.4).min(400.0);
    if q_px >= 4.0 {
        let font = crate::diagram_font(ctx, q_px);
        let g = ctx.fonts_mut(|f| f.layout_no_wrap("?".into(), font, color32(tint)));
        let at = Align2::CENTER_CENTER.anchor_size(r.center(), g.size());
        out.push(Shape::galley(at.min, g, color32(tint)));
    }
    let code_px = (r.height() * 0.12).min(14.0);
    if code_px >= 6.0 {
        let font = crate::diagram_font(ctx, code_px);
        let g = ctx.fonts_mut(|f| f.layout_no_wrap(code.to_string(), font, color32(tint)));
        if g.size().x <= r.width() - 4.0 {
            let at = Align2::CENTER_BOTTOM
                .anchor_size(r.center_bottom() - egui::vec2(0.0, 2.0), g.size());
            out.push(Shape::galley(at.min, g, color32(tint)));
        }
    }
}

/// Draw every resolvable icon of `scene` into a straight-alpha RGBA `buf` (`px_w` × `px_h`) that
/// shows `bounds` at `scale` pixels per point. Unknown codes are skipped: their placeholder is made
/// of ordinary shapes and is already in the buffer.
pub(crate) fn composite_icons(
    scene: &Scene,
    bounds: Rect,
    scale: f32,
    buf: &mut [u8],
    px_w: u32,
    px_h: u32,
) {
    fn walk(prims: &[Prim], f: &mut dyn FnMut(&str, Rect, bool, Color, Color), depth: usize) {
        if depth > 64 {
            return;
        }
        for p in prims {
            match p {
                Prim::Icon {
                    code,
                    rect,
                    dark,
                    tint,
                    plate,
                } => f(code, *rect, *dark, *tint, *plate),
                Prim::Group { children, .. } => walk(children, f, depth + 1),
                _ => {}
            }
        }
    }
    let s = f64::from(scale);
    walk(
        &scene.prims,
        &mut |code, rect, dark, tint, plate| {
            let Some(res) = alp_icons::registry().resolve(code) else {
                return;
            };
            let x0 = ((rect.x0 - bounds.x0) * s).round() as i64;
            let y0 = ((rect.y0 - bounds.y0) * s).round() as i64;
            let w = (rect.width() * s).round() as i64;
            let h = (rect.height() * s).round() as i64;
            if w < 1
                || h < 1
                || w > i64::from(alp_icons::MAX_PX)
                || h > i64::from(alp_icons::MAX_PX)
            {
                return;
            }
            let Ok(img) =
                alp_icons::rasterize(res.pick(dark), w as u32, h as u32, rgb(tint), rgba(plate))
            else {
                return;
            };
            for iy in 0..h {
                let by = y0 + iy;
                if by < 0 || by >= i64::from(px_h) {
                    continue;
                }
                for ix in 0..w {
                    let bx = x0 + ix;
                    if bx < 0 || bx >= i64::from(px_w) {
                        continue;
                    }
                    let si = ((iy * w + ix) * 4) as usize;
                    let a = f32::from(img.pixels[si + 3]) / 255.0;
                    if a <= 0.0 {
                        continue;
                    }
                    let di = ((by * i64::from(px_w) + bx) * 4) as usize;
                    for k in 0..3 {
                        let v =
                            f32::from(img.pixels[si + k]) * a + f32::from(buf[di + k]) * (1.0 - a);
                        buf[di + k] = v.round().clamp(0.0, 255.0) as u8;
                    }
                    buf[di + 3] = 255;
                }
            }
        },
        0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINT: Color = Color(0x33, 0x33, 0x33, 0xff);
    const PLATE: Color = Color(0xf2, 0xf2, 0xf2, 0xff);

    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        // Fonts are available after the first pass.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        ctx
    }

    fn icon(code: &str, rect: Rect) -> Prim {
        Prim::Icon {
            code: code.into(),
            rect,
            dark: false,
            tint: TINT,
            plate: PLATE,
        }
    }

    fn cam() -> Camera {
        Camera {
            origin: kurbo::Point::ZERO,
            zoom: 1.0,
        }
    }

    #[test]
    fn known_icon_paints_a_cached_texture() {
        let ctx = ctx();
        let mut scene = Scene::new();
        scene.push(icon(
            "aws:arch-amazon-ec2",
            Rect::new(10.0, 10.0, 90.0, 90.0),
        ));
        let mut a = Vec::new();
        crate::paint_scene(&scene, &cam(), Pos2::ZERO, &ctx, &mut a);
        let id = |shapes: &[Shape]| match shapes {
            [Shape::Rect(r)] => match &r.brush {
                Some(b) => b.fill_texture_id,
                None => panic!("rect without texture"),
            },
            [Shape::Mesh(m)] => m.texture_id,
            other => panic!("expected one textured shape, got {other:?}"),
        };
        let first = id(&a);
        assert_ne!(first, egui::TextureId::Managed(0));
        let mut b = Vec::new();
        crate::paint_scene(&scene, &cam(), Pos2::ZERO, &ctx, &mut b);
        assert_eq!(id(&b), first, "second frame reuses the cached texture");
    }

    #[test]
    fn unknown_icon_paints_a_placeholder() {
        let ctx = ctx();
        let mut scene = Scene::new();
        scene.push(icon("aws:arch-amazon-ec3", Rect::new(0.0, 0.0, 80.0, 80.0)));
        let mut out = Vec::new();
        crate::paint_scene(&scene, &cam(), Pos2::ZERO, &ctx, &mut out);
        assert!(out.len() > 2, "dashed outline plus text: {}", out.len());
        assert!(out.iter().any(|s| matches!(s, Shape::Text(_))));
    }

    #[test]
    fn png_export_draws_icons() {
        let ctx = ctx();
        let mut scene = Scene::new();
        let rect = Rect::new(0.0, 0.0, 40.0, 40.0);
        scene.push(icon("aws:arch-amazon-ec2", rect));
        let (w, h, buf) = crate::render_scene_rgba(&ctx, &scene, rect, 1.0).unwrap();
        assert_eq!((w, h), (40, 40));
        // EC2 is an orange tile: the centre is no longer the white background.
        let c = ((20 * 40 + 20) * 4) as usize;
        assert_ne!(
            &buf[c..c + 3],
            &[255, 255, 255],
            "icon pixels reached the export buffer"
        );
    }

    #[test]
    fn scene_extent_includes_icons() {
        let mut scene = Scene::new();
        let rect = Rect::new(-5.0, 3.0, 75.0, 83.0);
        scene.push(icon("shape:rect", rect));
        assert_eq!(crate::scene_extent(&scene), Some(rect));
    }

    #[test]
    fn raster_sizes_round_up_to_buckets() {
        assert_eq!(raster_size(40.0, 40.0), (48, 48));
        assert_eq!(raster_size(80.0, 40.0), (96, 48));
        assert_eq!(raster_size(1.0, 1.0), (16, 16));
        assert_eq!(raster_size(5000.0, 2500.0), (512, 256));
    }
}

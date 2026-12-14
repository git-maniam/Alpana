//! Dev-only screenshots: `ALPANA_SCREENSHOT=<file.png>` renders a few frames in a window placed
//! far off-screen and unfocused, saves the frame and quits. Nothing appears on the display.
//!
//! Companions: `ALPANA_TAB=code`, `ALPANA_APPEARANCE=light|dark` and a file path argument.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Frames to render before the capture, so fonts, layout and fit-to-view have settled.
const SETTLE_FRAMES: u32 = 14;
/// Give up and quit after this many frames if no screenshot arrives.
const MAX_FRAMES: u32 = 240;

pub struct Shot {
    path: PathBuf,
    frame: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

impl Shot {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var_os("ALPANA_SCREENSHOT")?;
        Some(Self {
            path: PathBuf::from(path),
            frame: 0,
            requested: false,
            done: Arc::new(AtomicBool::new(false)),
        })
    }

    /// The window goes far off-screen and does not take focus.
    pub fn viewport(builder: egui::ViewportBuilder) -> egui::ViewportBuilder {
        builder
            .with_position([-20000.0, -20000.0])
            .with_active(false)
    }

    /// One frame. With `hold` (the gallery is still building its previews) the capture waits.
    pub fn tick(&mut self, ctx: &egui::Context, hold: bool) {
        ctx.request_repaint();
        if hold && self.frame < MAX_FRAMES {
            return;
        }
        self.frame += 1;
        if self.done.load(Ordering::SeqCst) || self.frame >= MAX_FRAMES {
            if !self.done.load(Ordering::SeqCst) {
                eprintln!("alpana: no screenshot received");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.frame >= SETTLE_FRAMES && !self.requested {
            self.requested = true;
            let path = self.path.clone();
            let done = self.done.clone();
            ctx.request_screenshot(move |image| {
                Self::save(&path, &image);
                done.store(true, Ordering::SeqCst);
            });
        }
    }

    /// Encodes the frame as an RGB PNG with the `png` crate (no external tool, same on every OS).
    fn save(path: &std::path::Path, image: &egui::ColorImage) {
        let [w, h] = image.resolution();
        let mut data = Vec::with_capacity(w * h * 3);
        for p in image.pixels() {
            data.extend_from_slice(&[p.r(), p.g(), p.b()]);
        }
        let written = std::fs::File::create(path)
            .map_err(|e| e.to_string())
            .and_then(|file| {
                let mut encoder =
                    png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
                writer.write_image_data(&data).map_err(|e| e.to_string())
            });
        match written {
            Ok(()) => eprintln!("alpana: screenshot saved to {}", path.display()),
            Err(e) => eprintln!("alpana: cannot write {}: {e}", path.display()),
        }
    }
}

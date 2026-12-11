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

    /// Writes a binary PPM, then converts it with the system `sips`, so no image crate is needed.
    fn save(path: &std::path::Path, image: &egui::ColorImage) {
        let [w, h] = image.resolution();
        let mut data = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in image.pixels() {
            data.extend_from_slice(&[p.r(), p.g(), p.b()]);
        }
        let ppm = path.with_extension("ppm");
        if std::fs::write(&ppm, data).is_err() {
            eprintln!("alpana: cannot write {}", ppm.display());
            return;
        }
        let ok = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(&ppm)
            .arg("--out")
            .arg(path)
            .output()
            .is_ok_and(|o| o.status.success());
        let _ = std::fs::remove_file(&ppm);
        if ok {
            eprintln!("alpana: screenshot saved to {}", path.display());
        } else {
            eprintln!("alpana: sips failed for {}", path.display());
        }
    }
}

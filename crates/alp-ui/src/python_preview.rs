//! The Render preview of generated Python (spec §9.8, ADR-0027), shared by the Free Hand canvas
//! and the Code tab of Mermaid documents.
//!
//! One render runs at a time, off the UI thread. Each job carries a generation number; a result
//! whose number is not the latest is dropped, so a stale image never replaces a newer one.

use alp_dac::render::RenderError;
use alp_i18n::{tr, tr_args};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

type Outcome = (u64, Result<Vec<u8>, RenderError>);

/// State of the preview of one document.
#[derive(Default)]
pub struct PythonPreview {
    generation: u64,
    pending: Option<Receiver<Outcome>>,
    texture: Option<egui::TextureHandle>,
    message: Option<String>,
    /// The document revision the shown image was made from.
    revision: Option<u64>,
    started_revision: u64,
    auto_pressed: bool,
}

/// A PNG as an egui image, or `None` if it is not one we can read.
pub fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let data = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == w * h * 4).then(|| egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// The message for a failed render, in the user's language.
fn describe(e: &RenderError) -> String {
    match e {
        RenderError::NoPython(venv) => tr_args("preview-no-python", &[("venv", venv.as_str())]),
        RenderError::NoGraphviz => tr("preview-no-graphviz"),
        RenderError::Timeout => tr_args(
            "preview-timeout",
            &[(
                "seconds",
                alp_dac::render::TIMEOUT.as_secs().to_string().as_str(),
            )],
        ),
        RenderError::BadImage => tr("preview-unreadable"),
        RenderError::Failed(m) => tr_args("preview-failed", &[("message", m.as_str())]),
        other => tr_args("preview-failed", &[("message", other.to_string().as_str())]),
    }
}

impl PythonPreview {
    /// Whether a render is still running (screenshots wait for it).
    #[must_use]
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether an image is shown.
    #[must_use]
    pub fn has_image(&self) -> bool {
        self.texture.is_some()
    }

    /// The last failure message, if the latest render failed.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Forget a running render: its result will be dropped.
    pub fn cancel(&mut self) {
        self.generation += 1;
        self.pending = None;
    }

    /// Run `job` on a worker thread for the document at `revision`. A render already running is
    /// superseded: its result is dropped.
    pub fn start<F>(&mut self, revision: u64, job: F)
    where
        F: FnOnce() -> Result<Vec<u8>, RenderError> + Send + 'static,
    {
        self.generation += 1;
        let generation = self.generation;
        let (tx, rx) = channel();
        self.pending = Some(rx);
        self.started_revision = revision;
        std::thread::spawn(move || {
            let _ = tx.send((generation, job()));
        });
    }

    /// Take a finished result, if any.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending else { return };
        loop {
            match rx.try_recv() {
                Ok((generation, _)) if generation != self.generation => {}
                Ok((_, Ok(png))) => {
                    match decode_png(&png) {
                        Some(image) => {
                            self.texture = Some(ctx.load_texture(
                                "alp_python_preview",
                                image,
                                egui::TextureOptions::LINEAR,
                            ));
                            self.revision = Some(self.started_revision);
                            self.message = None;
                        }
                        None => self.message = Some(tr("preview-unreadable")),
                    }
                    self.pending = None;
                    return;
                }
                Ok((_, Err(e))) => {
                    self.message = Some(describe(&e));
                    self.pending = None;
                    return;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.message = Some(tr("preview-stopped"));
                    self.pending = None;
                    return;
                }
            }
        }
    }

    /// The button, the spinner, the stale note and any failure message. Returns `true` when a
    /// render should start (button pressed, or the `ALPANA_PREVIEW` dev switch once).
    pub fn controls(&mut self, ui: &mut egui::Ui, revision: u64) -> bool {
        self.poll(&ui.ctx().clone());
        let running = self.pending.is_some();
        // Dev switch for screenshots: press the button once, like `ALPANA_TAB`.
        let auto = !running && !self.auto_pressed && std::env::var_os("ALPANA_PREVIEW").is_some();
        if auto {
            self.auto_pressed = true;
        }
        let mut start = auto;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!running, egui::Button::new(tr("preview-render")))
                .clicked()
            {
                start = true;
            }
            if running {
                ui.spinner();
                ui.label(tr("preview-rendering"));
            } else if self.texture.is_some() && self.revision != Some(revision) {
                ui.label(tr("preview-stale"));
            }
        });
        if let Some(message) = &self.message {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
        start
    }

    /// The image in a scroll area of the caller's `ui`, scaled down to the width. Draws nothing
    /// before the first render.
    pub fn image(&self, ui: &mut egui::Ui) {
        let Some(texture) = &self.texture else { return };
        egui::ScrollArea::both().show(ui, |ui| {
            let width = ui.available_width().max(100.0);
            let size = texture.resolution_vec2();
            let scale = (width / size.x).min(1.0);
            ui.image(egui::load::SizedTexture::new(texture.id(), size * scale));
        });
    }

    /// The image, in a resizable panel on the right. Call before the central content.
    pub fn image_panel(&self, ui: &mut egui::Ui) {
        if self.texture.is_none() {
            return;
        }
        egui::Panel::right("alp_preview_image")
            .resizable(true)
            .default_size(360.0)
            .show(ui, |ui| self.image(ui));
    }

    /// The pixel size of the shown image, for tests.
    #[must_use]
    pub fn image_size(&self) -> Option<[usize; 2]> {
        self.texture.as_ref().map(egui::TextureHandle::resolution)
    }

    /// The revision the shown image was made from, for tests.
    #[must_use]
    pub fn shown_revision(&self) -> Option<u64> {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&vec![255; (w * h * 4) as usize])
                .unwrap();
        }
        out
    }

    fn wait(p: &mut PythonPreview, ctx: &egui::Context) {
        let started = std::time::Instant::now();
        while p.pending() {
            p.poll(ctx);
            assert!(started.elapsed() < std::time::Duration::from_secs(10));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn an_older_render_that_finishes_last_is_dropped() {
        let ctx = egui::Context::default();
        let mut p = PythonPreview::default();
        p.start(1, || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            Ok(png_of(10, 10))
        });
        p.start(2, || Ok(png_of(20, 20)));
        wait(&mut p, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert_eq!(p.image_size(), Some([20, 20]));
        assert_eq!(p.shown_revision(), Some(2));
    }

    #[test]
    fn a_failure_is_a_message_and_keeps_the_last_image() {
        let ctx = egui::Context::default();
        let mut p = PythonPreview::default();
        p.start(1, || Ok(png_of(8, 8)));
        wait(&mut p, &ctx);
        p.start(2, || Err(RenderError::NoGraphviz));
        wait(&mut p, &ctx);
        assert!(
            p.message().is_some_and(|m| m.contains("graphviz")),
            "{:?}",
            p.message()
        );
        assert_eq!(p.image_size(), Some([8, 8]));
        assert_eq!(p.shown_revision(), Some(1));
    }

    #[test]
    fn a_cancelled_render_is_dropped() {
        let ctx = egui::Context::default();
        let mut p = PythonPreview::default();
        p.start(1, || Ok(png_of(8, 8)));
        p.cancel();
        std::thread::sleep(std::time::Duration::from_millis(100));
        p.poll(&ctx);
        assert!(!p.pending() && !p.has_image());
    }

    #[test]
    fn image_with_no_texture_draws_nothing() {
        let p = PythonPreview::default();
        let mut harness = egui_kittest::Harness::new_ui(|ui| {
            p.image(ui);
            p.image_panel(ui);
        });
        harness.run();
        assert!(!p.has_image());
    }

    #[test]
    fn png_previews_decode_in_every_colour_type() {
        assert!(decode_png(b"not a png").is_none());
        assert!(decode_png(&png_of(3, 2)).is_some());
    }
}

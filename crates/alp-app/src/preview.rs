//! The Preview tab's state machine (ADR-0022): finds the Mermaid assets, debounces the text,
//! asks the off-screen web view for an SVG, drops stale answers, rasterises the SVG with resvg
//! into an egui texture and re-rasterises when the zoom changes.
//!
//! Everything here is safe code. The web view itself lives in `macos::webview`.

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use resvg::{tiny_skia, usvg};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Wait this long after the last change before rendering.
pub const DEBOUNCE: Duration = Duration::from_millis(300);
/// A render that takes longer is abandoned and the web view is recreated.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// Largest input sent to Mermaid (the parser limit, CLAUDE.md).
pub const MAX_INPUT: usize = 10 * 1024 * 1024;
/// Largest raster side in pixels, so a huge diagram at high zoom cannot exhaust memory.
const MAX_SIDE: f32 = 8192.0;

/// Where Mermaid's script files are, first match wins: `ALPANA_MERMAID_DIR`, the bundle's
/// `Contents/Resources/preview/`, then the oracle's `node_modules` in a source checkout.
/// Each candidate must hold `mermaid.min.js`.
pub fn find_assets(exe: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("ALPANA_MERMAID_DIR") {
        candidates.push(dir.into());
    }
    if let Some(res) = exe.and_then(|e| e.parent()?.parent().map(|c| c.join("Resources/preview"))) {
        candidates.push(res);
    }
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle/node_modules/mermaid/dist"),
    );
    candidates
        .into_iter()
        .find(|d| d.join("mermaid.min.js").is_file())
}

/// Mermaid first, then ZenUML when its file sits next to it or in the oracle's package.
pub fn read_scripts(dir: &Path) -> Result<Vec<String>, String> {
    let mermaid = std::fs::read_to_string(dir.join("mermaid.min.js")).map_err(|e| e.to_string())?;
    let mut out = vec![mermaid];
    let zen = [
        dir.join("mermaid-zenuml.min.js"),
        dir.join("../../@mermaid-js/mermaid-zenuml/dist/mermaid-zenuml.min.js"),
    ];
    if let Some(p) = zen.iter().find(|p| p.is_file()) {
        if let Ok(s) = std::fs::read_to_string(p) {
            out.push(s);
        }
    }
    Ok(out)
}

/// What the tab should say instead of (or beside) the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The Mermaid files were not found.
    MissingAssets,
    /// Mermaid rejected the text.
    Error(String),
    /// The render did not finish in time.
    TimedOut,
    /// The input is larger than [`MAX_INPUT`].
    TooLarge,
    /// The SVG still has `foreignObject` labels that the rasteriser cannot draw.
    HtmlLabels,
    /// The SVG could not be rasterised.
    Raster,
}

impl Notice {
    /// The Fluent key for this notice (arguments: `error` for [`Notice::Error`]).
    pub fn key(&self) -> &'static str {
        match self {
            Self::MissingAssets => "preview-tab-missing-assets",
            Self::Error(_) => "preview-tab-error",
            Self::TimedOut => "preview-tab-timeout",
            Self::TooLarge => "preview-tab-too-large",
            Self::HtmlLabels => "preview-tab-html-labels",
            Self::Raster => "preview-tab-raster-failed",
        }
    }
}

/// Debounce and generation bookkeeping, free of any clock or web view so it can be tested.
#[derive(Debug, Default)]
pub struct Scheduler {
    /// The newest text asked for, and when it last changed.
    wanted: Option<(String, Instant)>,
    /// The text last sent to the renderer.
    sent_text: Option<String>,
    /// Generation of the newest request; older answers are dropped.
    generation: u64,
    /// The request in flight: its generation and start.
    in_flight: Option<(u64, Instant)>,
}

/// What [`Scheduler::poll`] decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    /// Send this text as this generation.
    Send(u64, String),
    /// The in-flight render timed out; recreate the web view.
    Restart,
}

impl Scheduler {
    /// Record the current text. Identical text changes nothing.
    pub fn want(&mut self, text: &str, now: Instant) {
        match &self.wanted {
            Some((t, _)) if t == text => {}
            _ => self.wanted = Some((text.to_owned(), now)),
        }
    }

    /// Whether anything is queued or running (the screenshot waits on this).
    pub fn pending(&self) -> bool {
        self.in_flight.is_some()
            || self
                .wanted
                .as_ref()
                .is_some_and(|(t, _)| self.sent_text.as_deref() != Some(t))
    }

    /// The next step, given that the web view is (not) ready to take a request.
    pub fn poll(&mut self, now: Instant, ready: bool) -> Action {
        if let Some((_, started)) = self.in_flight {
            if now.duration_since(started) >= TIMEOUT {
                self.in_flight = None;
                // Forget what was sent so the same text is tried again on the new view.
                self.sent_text = None;
                return Action::Restart;
            }
            return Action::Idle;
        }
        let Some((text, changed)) = &self.wanted else {
            return Action::Idle;
        };
        if self.sent_text.as_deref() == Some(text) || !ready {
            return Action::Idle;
        }
        if now.duration_since(*changed) < DEBOUNCE {
            return Action::Idle;
        }
        self.generation += 1;
        self.in_flight = Some((self.generation, now));
        self.sent_text = Some(text.clone());
        Action::Send(self.generation, text.clone())
    }

    /// An answer arrived. True when it is the current one (and so should be shown).
    pub fn accept(&mut self, generation: u64) -> bool {
        if self.in_flight.is_some_and(|(g, _)| g == generation) {
            self.in_flight = None;
            true
        } else {
            false
        }
    }

    /// Time until the next `poll` could act, for `request_repaint_after`.
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        if let Some((_, started)) = self.in_flight {
            return Some((started + TIMEOUT).saturating_duration_since(now));
        }
        let (text, changed) = self.wanted.as_ref()?;
        (self.sent_text.as_deref() != Some(text))
            .then(|| (*changed + DEBOUNCE).saturating_duration_since(now))
    }
}

fn fonts() -> &'static usvg::FontdbResolver {
    static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(usvg::FontdbResolver::system)
}

/// A parsed SVG, ready to be drawn at any scale.
pub struct Drawing {
    tree: usvg::Tree,
}

impl Drawing {
    pub fn parse(svg: &str) -> Option<Self> {
        let resolvers = usvg::Resolvers {
            font: fonts(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers).ok()?;
        Some(Self { tree })
    }

    /// Size in SVG units.
    pub fn size(&self) -> [f32; 2] {
        let s = self.tree.size();
        [s.width(), s.height()]
    }

    /// Render at `scale` pixels per unit (clamped so no side passes [`MAX_SIDE`]).
    pub fn raster(&self, scale: f32) -> Option<ColorImage> {
        let [w, h] = self.size();
        let scale = scale.min(MAX_SIDE / w.max(h)).max(0.01);
        let (pw, ph) = (
            (w * scale).ceil().max(1.0) as u32,
            (h * scale).ceil().max(1.0) as u32,
        );
        let mut pixmap = tiny_skia::Pixmap::new(pw, ph)?;
        resvg::render(
            &self.tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
        for p in pixmap.pixels() {
            let c = p.demultiply();
            rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        Some(ColorImage::from_rgba_unmultiplied(
            [pw as usize, ph as usize],
            &rgba,
        ))
    }
}

/// The zoom at which a drawing of `size` (SVG units) fills `avail` (points) without scrolling,
/// kept within the zoom range the buttons allow.
pub fn fit_zoom(size: [f32; 2], avail: [f32; 2]) -> f32 {
    if size[0] <= 0.0 || size[1] <= 0.0 {
        return 1.0;
    }
    (avail[0] / size[0])
        .min(avail[1] / size[1])
        .clamp(MIN_ZOOM, MAX_ZOOM)
}

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 8.0;

/// The tab's whole state.
pub struct Preview {
    sched: Scheduler,
    dark: bool,
    scripts: Option<Result<Vec<String>, ()>>,
    #[cfg(target_os = "macos")]
    view: Option<crate::macos::webview::PreviewView>,
    #[cfg(target_os = "macos")]
    inbox: std::rc::Rc<std::cell::RefCell<Vec<(u64, crate::macos::webview::RenderResult)>>>,
    drawing: Option<Drawing>,
    texture: Option<(TextureHandle, f32)>,
    pub notice: Option<Notice>,
    /// Pixels per SVG unit as chosen by the user.
    pub zoom: f32,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            sched: Scheduler::default(),
            dark: false,
            scripts: None,
            #[cfg(target_os = "macos")]
            view: None,
            #[cfg(target_os = "macos")]
            inbox: Default::default(),
            drawing: None,
            texture: None,
            notice: None,
            zoom: 1.0,
        }
    }
}

impl Preview {
    /// True while a render is queued or running; the screenshot holds until this clears.
    pub fn pending(&self) -> bool {
        !matches!(self.scripts, Some(Err(()))) && self.sched.pending()
    }

    /// Tell the preview what the document says now. Call every frame the tab is open.
    pub fn set_source(&mut self, text: &str, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            // The same source needs a fresh render. Retain the generation counter so a
            // late answer from the previous appearance cannot replace the new drawing.
            self.sched.sent_text = None;
            self.drawing = None;
            self.texture = None;
        }
        if text.len() > MAX_INPUT {
            self.notice = Some(Notice::TooLarge);
            return;
        }
        self.sched.want(text, Instant::now());
    }

    /// Advance the state machine: send, receive, time out, rasterise. Call every frame the tab
    /// is open (the web view must be driven from the main thread).
    #[cfg(target_os = "macos")]
    pub fn tick(&mut self, ctx: &Context) {
        use crate::macos::webview::{PreviewView, RenderResult};
        let now = Instant::now();
        if self.scripts.is_none() {
            let exe = std::env::current_exe().ok();
            self.scripts = Some(
                find_assets(exe.as_deref())
                    .and_then(|d| read_scripts(&d).ok())
                    .ok_or(()),
            );
        }
        let Some(Ok(scripts)) = &self.scripts else {
            self.notice = Some(Notice::MissingAssets);
            return;
        };
        if self.view.is_none() {
            if let Some(mtm) = objc2::MainThreadMarker::new() {
                self.view = Some(PreviewView::new(mtm, scripts));
            }
        }
        let ready = self.view.as_ref().is_some_and(PreviewView::ready);
        match self.sched.poll(now, ready) {
            Action::Send(generation, text) => {
                if let Some(view) = &self.view {
                    let inbox = self.inbox.clone();
                    let ctx = ctx.clone();
                    let theme = if self.dark { "dark" } else { "default" };
                    view.render(generation, &text, theme, move |g, r| {
                        inbox.borrow_mut().push((g, r));
                        ctx.request_repaint();
                    });
                }
            }
            Action::Restart => {
                self.view = None;
                self.notice = Some(Notice::TimedOut);
            }
            Action::Idle => {}
        }
        let answers: Vec<_> = self.inbox.borrow_mut().drain(..).collect();
        for (generation, result) in answers {
            if !self.sched.accept(generation) || self.sched.sent_text.is_none() {
                continue;
            }
            match result {
                RenderResult::Svg(svg) => self.show_svg(&svg),
                RenderResult::Error(e) => self.notice = Some(Notice::Error(e)),
            }
        }
        if let Some(wake) = self.sched.next_wake(now) {
            ctx.request_repaint_after(wake.max(Duration::from_millis(16)));
        }
        // Waiting for the page to load or for the answer: poll again soon.
        if self.sched.pending() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn show_svg(&mut self, svg: &str) {
        self.texture = None;
        self.notice = if svg.contains("<foreignObject") {
            Some(Notice::HtmlLabels)
        } else {
            None
        };
        match Drawing::parse(svg) {
            Some(d) => self.drawing = Some(d),
            None => {
                self.drawing = None;
                self.notice = Some(Notice::Raster);
            }
        }
    }

    /// Size of the current drawing in SVG units, once there is one.
    pub fn drawing_size(&self) -> Option<[f32; 2]> {
        self.drawing.as_ref().map(Drawing::size)
    }

    /// The picture at the current zoom, re-rasterised when the zoom changed. Also returns its
    /// size in points (SVG units times zoom).
    pub fn texture(&mut self, ctx: &Context) -> Option<(&TextureHandle, egui::Vec2)> {
        let drawing = self.drawing.as_ref()?;
        let scale = (self.zoom * ctx.pixels_per_point()).max(0.05);
        let stale = self
            .texture
            .as_ref()
            .is_none_or(|(_, s)| (*s - scale).abs() > 1e-3);
        if stale {
            let image = drawing.raster(scale)?;
            self.texture = Some((
                ctx.load_texture("preview", image, TextureOptions::LINEAR),
                scale,
            ));
        }
        let [w, h] = drawing.size();
        self.texture
            .as_ref()
            .map(|(t, _)| (t, egui::vec2(w * self.zoom, h * self.zoom)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(ms: u64, base: Instant) -> Instant {
        base + Duration::from_millis(ms)
    }

    #[test]
    fn appearance_switch_requeues_the_same_source_and_missing_assets_stop_waiting() {
        let mut preview = Preview::default();
        preview.set_source("flowchart TD", false);
        let now = Instant::now() + DEBOUNCE;
        assert_eq!(
            preview.sched.poll(now, true),
            Action::Send(1, "flowchart TD".into())
        );
        preview.set_source("flowchart TD", true);
        assert!(preview.sched.accept(1));
        assert!(preview.pending());
        assert_eq!(
            preview.sched.poll(now, true),
            Action::Send(2, "flowchart TD".into())
        );
        assert!(preview.sched.accept(2));
        preview.set_source("flowchart TD", true);
        assert!(!preview.pending());
        preview.set_source("flowchart LR", true);
        preview.scripts = Some(Err(()));
        assert!(!preview.pending());
    }

    #[test]
    fn debounces_then_sends_once_per_text() {
        let b = Instant::now();
        let mut s = Scheduler::default();
        s.want("a", b);
        assert_eq!(s.poll(t(100, b), true), Action::Idle);
        assert!(s.pending());
        assert_eq!(s.poll(t(400, b), true), Action::Send(1, "a".into()));
        assert_eq!(s.poll(t(500, b), true), Action::Idle);
        assert!(s.accept(1));
        assert!(!s.pending());
        s.want("a", t(600, b));
        assert_eq!(s.poll(t(2000, b), true), Action::Idle);
    }

    #[test]
    fn waits_for_the_page_and_drops_stale_answers() {
        let b = Instant::now();
        let mut s = Scheduler::default();
        s.want("a", b);
        assert_eq!(s.poll(t(500, b), false), Action::Idle);
        assert_eq!(s.poll(t(600, b), true), Action::Send(1, "a".into()));
        s.want("b", t(700, b));
        assert!(!s.accept(7));
        assert!(s.accept(1));
        assert_eq!(s.poll(t(1100, b), true), Action::Send(2, "b".into()));
        assert!(!s.accept(1));
    }

    #[test]
    fn times_out_and_retries_the_same_text() {
        let b = Instant::now();
        let mut s = Scheduler::default();
        s.want("a", b);
        assert_eq!(s.poll(t(400, b), true), Action::Send(1, "a".into()));
        assert_eq!(s.poll(t(400 + 10_000, b), true), Action::Restart);
        assert!(!s.accept(1));
        assert_eq!(s.poll(t(11_000, b), true), Action::Send(2, "a".into()));
    }

    #[test]
    fn rasterises_text_and_clamps_huge_scales() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40"><rect width="100" height="40" fill="#fff"/><text x="4" y="24" font-family="sans-serif" font-size="16">Hi</text></svg>"##;
        let d = Drawing::parse(svg).expect("parses");
        assert_eq!(d.size(), [100.0, 40.0]);
        let img = d.raster(2.0).expect("renders");
        assert_eq!(img.resolution(), [200, 80]);
        assert!(
            img.pixels().iter().any(|p| p.r() < 128),
            "text ink is drawn"
        );
        assert!(d.raster(1.0e6).unwrap().resolution()[0] <= MAX_SIDE as usize);
    }

    #[test]
    fn fit_zoom_fills_the_tighter_side_within_limits() {
        assert_eq!(fit_zoom([200.0, 100.0], [100.0, 100.0]), 0.5);
        assert_eq!(fit_zoom([100.0, 400.0], [800.0, 200.0]), 0.5);
        assert_eq!(fit_zoom([10.0, 10.0], [1000.0, 1000.0]), MAX_ZOOM);
        assert_eq!(fit_zoom([10000.0, 10.0], [100.0, 100.0]), MIN_ZOOM);
        assert_eq!(fit_zoom([0.0, 0.0], [100.0, 100.0]), 1.0);
    }

    #[test]
    fn notices_have_fluent_keys() {
        for n in [
            Notice::MissingAssets,
            Notice::Error("x".into()),
            Notice::TimedOut,
            Notice::TooLarge,
            Notice::HtmlLabels,
            Notice::Raster,
        ] {
            assert!(n.key().starts_with("preview-tab-"));
        }
    }
}

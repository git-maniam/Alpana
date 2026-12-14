//! The welcome screen (spec §7.10, Appendix F.1 and F.8): the Hrudaya Kamalam kolam draws itself
//! in 900 ms (pulli dots, then the outer and inner petals, then the centre ring and bindu), then
//! the Latin wordmark, the origin line and a Start button fade in. Any key or click finishes the
//! drawing at once; with Reduce Motion on, everything is drawn immediately.

use crate::brand_art::Wordmark;
use alp_i18n::tr;
use alp_ui::theme::chrome::primary_button;
use alp_ui::theme::{font, Role, Theme, S5, S6, S7};
use egui::{pos2, vec2, Painter, Pos2, Sense, Shape, Stroke, Ui, Vec2};

/// Length of the kolam drawing, in seconds (spec F.8).
pub const DRAW_SECS: f64 = 0.9;
/// How long the wordmark, text and button take to fade in after the drawing.
const FADE_SECS: f64 = 0.3;
/// Width of the kolam, in points.
const KOLAM_SIZE: f32 = 220.0;
/// Width of the wordmark, in points.
const WORDMARK_W: f32 = 250.0;
/// Hue indices (the canvas palette's order): vermilion, turmeric, lotus, marigold.
const HUE_VERMILION: usize = 0;
const HUE_TURMERIC: usize = 1;
const HUE_LOTUS: usize = 4;
const HUE_MARIGOLD: usize = 6;

/// Where the animation is at time `t` seconds after the screen opened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// Seconds into the kolam drawing, `0..=DRAW_SECS`.
    pub draw: f64,
    /// Opacity of the wordmark, text and button, `0..=1`.
    pub fade: f32,
}

impl Progress {
    /// The state at `t` seconds; `instant` is the finished state (Reduce Motion, a keypress).
    pub fn at(t: f64, instant: bool) -> Self {
        if instant {
            return Self {
                draw: DRAW_SECS,
                fade: 1.0,
            };
        }
        Self {
            draw: t.clamp(0.0, DRAW_SECS),
            fade: (((t - DRAW_SECS) / FADE_SECS).clamp(0.0, 1.0)) as f32,
        }
    }

    pub fn finished(&self) -> bool {
        self.fade >= 1.0
    }
}

/// Smoothly eased fraction of the stage `from..to` reached at `t`.
fn stage(t: f64, from: f64, to: f64) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

/// Outline of a pointed petal (two circular arcs), base at the origin, tip `len` above it.
fn petal(len: f32, half_width: f32) -> Vec<Vec2> {
    let rho = (len * len / 4.0 + half_width * half_width) / (2.0 * half_width);
    let theta0 = (len / (2.0 * rho)).asin();
    let steps = 20;
    let mut pts = Vec::with_capacity(steps * 2 + 2);
    for side in [-1.0f32, 1.0] {
        let cx = -side * (rho - half_width);
        for i in 0..=steps {
            let f = i as f32 / steps as f32;
            let t = if side < 0.0 {
                -theta0 + 2.0 * theta0 * f
            } else {
                theta0 - 2.0 * theta0 * f
            };
            pts.push(vec2(cx + side * rho * t.cos(), -len / 2.0 + rho * t.sin()));
        }
    }
    pts
}

/// The first fraction `p` of the closed outline `pts` as a line (all of it, closed, at 1).
fn outline(painter: &Painter, pts: Vec<Pos2>, p: f32, stroke: Stroke) {
    if p >= 1.0 {
        painter.add(Shape::closed_line(pts, stroke));
    } else if p > 0.0 && pts.len() >= 2 {
        let at = p * pts.len() as f32;
        let whole = at.floor() as usize;
        let n = pts.len();
        let mut out: Vec<Pos2> = (0..=whole).map(|i| pts[i % n]).collect();
        let (a, b) = (pts[whole % n], pts[(whole + 1) % n]);
        out.push(a + (b - a) * at.fract());
        painter.add(Shape::line(out, stroke));
    }
}

/// Paint the kolam centred at `c`, `size` points wide, `t` seconds into its drawing.
pub fn paint_kolam(painter: &Painter, theme: &Theme, c: Pos2, size: f32, t: f64) {
    let outer = size / 2.0;
    let pigment = |i: usize, a: f32| theme.hue(i).gamma_multiply(a);
    let width = (size / 90.0).max(1.4);
    // Pulli dots on a ring between the outer petal tips, fading in one after another.
    let ring = outer * 0.86;
    for k in 0..8 {
        let ang = (k as f32 + 0.5) * std::f32::consts::TAU / 8.0;
        let from = 0.150 * k as f64 / 8.0 * 0.5;
        let alpha = stage(t, from, from + 0.075);
        if alpha > 0.0 {
            let p = c + vec2(ang.sin(), -ang.cos()) * ring;
            painter.circle_filled(p, width * 1.2, pigment(k, 0.9 * alpha));
        }
    }
    // Outer petals 150-600 ms, inner petals 600-800 ms, each starting a little after the last.
    for (len, half, phase, from, to, stroke) in [
        (
            outer,
            outer * 0.30,
            0.0f32,
            0.150,
            0.600,
            Stroke::new(width, pigment(HUE_LOTUS, 0.85)),
        ),
        (
            outer * 0.55,
            outer * 0.17,
            0.5,
            0.600,
            0.800,
            Stroke::new(width, pigment(HUE_MARIGOLD, 0.85)),
        ),
    ] {
        let base = petal(len, half);
        let each = (to - from) * 0.5;
        for k in 0..8 {
            let start = from + (to - from - each) * k as f64 / 7.0;
            let p = stage(t, start, start + each);
            let (sin, cos) = ((k as f32 + phase) * std::f32::consts::TAU / 8.0).sin_cos();
            let pts: Vec<Pos2> = base
                .iter()
                .map(|v| c + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos))
                .collect();
            outline(painter, pts, p, stroke);
        }
    }
    // Centre ring 800-900 ms, then the bindu.
    let ring_p = stage(t, 0.800, 0.900);
    let circle: Vec<Pos2> = (0..32)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 32.0;
            c + vec2(a.sin(), -a.cos()) * (outer * 0.12)
        })
        .collect();
    outline(
        painter,
        circle,
        ring_p,
        Stroke::new(width, pigment(HUE_TURMERIC, 0.9)),
    );
    if ring_p > 0.0 {
        painter.circle_filled(c, width * 1.8, pigment(HUE_VERMILION, ring_p));
    }
}

/// The origin line (F.1). Without a Bengali font the native-script name would panic the text
/// layout (egui has no glyph for it), so the line then names it in Latin letters only.
pub fn origin_line(ctx: &egui::Context) -> String {
    let full = tr("welcome-origin");
    let font = font(ctx, Role::Body);
    if ctx.fonts_mut(|f| f.has_glyphs(&font, &full)) {
        full
    } else {
        tr("welcome-origin-plain")
    }
}

/// What the screen asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeEvent {
    Start,
}

/// State of the welcome screen.
#[derive(Default)]
pub struct Welcome {
    open: bool,
    /// `ctx` time when the screen first drew, once it has.
    started: Option<f64>,
    /// A key or click finished the drawing early, or motion is reduced.
    instant: bool,
    wordmark: Wordmark,
}

/// Whether motion is switched off: macOS Reduce Motion, or the debug-only `ALPANA_NO_TRACE`.
fn motion_off() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("ALPANA_NO_TRACE").is_some() {
        return true;
    }
    alp_canvas::reduce_motion()
}

impl Welcome {
    /// Show the screen from its start.
    pub fn open(&mut self) {
        self.open = true;
        self.started = None;
        self.instant = motion_off();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Draw the screen over the window's central area. `Some(Start)` when the user is done.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme) -> Option<WelcomeEvent> {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let t = now - *self.started.get_or_insert(now);
        // Any key or click finishes the drawing; once it is finished, Return, Space and Escape
        // start.
        let pressed = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        });
        let enter = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
        });
        let was_done = Progress::at(t, self.instant).finished();
        if pressed && !was_done {
            self.instant = true;
        }
        let progress = Progress::at(t, self.instant);
        if !progress.finished() {
            ctx.request_repaint();
        }
        let mut event = (enter && was_done).then_some(WelcomeEvent::Start);

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.panel_bg()))
            .show(ui, |ui| {
                let col_w = 480.0_f32.min(ui.available_width() - 2.0 * S7);
                let kolam_h = KOLAM_SIZE + S6;
                let word_h = Wordmark::height_for(WORDMARK_W);
                let total = kolam_h + word_h + 150.0;
                ui.add_space(((ui.available_height() - total) / 2.0).max(S7));
                ui.vertical_centered(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(KOLAM_SIZE, kolam_h), Sense::hover());
                    let centre = pos2(rect.center().x, rect.top() + KOLAM_SIZE / 2.0);
                    paint_kolam(ui.painter(), theme, centre, KOLAM_SIZE, progress.draw);

                    ui.set_opacity(progress.fade);
                    let dark = theme.appearance.is_dark();
                    if let Some(tex) = self.wordmark.texture(ui.ctx(), dark) {
                        ui.image((tex.id(), vec2(WORDMARK_W, word_h)));
                    }
                    ui.add_space(S5);
                    ui.allocate_ui(vec2(col_w, 0.0), |ui| {
                        ui.set_width(col_w);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(origin_line(ui.ctx()))
                                    .font(font(ui.ctx(), Role::Body))
                                    .color(theme.text_secondary()),
                            );
                        });
                    });
                    ui.add_space(S7);
                    if primary_button(ui, theme, &tr("welcome-start")).clicked() {
                        event = Some(WelcomeEvent::Start);
                    }
                });
            });
        if event.is_some() {
            self.open = false;
        }
        event
    }
}

impl crate::App {
    /// First run (or `ALPANA_WELCOME=1`): open the welcome screen. Not with files to open, in a
    /// screenshot run or with the `ALPANA_TAB` dev switch, so those keep showing what they ask for.
    pub fn start_welcome(&mut self, has_files: bool) {
        if std::env::var_os("ALPANA_WELCOME").is_some() {
            self.welcome.open();
            return;
        }
        let quiet = has_files || self.shot.is_some() || std::env::var_os("ALPANA_TAB").is_some();
        if !self.prefs.welcome_seen && !quiet {
            self.welcome.open();
            self.prefs.welcome_seen = true;
            self.prefs.save();
        }
    }

    /// Draw the welcome screen when it is open; `true` when it took the window.
    pub fn welcome_ui(&mut self, ui: &mut Ui, theme: &Theme) -> bool {
        if !self.welcome.is_open() {
            return false;
        }
        // Start only closes the screen: the gallery or document it covered is already there.
        let _ = self.welcome.show(ui, theme);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_ui::theme::Appearance;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_drawing_takes_900_ms_then_the_rest_fades_in() {
        let p = Progress::at(0.0, false);
        assert_eq!((p.draw, p.fade), (0.0, 0.0));
        let p = Progress::at(0.45, false);
        assert!((p.draw - 0.45).abs() < 1e-9 && p.fade == 0.0 && !p.finished());
        let p = Progress::at(DRAW_SECS, false);
        assert_eq!((p.draw, p.fade), (DRAW_SECS, 0.0));
        let p = Progress::at(DRAW_SECS + FADE_SECS / 2.0, false);
        assert!(p.fade > 0.4 && p.fade < 0.6);
        assert!(Progress::at(5.0, false).finished());
        // Reduce Motion or a keypress: the finished state at once.
        assert!(Progress::at(0.0, true).finished());
        assert_eq!(Progress::at(0.0, true).draw, DRAW_SECS);
    }

    #[test]
    fn a_petal_is_a_closed_pointed_shape_of_the_requested_length() {
        let pts = petal(100.0, 30.0);
        let top = pts.iter().map(|v| v.y).fold(f32::MAX, f32::min);
        let bottom = pts.iter().map(|v| v.y).fold(f32::MIN, f32::max);
        assert!(
            (top + 100.0).abs() < 0.5 && bottom.abs() < 0.5,
            "{top} {bottom}"
        );
        let half = pts.iter().map(|v| v.x.abs()).fold(0.0, f32::max);
        assert!((half - 30.0).abs() < 1.0);
    }

    type State = (Welcome, Option<WelcomeEvent>);

    fn harness(instant: bool) -> egui_kittest::Harness<'static, State> {
        let mut w = Welcome::default();
        w.open();
        w.instant = instant;
        if !instant {
            // The harness settles on construction; keep the drawing at its start.
            w.started = Some(1e9);
        }
        egui_kittest::Harness::new_ui_state(
            |ui, (w, ev): &mut State| {
                if let Some(e) = w.show(ui, &Theme::new(Appearance::Light)) {
                    *ev = Some(e);
                }
            },
            (w, None),
        )
    }

    #[test]
    fn the_finished_screen_shows_the_origin_line_and_start_closes_it() {
        let mut h = harness(true);
        h.run();
        // The test context has no Bengali font, so the plain form of the line is shown.
        let origin = tr("welcome-origin-plain");
        assert!(origin.starts_with("Named after Alpana"), "{origin}");
        h.get_by_label(&origin);
        h.get_by_label("Start").click();
        h.run();
        let (w, ev) = h.state();
        assert_eq!(*ev, Some(WelcomeEvent::Start));
        assert!(!w.is_open());
    }

    #[test]
    fn return_starts_once_the_drawing_is_finished() {
        let mut h = harness(true);
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().1, Some(WelcomeEvent::Start));
    }

    #[test]
    fn a_key_during_the_drawing_finishes_it_without_starting() {
        let mut h = harness(false);
        h.run_steps(2);
        assert!(!h.state().0.instant);
        h.key_press(egui::Key::A);
        h.run_steps(2);
        assert!(h.state().0.instant);
        assert_eq!(h.state().1, None);
        assert!(h.state().0.is_open());
    }
}

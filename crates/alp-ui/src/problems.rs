//! The Problems panel (spec §9.3) and the line/column helpers shared with the code editor.
//!
//! The panel lists every [`Diagnostic`] with its severity icon, `line:col`, message and code,
//! one button per quick fix, a counts header (`2 errors, 1 warning`) and a `No problems` empty
//! state. It never decides what a click does: [`ProblemsPanel::show`] returns a
//! [`ProblemAction`] and the host moves the caret or applies the fix.
//!
//! Severity colours come from `ui.visuals()`; everything else from the [`Theme`], plus an
//! optional callback for the "all good" colour, so no hex value lives here.

use std::ops::Range;

use alp_mermaid_common::{Diagnostic, Severity};
use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};

use crate::theme::chrome::pill;
use crate::theme::{font, Appearance, Hue, Role, Theme, RADIUS_ROW, S1, S2, S4, S5};
use crate::toolbar::{icon_only, paint_icon, ToolIcon};

/// Height of one problem row.
const ROW_H: f32 = 26.0;
/// Height of the header line (heading, summary, close button).
const HEADER_H: f32 = 28.0;
/// Width of the `line:col` column.
const POS_W: f32 = 44.0;

/// What the user asked for in the Problems panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemAction {
    /// Move the caret to (and reveal) this byte range.
    Goto(Range<usize>),
    /// Apply quick fix `fix_index` of the diagnostic at `diag_index` (an index into the
    /// slice given to [`ProblemsPanel::show`]).
    ApplyFix {
        /// Index of the diagnostic in the slice passed to `show`.
        diag_index: usize,
        /// Index into that diagnostic's `fixes`.
        fix_index: usize,
    },
}

/// 1-based `(line, column)` of byte offset `byte` in `source`.
///
/// The column counts Unicode scalar values, not bytes. `\n` and `\r\n` end a line; the `\r` of a
/// `\r\n` belongs to the line it ends, and a byte pointing at the `\n` of a `\r\n` reports the
/// same column as the `\r` (the end of the line). An offset past the end is clamped to the end;
/// an offset inside a multi-byte character is moved back to the start of that character.
pub fn line_col(source: &str, byte: usize) -> (usize, usize) {
    let mut byte = byte.min(source.len());
    while !source.is_char_boundary(byte) {
        byte -= 1;
    }
    // A byte pointing at the '\n' of "\r\n" is the end of the line, like the '\r'.
    if byte > 0
        && source.as_bytes()[byte - 1] == b'\r'
        && source.as_bytes().get(byte) == Some(&b'\n')
    {
        byte -= 1;
    }
    let before = &source[..byte];
    let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let col = source[line_start..byte].chars().count() + 1;
    (line, col)
}

/// Byte offset of 1-based `(line, col)` in `source`; the inverse of [`line_col`].
///
/// A `line` of 0 counts as 1 and a `col` of 0 as 1. A column past the end of the line is clamped
/// to the end of the line (before its `\n` or `\r\n`); a line past the end gives `source.len()`.
pub fn byte_of(source: &str, line: usize, col: usize) -> usize {
    let line = line.max(1);
    let col = col.max(1);
    let mut start = 0;
    for _ in 1..line {
        match source[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return source.len(),
        }
    }
    let rest = &source[start..];
    let line_len = rest.find('\n').unwrap_or(rest.len());
    let mut content = &rest[..line_len];
    if let Some(stripped) = content.strip_suffix('\r') {
        if line_len < rest.len() {
            content = stripped;
        }
    }
    match content.char_indices().nth(col - 1) {
        Some((i, _)) => start + i,
        None => start + content.len(),
    }
}

/// Paint the severity icon used by the panel and the editor gutter into `rect`.
///
/// Error is a filled circle, warning a filled triangle, info a ring. Colours are taken from
/// `visuals`; nothing is hard-coded.
pub fn paint_severity_icon(
    painter: &egui::Painter,
    rect: Rect,
    severity: Severity,
    visuals: &egui::Visuals,
) {
    let color = severity_color(visuals, severity);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    match severity {
        Severity::Error => {
            painter.circle_filled(c, r, color);
            let k = r * 0.45;
            let stroke = Stroke::new(1.2, visuals.extreme_bg_color);
            painter.line_segment([c + Vec2::new(-k, -k), c + Vec2::new(k, k)], stroke);
            painter.line_segment([c + Vec2::new(-k, k), c + Vec2::new(k, -k)], stroke);
        }
        Severity::Warning => {
            let pts = vec![
                c + Vec2::new(0.0, -r),
                c + Vec2::new(r * 1.1, r * 0.85),
                c + Vec2::new(-r * 1.1, r * 0.85),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment(
                [c + Vec2::new(0.0, -r * 0.3), c + Vec2::new(0.0, r * 0.3)],
                Stroke::new(1.2, visuals.extreme_bg_color),
            );
        }
        Severity::Info => {
            painter.circle_stroke(c, r, Stroke::new(1.4, color));
            painter.circle_filled(c, r * 0.25, color);
        }
    }
}

/// The colour for a severity, from egui visuals.
pub fn severity_color(visuals: &egui::Visuals, severity: Severity) -> Color32 {
    match severity {
        Severity::Error => visuals.error_fg_color,
        Severity::Warning => visuals.warn_fg_color,
        Severity::Info => visuals.hyperlink_color,
    }
}

/// `"2 errors, 1 warning"`, `"1 error"`, `"3 info"`; `"No problems"` when empty.
pub fn counts_summary(diagnostics: &[Diagnostic]) -> String {
    let count = |s: Severity| diagnostics.iter().filter(|d| d.severity == s).count();
    let (e, w, i) = (
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info),
    );
    let mut parts = Vec::new();
    if e > 0 {
        parts.push(format!("{e} {}", if e == 1 { "error" } else { "errors" }));
    }
    if w > 0 {
        parts.push(format!(
            "{w} {}",
            if w == 1 { "warning" } else { "warnings" }
        ));
    }
    if i > 0 {
        parts.push(format!("{i} info"));
    }
    if parts.is_empty() {
        "No problems".to_owned()
    } else {
        parts.join(", ")
    }
}

/// The Problems panel widget. Holds only presentation settings; the diagnostics are passed to
/// [`Self::show`] every frame.
#[derive(Default)]
pub struct ProblemsPanel {
    ok_color: Option<Box<dyn Fn() -> Color32>>,
}

impl ProblemsPanel {
    /// A panel with default colours (the "No problems" text uses the normal text colour).
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the colour of the "No problems" empty state (the brand leaf green), from a callback so
    /// the panel never contains a hex value.
    #[must_use]
    pub fn ok_color(mut self, f: impl Fn() -> Color32 + 'static) -> Self {
        self.ok_color = Some(Box::new(f));
        self
    }

    /// Show the panel. Rows are ordered errors first, then by position. Returns the action the
    /// user triggered this frame, if any: clicking a row (its position or message) gives
    /// [`ProblemAction::Goto`], clicking a fix button gives [`ProblemAction::ApplyFix`].
    pub fn show(
        &mut self,
        ui: &mut Ui,
        diagnostics: &[Diagnostic],
        source: &str,
    ) -> Option<ProblemAction> {
        let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
        if diagnostics.is_empty() {
            let color = self
                .ok_color
                .as_ref()
                .map_or_else(|| theme.success(), |f| f());
            empty_ok(ui, color, &theme);
            return None;
        }
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), HEADER_H),
            Layout::left_to_right(Align::Center),
            |ui| summary_header(ui, &theme, diagnostics),
        );
        self.rows(ui, &theme, diagnostics, source)
    }

    /// Like [`Self::show`] with the dock header of docs/UI_DIRECTION.md on one 28 pt line: the
    /// "Problems" heading, the summary and a "Close Problems" button at the right. Returns the
    /// action and whether the close button was clicked. With no diagnostics the summary is left
    /// out (the empty state says "No problems" itself).
    pub fn show_with_header(
        &mut self,
        ui: &mut Ui,
        diagnostics: &[Diagnostic],
        source: &str,
    ) -> (Option<ProblemAction>, bool) {
        let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
        let mut close = false;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), HEADER_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new("Problems")
                        .font(font(ui.ctx(), Role::Heading))
                        .color(theme.text_primary()),
                );
                ui.add_space(S4);
                if !diagnostics.is_empty() {
                    summary_header(ui, &theme, diagnostics);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = icon_only(ui, ToolIcon::Close, "Close Problems", false).clicked();
                });
            },
        );
        if diagnostics.is_empty() {
            let color = self
                .ok_color
                .as_ref()
                .map_or_else(|| theme.success(), |f| f());
            empty_ok(ui, color, &theme);
            return (None, close);
        }
        (self.rows(ui, &theme, diagnostics, source), close)
    }

    fn rows(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        diagnostics: &[Diagnostic],
        source: &str,
    ) -> Option<ProblemAction> {
        let mut order: Vec<usize> = (0..diagnostics.len()).collect();
        order.sort_by_key(|&i| (diagnostics[i].severity, diagnostics[i].span.start, i));

        let mut action = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for &i in &order {
                    let d = &diagnostics[i];
                    let (line, col) = line_col(source, d.span.start);
                    ui.push_id(("problem", i), |ui| {
                        if let Some(a) = problem_row(ui, theme, i, d, line, col) {
                            action = Some(a);
                        }
                    });
                }
            });
        action
    }
}

/// "No problems" empty state: a check glyph in `color` (the leaf) and the title in body text.
fn empty_ok(ui: &mut Ui, color: Color32, theme: &Theme) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(S5);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::empty());
        paint_icon(
            ui.painter(),
            ToolIcon::Check,
            rect.shrink(S1),
            Stroke::new(1.8, color),
        );
        ui.add_space(S2);
        ui.label(
            RichText::new("No problems")
                .font(font(ui.ctx(), Role::Body))
                .color(theme.text_primary()),
        );
    });
}

/// One glyph per severity present, then the counts label (exact text from [`counts_summary`]) in
/// label size and `text_secondary`. Lays out left to right in the current line.
fn summary_header(ui: &mut Ui, theme: &Theme, diagnostics: &[Diagnostic]) {
    for severity in [Severity::Error, Severity::Warning, Severity::Info] {
        if diagnostics.iter().any(|d| d.severity == severity) {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            paint_severity_icon(ui.painter(), rect, severity, ui.visuals());
        }
    }
    ui.label(
        RichText::new(counts_summary(diagnostics))
            .font(font(ui.ctx(), Role::Label))
            .color(theme.text_secondary()),
    );
}

/// (fill, text) of a severity's tint (colour system v2): errors on `error_soft` in primary text,
/// warnings on the turmeric tint in turmeric ink, info on the indigo tint in indigo ink.
pub fn severity_tint(theme: &Theme, severity: Severity) -> (Color32, Color32) {
    match severity {
        Severity::Error => (theme.error_soft(), theme.text_primary()),
        Severity::Warning => (
            theme.hue_soft(Hue::Turmeric.index()),
            theme.hue_ink(Hue::Turmeric.index()),
        ),
        Severity::Info => (
            theme.hue_soft(Hue::Indigo.index()),
            theme.hue_ink(Hue::Indigo.index()),
        ),
    }
}

/// One 26 pt row: icon, `line:col`, message, code pill in the severity's tint, fix links. Hover
/// washes the row in that tint.
fn problem_row(
    ui: &mut Ui,
    theme: &Theme,
    index: usize,
    d: &Diagnostic,
    line: usize,
    col: usize,
) -> Option<ProblemAction> {
    let mut action = None;
    let bg = ui.painter().add(Shape::Noop);
    let inner = ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = S4;
            ui.add_space(S2);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            paint_severity_icon(ui.painter(), rect, d.severity, ui.visuals());
            // A fixed 44 pt column, so the messages line up.
            let pos = ui
                .allocate_ui_with_layout(
                    Vec2::new(POS_W, ROW_H),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{line}:{col}"))
                                    .font(font(ui.ctx(), Role::Label))
                                    .color(theme.text_secondary()),
                            )
                            .sense(Sense::click()),
                        )
                    },
                )
                .inner;
            let msg = ui.add(
                egui::Label::new(
                    RichText::new(d.message.as_str())
                        .font(font(ui.ctx(), Role::Body))
                        .color(theme.text_primary()),
                )
                .sense(Sense::click()),
            );
            let (tint, ink) = severity_tint(theme, d.severity);
            pill(ui, theme, d.code, ink, tint);
            if pos.clicked() || msg.clicked() {
                action = Some(ProblemAction::Goto(d.span.clone()));
            }
            for (fi, fix) in d.fixes.iter().enumerate() {
                let link = egui::Button::new(
                    RichText::new(fix.title.as_str())
                        .font(font(ui.ctx(), Role::Label))
                        .color(theme.link()),
                )
                .frame(false);
                if ui.add(link).clicked() {
                    action = Some(ProblemAction::ApplyFix {
                        diag_index: index,
                        fix_index: fi,
                    });
                }
            }
        },
    );
    let rect = inner.response.rect;
    if ui.rect_contains_pointer(rect) {
        ui.painter().set(
            bg,
            Shape::rect_filled(
                rect,
                CornerRadius::same(RADIUS_ROW),
                severity_tint(theme, d.severity).0.gamma_multiply(0.6),
            ),
        );
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_mermaid_common::QuickFix;
    use proptest::prelude::*;

    #[test]
    fn severity_tints_keep_their_text_readable() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(appearance);
            let tints: Vec<_> = [Severity::Error, Severity::Warning, Severity::Info]
                .into_iter()
                .map(|s| severity_tint(&t, s))
                .collect();
            for (fill, ink) in &tints {
                let (f, i) = (fill.to_srgba_unmultiplied(), ink.to_srgba_unmultiplied());
                let rgba = |c: [u8; 4]| crate::theme::brand::Rgba::new(c[0], c[1], c[2], 255);
                assert!(rgba(i).contrast(rgba(f)) >= 4.5, "{appearance:?}");
            }
            assert_ne!(tints[0].0, tints[1].0, "errors and warnings differ");
            assert_ne!(tints[1].0, tints[2].0, "warnings and info differ");
        }
    }

    #[test]
    fn line_col_basic() {
        let s = "abc\ndef\n\nxyz";
        assert_eq!(line_col(s, 0), (1, 1));
        assert_eq!(line_col(s, 2), (1, 3));
        assert_eq!(line_col(s, 3), (1, 4)); // at the '\n'
        assert_eq!(line_col(s, 4), (2, 1));
        assert_eq!(line_col(s, 8), (3, 1)); // empty line
        assert_eq!(line_col(s, 9), (4, 1));
        assert_eq!(line_col(s, 12), (4, 4)); // end
        assert_eq!(line_col(s, 999), (4, 4)); // clamped
        assert_eq!(line_col("", 0), (1, 1));
    }

    #[test]
    fn line_col_multibyte_counts_chars() {
        let s = "aé日\n😀b";
        assert_eq!(line_col(s, 0), (1, 1));
        assert_eq!(line_col(s, 1), (1, 2));
        assert_eq!(line_col(s, 3), (1, 3));
        assert_eq!(line_col(s, 6), (1, 4));
        assert_eq!(line_col(s, 7), (2, 1));
        assert_eq!(line_col(s, 11), (2, 2));
        // inside a character: moves back to its start
        assert_eq!(line_col(s, 2), (1, 2));
        assert_eq!(line_col(s, 9), (2, 1));
    }

    #[test]
    fn line_col_crlf() {
        let s = "ab\r\ncd\r\n";
        assert_eq!(line_col(s, 2), (1, 3)); // at '\r'
        assert_eq!(line_col(s, 3), (1, 3)); // at '\n' of CRLF: end of line
        assert_eq!(line_col(s, 4), (2, 1));
        assert_eq!(line_col(s, 8), (3, 1));
    }

    #[test]
    fn byte_of_basic_and_clamps() {
        let s = "abc\ndef\n\nxyz";
        assert_eq!(byte_of(s, 1, 1), 0);
        assert_eq!(byte_of(s, 2, 2), 5);
        assert_eq!(byte_of(s, 1, 99), 3); // clamp to end of line
        assert_eq!(byte_of(s, 3, 1), 8);
        assert_eq!(byte_of(s, 4, 4), 12);
        assert_eq!(byte_of(s, 99, 1), s.len());
        assert_eq!(byte_of(s, 0, 0), 0);
    }

    #[test]
    fn byte_of_multibyte_and_crlf() {
        let s = "aé日\r\n😀b";
        assert_eq!(byte_of(s, 1, 3), 3);
        assert_eq!(byte_of(s, 1, 4), 6); // end of line, before '\r'
        assert_eq!(byte_of(s, 1, 99), 6);
        assert_eq!(byte_of(s, 2, 1), 8);
        assert_eq!(byte_of(s, 2, 2), 12);
    }

    proptest! {
        #[test]
        fn round_trip(s in "\\PC{0,60}|[a-z\\r\\n é日😀]{0,60}", b in 0usize..80) {
            let b = b.min(s.len());
            let mut cb = b;
            while !s.is_char_boundary(cb) { cb -= 1; }
            let (l, c) = line_col(&s, b);
            let back = byte_of(&s, l, c);
            // A byte at the '\n' of a CRLF maps to the '\r', everything else round-trips.
            let in_crlf = cb > 0 && s.as_bytes()[cb - 1] == b'\r' && s.as_bytes().get(cb) == Some(&b'\n');
            if in_crlf { prop_assert_eq!(back, cb - 1); } else { prop_assert_eq!(back, cb); }
        }

        #[test]
        fn never_panics(s in "\\PC{0,40}", l in 0usize..50, c in 0usize..50, b in 0usize..100) {
            let _ = line_col(&s, b);
            let r = byte_of(&s, l, c);
            prop_assert!(r <= s.len() && s.is_char_boundary(r));
        }
    }

    #[test]
    fn summary_text() {
        let d = |s| Diagnostic::new(s, 0..1, "c", "m");
        assert_eq!(counts_summary(&[]), "No problems");
        assert_eq!(
            counts_summary(&[d(Severity::Error), d(Severity::Error), d(Severity::Warning)]),
            "2 errors, 1 warning"
        );
        assert_eq!(counts_summary(&[d(Severity::Error)]), "1 error");
        assert_eq!(
            counts_summary(&[
                d(Severity::Warning),
                d(Severity::Warning),
                d(Severity::Info)
            ]),
            "2 warnings, 1 info"
        );
    }

    fn sample() -> Vec<Diagnostic> {
        let mut e = Diagnostic::new(
            Severity::Error,
            4..6,
            "bad-arrow",
            "Expected '-->' after node id",
        );
        e.fixes.push(QuickFix {
            title: "Insert arrow".into(),
            edits: vec![],
        });
        let w = Diagnostic::new(
            Severity::Warning,
            0..3,
            "unused-class",
            "Unused classDef 'x'",
        );
        vec![w, e]
    }

    #[test]
    fn panel_goto_and_fix() {
        use egui_kittest::kittest::Queryable;
        let diags = sample();
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, state: &mut Option<ProblemAction>| {
                let mut panel = ProblemsPanel::new();
                if let Some(a) = panel.show(ui, &sample(), "abc\ndef") {
                    *state = Some(a);
                }
            },
            None,
        );
        harness.run();
        // header and both rows are present
        harness.get_by_label("1 error, 1 warning");
        harness.get_by_label("2:1"); // the error at byte 4 ("def" line 2, col 1)
        harness.get_by_label("Expected '-->' after node id").click();
        harness.run();
        assert_eq!(
            harness.state(),
            &Some(ProblemAction::Goto(diags[1].span.clone()))
        );
        harness.get_by_label("Insert arrow").click();
        harness.run();
        assert_eq!(
            harness.state(),
            &Some(ProblemAction::ApplyFix {
                diag_index: 1,
                fix_index: 0
            })
        );
    }

    #[test]
    fn dock_header_has_heading_summary_and_close() {
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, state: &mut (Option<ProblemAction>, bool)| {
                let mut panel = ProblemsPanel::new();
                let (a, close) = panel.show_with_header(ui, &sample(), "abc\ndef");
                state.0 = state.0.take().or(a);
                state.1 |= close;
            },
            (None, false),
        );
        harness.run();
        harness.get_by_label("Problems");
        harness.get_by_label("1 error, 1 warning");
        harness.get_by_label("Unused classDef 'x'").click();
        harness.run();
        assert_eq!(harness.state().0, Some(ProblemAction::Goto(0..3)));
        harness.get_by_label("Close Problems").click();
        harness.run();
        assert!(harness.state().1);
    }

    #[test]
    fn dock_header_without_problems_shows_one_empty_state() {
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::new_ui(|ui| {
            let mut p = ProblemsPanel::new();
            assert!(p.show_with_header(ui, &[], "").0.is_none());
        });
        harness.run();
        assert_eq!(harness.query_all_by_label("No problems").count(), 1);
        harness.get_by_label("Close Problems");
    }

    #[test]
    fn panel_empty_state() {
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::new_ui(|ui| {
            let mut p = ProblemsPanel::new().ok_color(|| Color32::PLACEHOLDER);
            assert!(p.show(ui, &[], "").is_none());
        });
        harness.run();
        assert_eq!(harness.query_all_by_label("No problems").count(), 1);
    }
}

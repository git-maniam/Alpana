//! The Problems panel (spec §9.3) and the line/column helpers shared with the code editor.
//!
//! The panel lists every [`Diagnostic`] with its severity icon, `line:col`, message and code,
//! one button per quick fix, a counts header (`2 errors, 1 warning`) and a `No problems` empty
//! state. It never decides what a click does: [`ProblemsPanel::show`] returns a
//! [`ProblemAction`] and the host moves the caret or applies the fix.
//!
//! Colours come from `ui.visuals()` (error, warning, hyperlink for info) plus an optional
//! callback for the "all good" colour, so no hex value lives here.

use std::ops::Range;

use alp_mermaid_common::{Diagnostic, Severity};
use egui::{Align, Color32, Layout, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};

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
        let mut action = None;
        if diagnostics.is_empty() {
            let color = self
                .ok_color
                .as_ref()
                .map_or_else(|| ui.visuals().text_color(), |f| f());
            ui.label(RichText::new("No problems").strong().color(color));
            return None;
        }
        ui.label(RichText::new(counts_summary(diagnostics)).strong());
        ui.separator();

        let mut order: Vec<usize> = (0..diagnostics.len()).collect();
        order.sort_by_key(|&i| (diagnostics[i].severity, diagnostics[i].span.start, i));

        let weak = ui.visuals().weak_text_color();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for &i in &order {
                    let d = &diagnostics[i];
                    let (line, col) = line_col(source, d.span.start);
                    ui.push_id(("problem", i), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            paint_severity_icon(ui.painter(), rect, d.severity, ui.visuals());
                            let pos = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{line}:{col}"))
                                        .monospace()
                                        .color(weak),
                                )
                                .sense(Sense::click()),
                            );
                            let msg =
                                ui.add(egui::Label::new(d.message.as_str()).sense(Sense::click()));
                            ui.label(RichText::new(d.code).small().color(weak));
                            if pos.clicked() || msg.clicked() {
                                action = Some(ProblemAction::Goto(d.span.clone()));
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                for (fi, fix) in d.fixes.iter().enumerate() {
                                    if ui.small_button(fix.title.as_str()).clicked() {
                                        action = Some(ProblemAction::ApplyFix {
                                            diag_index: i,
                                            fix_index: fi,
                                        });
                                    }
                                }
                            });
                        });
                    });
                }
            });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_mermaid_common::QuickFix;
    use proptest::prelude::*;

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

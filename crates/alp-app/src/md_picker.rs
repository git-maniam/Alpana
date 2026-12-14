//! The sheet that asks which diagram of a Markdown file to open: one row per Mermaid block with a
//! rendered preview (the gallery's preview cache), its first line, and Open buttons.

use crate::md_doc::{body_lf, first_line};
use alp_i18n::{tr, tr_args};
use alp_io::markdown::scan;
use alp_ui::gallery_preview::{PreviewCache, PreviewKey, PreviewState};
use alp_ui::theme::chrome::{card_frame, primary_button, secondary_button};
use alp_ui::theme::{font, Role, Theme, S3, S4, S5};
use egui::{vec2, Context, RichText, Sense, StrokeKind};
use std::path::PathBuf;

/// Breathing room between a preview's drawing and its frame.
const PAD: f32 = 8.0;

/// Size of one row's preview.
const PREVIEW: egui::Vec2 = egui::vec2(180.0, 108.0);
/// How many blocks the sheet lists before it says "and more": a file with hundreds of diagrams
/// would otherwise make hundreds of previews.
const MAX_ROWS: usize = 200;

/// What the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerEvent {
    /// Open the block with this ordinal.
    Open(usize),
    /// Open every block, each in its own tab.
    All,
    Cancel,
}

/// The sheet's state: the file's text (kept so a chosen block opens without another read).
pub struct Picker {
    pub path: PathBuf,
    pub text: String,
    bodies: Vec<String>,
    previews: PreviewCache,
    id: egui::Id,
}

impl Picker {
    pub fn new(path: PathBuf, text: String) -> Self {
        let bodies = scan(&text).iter().map(|b| body_lf(&text, b)).collect();
        Self {
            path,
            text,
            bodies,
            previews: PreviewCache::new(),
            id: egui::Id::unique("md_block_picker"),
        }
    }

    /// The number of blocks.
    pub fn count(&self) -> usize {
        self.bodies.len()
    }

    /// Whether previews are still being built (a screenshot waits for them).
    pub fn previews_pending(&self) -> bool {
        self.previews.pending()
    }

    fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// Draw the sheet; returns the user's choice once there is one.
    pub fn show(&mut self, ctx: &Context, theme: &Theme) -> Option<PickerEvent> {
        let mut event = None;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            return Some(PickerEvent::Cancel);
        }
        let count = self.count();
        let name = self.name();
        let dark = theme.appearance.is_dark();
        egui::Modal::new(self.id).show(ctx, |ui| {
            ui.set_width(520.0_f32.min((ctx.content_rect().width() - 64.0).max(200.0)));
            ui.label(
                RichText::new(tr_args("md-picker-title", &[("name", &name)]))
                    .font(font(ctx, Role::Title))
                    .color(theme.text_primary()),
            );
            ui.label(
                RichText::new(tr_args(
                    "md-picker-subtitle",
                    &[("count", &count.to_string())],
                ))
                .font(font(ctx, Role::Label))
                .color(theme.text_secondary()),
            );
            ui.add_space(S4);
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 220.0).clamp(160.0, 520.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for i in 0..count.min(MAX_ROWS) {
                        if let Some(e) = self.row(ui, theme, i, count, dark) {
                            event = Some(e);
                        }
                        ui.add_space(S3);
                    }
                });
            ui.add_space(S4);
            ui.horizontal(|ui| {
                if primary_button(ui, theme, &tr("md-open-all")).clicked() {
                    event = Some(PickerEvent::All);
                }
                if secondary_button(ui, theme, &tr("md-cancel")).clicked() {
                    event = Some(PickerEvent::Cancel);
                }
            });
        });
        self.previews
            .pump(ctx, PREVIEW - vec2(2.0 * PAD, 2.0 * PAD));
        event
    }

    fn row(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        i: usize,
        count: usize,
        dark: bool,
    ) -> Option<PickerEvent> {
        let mut event = None;
        let frame = card_frame(theme, false, false);
        let body = self.bodies[i].clone();
        frame.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(PREVIEW, Sense::hover());
                ui.painter().rect_filled(rect, 4.0, theme.canvas_bg());
                ui.painter().rect_stroke(
                    rect,
                    4.0,
                    egui::Stroke::new(1.0, theme.border()),
                    StrokeKind::Inside,
                );
                let key = PreviewKey::with_id("markdown", i, dark);
                match self.previews.get(
                    ui.ctx(),
                    key,
                    &body,
                    rect.size() - vec2(2.0 * PAD, 2.0 * PAD),
                ) {
                    PreviewState::Ready(shapes) => {
                        let mut shapes = shapes.to_vec();
                        for s in &mut shapes {
                            s.translate(rect.min.to_vec2() + vec2(PAD, PAD));
                        }
                        ui.painter_at(rect.shrink(1.0)).extend(shapes);
                    }
                    PreviewState::Pending => {}
                    PreviewState::Failed => {
                        let text: String = body.lines().take(7).collect::<Vec<_>>().join("\n");
                        ui.painter_at(rect).text(
                            rect.min + vec2(S4, S4),
                            egui::Align2::LEFT_TOP,
                            text,
                            egui::FontId::monospace(10.0),
                            theme.text_secondary(),
                        );
                    }
                }
                ui.add_space(S5);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tr_args(
                            "md-block-of",
                            &[
                                ("index", &(i + 1).to_string()),
                                ("count", &count.to_string()),
                            ],
                        ))
                        .font(font(ui.ctx(), Role::HeadingLarge))
                        .color(theme.text_primary()),
                    );
                    let line = first_line(&body);
                    let (text, color) = if line.is_empty() {
                        (tr("md-empty-block"), theme.text_secondary())
                    } else {
                        (line, theme.text_secondary())
                    };
                    ui.label(
                        RichText::new(text)
                            .font(egui::FontId::monospace(11.0))
                            .color(color),
                    );
                    ui.add_space(S4);
                    if secondary_button(ui, theme, &tr("md-open-block")).clicked() {
                        event = Some(PickerEvent::Open(i));
                    }
                });
            });
        });
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_ui::theme::Appearance;
    use egui_kittest::kittest::Queryable;

    const MD: &str = "intro\n\n```mermaid\nflowchart TD\n    A --> B\n```\n\n```mermaid\nsequenceDiagram\n    A->>B: hi\n```\n";

    fn harness() -> egui_kittest::Harness<'static, Option<PickerEvent>> {
        let mut picker = Picker::new("/tmp/x.md".into(), MD.to_owned());
        egui_kittest::Harness::new_ui_state(
            move |ui, state: &mut Option<PickerEvent>| {
                if let Some(e) = picker.show(ui.ctx(), &Theme::new(Appearance::Light)) {
                    *state = Some(e);
                }
            },
            None,
        )
    }

    #[test]
    fn the_sheet_lists_every_block_with_its_first_line() {
        let mut h = harness();
        h.run();
        h.get_by_label("Open block 1 of 2");
        h.get_by_label("Open block 2 of 2");
        h.get_by_label("flowchart TD");
        h.get_by_label("sequenceDiagram");
        h.get_by_label("Open a diagram from x.md");
    }

    #[test]
    fn open_buttons_report_their_block_and_open_all_and_cancel_work() {
        let mut h = harness();
        h.run();
        h.get_all_by_label("Open").nth(1).unwrap().click();
        h.run();
        assert_eq!(*h.state(), Some(PickerEvent::Open(1)));

        let mut h = harness();
        h.run();
        h.get_by_label("Open all").click();
        h.run();
        assert_eq!(*h.state(), Some(PickerEvent::All));

        let mut h = harness();
        h.run();
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(*h.state(), Some(PickerEvent::Cancel));
    }

    #[test]
    fn escape_cancels() {
        let mut h = harness();
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(*h.state(), Some(PickerEvent::Cancel));
    }
}

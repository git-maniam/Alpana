//! The ⌘. quick-fix menu of the Code tab: a small popup at the caret that lists the fix titles
//! of the diagnostic under the caret. Keys (Up, Down, Enter, Esc) are handled by the editor;
//! this file holds the state and the drawing.

use alp_mermaid_common::Diagnostic;
use egui::{Frame, Id, Pos2, Sense, Vec2};

/// The open menu: the fixes of one diagnostic.
pub(super) struct FixMenu {
    /// The diagnostic under the caret that has fixes; `None` shows "No fixes available".
    pub(super) diag: Option<usize>,
    pub(super) sel: usize,
    /// `query_key` of the text and caret once the menu was drawn; a change closes the menu.
    pub(super) key: Option<u64>,
}

impl FixMenu {
    /// How many fixes the menu lists.
    pub(super) fn len(&self, diags: &[Diagnostic]) -> usize {
        self.diag
            .and_then(|d| diags.get(d))
            .map_or(0, |d| d.fixes.len())
    }
}

/// Draw the menu with its top-left corner at `at`. Returns the fix clicked, if any.
pub(super) fn show(
    ctx: &egui::Context,
    id: Id,
    at: Pos2,
    menu: &FixMenu,
    diags: &[Diagnostic],
    font_size: f32,
) -> Option<usize> {
    let mut clicked = None;
    let fixes = menu
        .diag
        .and_then(|d| diags.get(d))
        .map_or(&[][..], |d| &d.fixes[..]);
    egui::Area::new(id.with("quickfix"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at)
        .show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_min_width(260.0);
                ui.weak(alp_i18n::tr("code-quickfix-title"));
                if fixes.is_empty() {
                    ui.label(alp_i18n::tr("code-quickfix-none"));
                }
                let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
                for (i, fix) in fixes.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), row_h),
                        Sense::click(),
                    );
                    if i == menu.sel {
                        ui.painter()
                            .rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                    } else if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, 3.0, ui.visuals().widgets.hovered.bg_fill);
                    }
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::MenuItem, true, fix.title.as_str())
                    });
                    ui.painter().text(
                        Pos2::new(rect.left() + 6.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &fix.title,
                        egui::FontId::proportional(font_size.min(14.0)),
                        ui.visuals().text_color(),
                    );
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}

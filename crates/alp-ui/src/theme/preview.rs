//! A small widget gallery for checking the theme by eye (see `examples/theme_preview.rs`).

use alp_mermaid_common::highlight::TokenClass as T;
use egui::{
    pos2, text::LayoutJob, vec2, Align, Align2, Color32, FontId, Frame, Layout, Rect, RichText,
    Sense, Stroke, StrokeKind, TextFormat, Ui,
};

use super::chrome::{bar_frame, empty_state, hairline, pill, section_header, segmented, vdivider};
use super::{Appearance, Theme, CORNER_RADIUS, SMALL_SIZE};
use crate::toolbar::{icon_button, icon_only, paint_icon, ToolIcon};

/// A Mermaid snippet pre-split into token classes, as the code editor would colour it.
const SAMPLE: &[&[(&str, T)]] = &[
    &[("%% order flow", T::Comment)],
    &[("flowchart", T::Header), (" LR", T::Plain)],
    &[
        ("    A", T::Identifier),
        ("[", T::Operator),
        ("\"Start\"", T::String),
        ("]", T::Operator),
        (" --> ", T::Operator),
        ("B", T::Identifier),
        ("{", T::Operator),
        ("Valid?", T::String),
        ("}", T::Operator),
    ],
    &[
        ("    B", T::Identifier),
        (" -- yes --> ", T::Operator),
        ("C", T::Identifier),
        ("@{ shape: rounded }", T::Metadata),
    ],
    &[("    subgraph", T::Keyword), (" Billing", T::Identifier)],
    &[
        ("        D", T::Identifier),
        (" --> ", T::Operator),
        ("E", T::Identifier),
    ],
    &[("    end", T::Keyword)],
    &[
        ("    style", T::Keyword),
        (" C fill:", T::Plain),
        ("#f30", T::Color),
    ],
    &[
        ("    gantt: ", T::Plain),
        ("2026-01-31", T::Date),
        (" ", T::Plain),
        ("42", T::Number),
    ],
    &[("%%{init: {}}%%", T::Directive), ("  ???", T::Error)],
];

/// Shows the gallery in the theme egui is currently using.
pub fn preview(ui: &mut Ui) {
    let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
    preview_with(ui, &theme);
}

/// Shows the gallery in an explicit theme, so light and dark can sit side by side. The caller
/// should have set `ui.set_style(theme.style())` on the enclosing `Ui`.
pub fn preview_with(ui: &mut Ui, theme: &Theme) {
    Frame::new()
        .fill(theme.panel_bg())
        .corner_radius(CORNER_RADIUS)
        .stroke(Stroke::new(1.0, theme.border()))
        .show(ui, |ui| {
            toolbar(ui, theme);
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                code_pane(&mut cols[0], theme);
                canvas_pane(&mut cols[1], theme);
            });
            ui.add_space(6.0);
            status_row(ui, theme);
        });
}

fn toolbar(ui: &mut Ui, theme: &Theme) {
    bar_frame(theme)
        .corner_radius(CORNER_RADIUS)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let id = ui.make_persistent_id("tab");
                let mut tab: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0);
                let tabs = [
                    (Some(ToolIcon::Canvas), "Canvas"),
                    (Some(ToolIcon::Code), "Code"),
                ];
                if let Some(i) = segmented(ui, theme, "preview-tabs", &tabs, tab, false) {
                    tab = i;
                }
                ui.data_mut(|d| d.insert_temp(id, tab));
                vdivider(ui, theme, 20.0);
                let tool_id = ui.make_persistent_id("tool");
                let mut tool: usize = ui.data(|d| d.get_temp(tool_id)).unwrap_or(0);
                let tools = [
                    (Some(ToolIcon::Select), "Select (V)"),
                    (Some(ToolIcon::Hand), "Hand (H)"),
                ];
                if let Some(i) = segmented(ui, theme, "preview-tools", &tools, tool, true) {
                    tool = i;
                }
                ui.data_mut(|d| d.insert_temp(tool_id, tool));
                vdivider(ui, theme, 20.0);
                icon_only(ui, ToolIcon::Fit, "Zoom to Fit", false);
                icon_only(ui, ToolIcon::ActualSize, "Actual Size", false);
                pill(
                    ui,
                    theme,
                    "100%",
                    theme.text_secondary(),
                    theme.control_bg(),
                );
                vdivider(ui, theme, 20.0);
                icon_button(ui, ToolIcon::Arrange, "Auto-arrange", false);
                icon_only(ui, ToolIcon::Export, "Export SVG", false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let appearance_id = ui.make_persistent_id("appearance");
                    let mut pick: usize = ui.data(|d| d.get_temp(appearance_id)).unwrap_or(0);
                    let items = [
                        (Some(ToolIcon::Auto), "Auto"),
                        (Some(ToolIcon::Sun), "Light"),
                        (Some(ToolIcon::Moon), "Dark"),
                    ];
                    if let Some(i) = segmented(ui, theme, "preview-appearance", &items, pick, true)
                    {
                        pick = i;
                    }
                    ui.data_mut(|d| d.insert_temp(appearance_id, pick));
                    vdivider(ui, theme, 20.0);
                    icon_only(ui, ToolIcon::SidebarRight, "Inspector", true);
                    icon_only(ui, ToolIcon::SidebarLeft, "Palette", true);
                    icon_only(ui, ToolIcon::Minimap, "Minimap", false);
                    icon_only(ui, ToolIcon::Grid, "Snap to grid", false);
                });
            });
            ui.horizontal(|ui| {
                // Disabled and framed controls, to judge the interaction states side by side.
                let _ = ui.button("Secondary");
                let _ = ui.add(
                    egui::Button::new(RichText::new("Primary").color(theme.on_accent()))
                        .fill(theme.accent()),
                );
                let _ = ui.add_enabled(false, egui::Button::new("Disabled"));
                let mut text = String::from("Search");
                ui.add(egui::TextEdit::singleline(&mut text).desired_width(90.0));
            });
        });
}

fn code_pane(ui: &mut Ui, theme: &Theme) {
    Frame::new()
        .fill(theme.editor_bg())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(4)
        .inner_margin(8)
        .show(ui, |ui| {
            let font = FontId::monospace(12.0);
            let mut job = LayoutJob::default();
            for line in SAMPLE {
                for (text, class) in *line {
                    job.append(
                        text,
                        0.0,
                        TextFormat {
                            font_id: font.clone(),
                            color: theme.syntax_color(*class),
                            italics: *class == T::Comment,
                            ..Default::default()
                        },
                    );
                }
                job.append(
                    "\n",
                    0.0,
                    TextFormat {
                        font_id: font.clone(),
                        ..Default::default()
                    },
                );
            }
            ui.add(egui::Label::new(job).selectable(true));
        });
}

fn canvas_pane(ui: &mut Ui, theme: &Theme) {
    let size = vec2(ui.available_width(), 190.0);
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let r = resp.rect;
    painter.rect_filled(r, 4, theme.canvas_bg());
    let mut y = r.top() + 10.0;
    while y < r.bottom() {
        let mut x = r.left() + 10.0;
        while x < r.right() {
            painter.circle_filled(pos2(x, y), 1.0, theme.grid_dot());
            x += 20.0;
        }
        y += 20.0;
    }
    let line = Stroke::new(1.5, theme.line_work());
    let a = Rect::from_min_size(r.min + vec2(24.0, 30.0), vec2(90.0, 40.0));
    let b = Rect::from_min_size(r.min + vec2(r.width() - 120.0, 110.0), vec2(90.0, 40.0));
    painter.line_segment([a.right_center(), pos2(b.center().x, a.center().y)], line);
    painter.line_segment([pos2(b.center().x, a.center().y), b.center_top()], line);
    painter.rect_stroke(a, 4, line, StrokeKind::Inside);
    painter.rect_stroke(b, 4, line, StrokeKind::Inside);
    painter.text(
        a.center(),
        Align2::CENTER_CENTER,
        "Start",
        FontId::proportional(13.0),
        theme.line_work(),
    );
    painter.text(
        b.center(),
        Align2::CENTER_CENTER,
        "Done",
        FontId::proportional(13.0),
        theme.line_work(),
    );
    // Selected element: tint, accent outline, four handles.
    let sel = b.expand(3.0);
    painter.rect_filled(sel, 4, theme.selection());
    painter.rect_stroke(
        sel,
        4,
        Stroke::new(1.5, theme.accent()),
        StrokeKind::Outside,
    );
    for c in [
        sel.left_top(),
        sel.right_top(),
        sel.left_bottom(),
        sel.right_bottom(),
    ] {
        painter.circle_filled(c, 4.0, theme.handle());
        painter.circle_stroke(c, 4.0, Stroke::new(1.5, theme.accent()));
    }
    // Smart guide.
    painter.line_segment(
        [
            pos2(a.center().x, r.top() + 4.0),
            pos2(a.center().x, r.bottom() - 4.0),
        ],
        Stroke::new(1.0, theme.guide()),
    );
    // Faint empty-state motif ring, to judge the 6 % / 8 % strokes.
    painter.circle_stroke(
        r.right_top() + vec2(-46.0, 46.0),
        26.0,
        Stroke::new(2.0, theme.motif_stroke()),
    );
}

fn status_row(ui: &mut Ui, theme: &Theme) {
    bar_frame(theme)
        .corner_radius(CORNER_RADIUS)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Flowchart \u{b7} TD \u{b7} 3 elements \u{b7} 100%")
                        .size(SMALL_SIZE)
                        .color(theme.text_secondary()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Right to left: the last chip added is leftmost.
                    chip(
                        ui,
                        theme,
                        Some(ToolIcon::Check),
                        "Valid Mermaid",
                        theme.success(),
                    );
                    chip(ui, theme, None, "1 warning", theme.warning_text());
                    chip(ui, theme, None, "1 error", theme.error());
                });
            });
        });
    hairline(ui, theme);
    ui.horizontal(|ui| {
        ui.hyperlink_to("Docs", "https://mermaid.js.org");
        ui.label(
            RichText::new("Secondary text")
                .color(theme.text_secondary())
                .small(),
        );
    });
    section_header(ui, theme, "Section header", true);
    empty_state(
        ui,
        theme,
        ToolIcon::Check,
        "No problems",
        "Empty-state placeholder",
    );
}

/// A status bar chip stand-in: glyph (when given) and text in `color`.
fn chip(ui: &mut Ui, theme: &Theme, icon: Option<ToolIcon>, text: &str, color: Color32) {
    let _ = theme;
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::empty());
            paint_icon(ui.painter(), icon, r, Stroke::new(1.5, color));
        }
        ui.label(RichText::new(text).size(SMALL_SIZE).color(color));
    });
}

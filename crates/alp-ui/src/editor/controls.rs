//! Canvas overlays shared by diagram documents and the mixed canvas.
use crate::palette::PaletteEvent;
use crate::theme::Theme;
use crate::toolbar::{icon_only, ToolIcon};
use alp_canvas::{CanvasView, Tool};
use alp_core::Palette;
use egui::{pos2, vec2, Rect, Ui};

const SHORTCUTS: [(&str, ToolIcon); 6] = [
    ("shape:rect", ToolIcon::Rectangle),
    ("shape:box", ToolIcon::Rectangle),
    ("shape:diam", ToolIcon::Diamond),
    ("edge:arrow", ToolIcon::Arrow),
    ("connector:arrow", ToolIcon::Arrow),
    ("shape:text", ToolIcon::Text),
];

/// Reserve the same rectangles for minimap placement and pointer hit testing.
pub(super) struct Controls<'a> {
    items: Vec<(&'a alp_core::PaletteItem, ToolIcon)>,
    pub rects: [Rect; 2],
}

impl<'a> Controls<'a> {
    pub fn new(canvas: Rect, palette: &'a Palette, banner: bool) -> Self {
        let mut items = Vec::new();
        let mut rects = [Rect::NOTHING; 2];
        if canvas.height() >= 100.0 && canvas.width() >= 166.0 {
            rects[1] =
                Rect::from_min_size(canvas.left_bottom() + vec2(10.0, -46.0), vec2(148.0, 36.0));
        }
        if !banner && canvas.height() >= 100.0 && canvas.width() >= 88.0 {
            let limit = ((canvas.width() - 88.0) / 32.0) as usize;
            for section in &palette.sections {
                for item in &section.items {
                    if let Some(&(_, icon)) = SHORTCUTS.iter().find(|(id, _)| *id == item.id) {
                        items.push((item, icon));
                    }
                }
            }
            items.sort_by_key(|(item, _)| SHORTCUTS.iter().position(|(id, _)| *id == item.id));
            items.truncate(limit);
            let size = vec2(70.0 + 32.0 * items.len() as f32, 36.0);
            rects[0] = Rect::from_center_size(pos2(canvas.center().x, canvas.top() + 26.0), size);
        }
        Self { items, rects }
    }

    pub fn show(self, ui: &mut Ui, theme: &Theme, view: &mut CanvasView) -> Option<PaletteEvent> {
        let mut event = None;
        for (index, rect) in self.rects.into_iter().enumerate() {
            if !rect.is_positive() {
                continue;
            }
            let mut bar = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("canvas_controls", index))
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            bar.interact(
                rect,
                bar.scope_id().with("background"),
                egui::Sense::click_and_drag(),
            );
            bar.painter().rect(
                rect,
                6.0,
                theme.panel_bg(),
                egui::Stroke::new(1.0, theme.border()),
                egui::StrokeKind::Inside,
            );
            bar.spacing_mut().item_spacing.x = 2.0;
            bar.add_space(4.0);
            if index == 1 {
                if icon_only(&mut bar, ToolIcon::Minus, "Zoom out", false).clicked() {
                    view.request_zoom_out();
                }
                let label = format!("{:.0}%", view.camera.zoom_percent());
                if bar
                    .add_sized(
                        [44.0, 28.0],
                        egui::Button::new(egui::RichText::new(label).size(12.0)).frame(false),
                    )
                    .on_hover_text("Actual Size (100%)")
                    .clicked()
                {
                    view.request_zoom_100();
                }
                if icon_only(&mut bar, ToolIcon::Plus, "Zoom in", false).clicked() {
                    view.request_zoom_in();
                }
                if icon_only(&mut bar, ToolIcon::Fit, "Zoom to Fit ⇧⌘1", false).clicked() {
                    view.request_fit_all();
                }
                continue;
            }
            for (tool, icon, label) in [
                (Tool::Select, ToolIcon::Select, "Select (V)"),
                (Tool::Hand, ToolIcon::Hand, "Hand (H)"),
            ] {
                if icon_only(
                    &mut bar,
                    icon,
                    label,
                    view.tool == tool && view.armed.is_none(),
                )
                .clicked()
                {
                    view.armed = None;
                    view.arm_edge(None);
                    view.tool = tool;
                }
            }
            for (item, icon) in &self.items {
                let selected = view.armed.as_ref() == Some(&item.id);
                if icon_only(
                    &mut bar,
                    *icon,
                    &alp_i18n::tr_args("canvas-draw-item", &[("name", &item.name)]),
                    selected,
                )
                .clicked()
                {
                    view.tool = Tool::Select;
                    event = Some(if *icon == ToolIcon::Arrow {
                        PaletteEvent::EdgeStyle(item.id.clone())
                    } else if selected {
                        PaletteEvent::Disarm
                    } else {
                        PaletteEvent::Arm(item.id.clone())
                    });
                }
            }
        }
        event
    }
}

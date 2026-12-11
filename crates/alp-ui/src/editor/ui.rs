//! The editor's frame: palette (left), canvas (centre), inspector (right).

use super::Editor;
use crate::inspector::{InspectorEdit, InspectorSelection, ShapeCatalogue};
use crate::palette::PaletteEvent;
use crate::theme::{Appearance, Theme};
use alp_canvas::{CanvasAction, CanvasColors, EguiMeasurer, ElementClass};
use alp_core::ElementId;
use kurbo::Point;
use std::sync::Arc;

/// Gap between a selected node and an item placed next to it by a palette double-click.
const NEXT_TO_GAP: f64 = 60.0;

impl Editor {
    /// Draw the editor into `ui` with the theme of the current egui appearance. Call it once per
    /// frame from the canvas tab.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
        self.ui_with_theme(ui, &theme);
    }

    /// [`Editor::ui`] with an explicit theme.
    pub fn ui_with_theme(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        if !self.egui_measurer {
            self.measurer = Arc::new(EguiMeasurer::new(ui.ctx()));
            self.engine.set_measurer(self.measurer.clone());
            self.egui_measurer = true;
        }
        // Refresh the cached palette and schema before the panels read them.
        self.cache.refresh(&self.engine);
        self.palette_panel.set_armed(self.view.armed.clone());

        let mut events = Vec::new();
        if self.show_palette {
            egui::Panel::left("alp_editor_palette")
                .resizable(true)
                .default_size(232.0)
                .size_range(180.0..=380.0)
                .show(ui, |ui| {
                    let palette = self.cache.palette().clone();
                    let kind = self.engine.kind();
                    let icon = |item: &alp_core::PaletteItem| {
                        kind.and_then(|k| k.icon_scene(&item.icon_shape))
                    };
                    events = self.palette_panel.show(ui, &palette, theme, &icon);
                });
        }
        let mut edits: Vec<InspectorEdit> = Vec::new();
        if self.show_inspector {
            egui::Panel::right("alp_editor_inspector")
                .resizable(true)
                .default_size(280.0)
                .show(ui, |ui| {
                    edits = self.inspector_ui(ui, theme);
                });
        }

        let mut actions: Vec<CanvasAction> = Vec::new();
        egui::CentralPanel::default().show(ui, |ui| {
            if self.engine.has_errors() {
                ui.colored_label(
                    theme.error(),
                    "The code has errors. The canvas is read-only until they are fixed (Code tab).",
                );
            }
            if let Some(e) = &self.last_error {
                ui.colored_label(theme.error(), e);
            }
            let avail = ui.available_size();
            self.view_size = (avail.x, avail.y);
            self.view.colors = Some(canvas_colors(theme));
            let src = self.cache.source(&self.engine, &*self.measurer);
            actions = self.view.show(ui, &src);
        });

        for event in events {
            self.palette_event(event);
        }
        for action in actions {
            // Refusals are remembered in `last_error`; the canvas is read-only in that state.
            let _ = self.dispatch(action);
        }
        for edit in edits {
            let _ = self.apply_inspector_edit(edit);
        }
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, theme: &Theme) -> Vec<InspectorEdit> {
        let ids = self.view.selection.clone();
        let kinds = ids
            .iter()
            .filter_map(|i| self.engine.element(*i).map(|e| e.kind.clone()))
            .collect::<Vec<_>>();
        let ids: Vec<ElementId> = ids
            .into_iter()
            .filter(|i| self.engine.element(*i).is_some())
            .collect();
        let model = self.engine.model().cloned();
        let values = |id: ElementId, key: &str| model.as_ref().and_then(|m| m.property(id, key));
        let diagram = |key: &str| model.as_ref().and_then(|m| m.diagram_property(key));
        let sel = InspectorSelection {
            ids,
            kinds,
            values: &values,
        };
        let config = self.config_view();
        let kind = self.engine.kind();
        let icon = |key: &str| kind.and_then(|k| k.icon_scene(key));
        let shapes = ShapeCatalogue {
            shapes: self.cache.shapes(),
            icon: &icon,
        };
        self.inspector.show(
            ui,
            self.cache.schema(),
            &sel,
            &diagram,
            &config,
            &shapes,
            theme,
        )
    }

    fn palette_event(&mut self, event: PaletteEvent) {
        match event {
            PaletteEvent::Arm(id) => self.view.armed = Some(id),
            PaletteEvent::Disarm => self.view.armed = None,
            PaletteEvent::EdgeStyle(id) => {
                let _ = self.dispatch(CanvasAction::SetDefaultEdgeFromPalette(id));
            }
            PaletteEvent::PlaceAtCentre(item) => {
                self.view.armed = None;
                let _ = self.dispatch(self.place_action(item));
            }
        }
    }

    /// The action for "place this item now": next to the selected node (connected to it), else
    /// at the centre of the viewport.
    fn place_action(&self, item: String) -> CanvasAction {
        let node = match self.view.selection[..] {
            [only] => self
                .cache_element(only)
                .filter(|(class, _)| *class == ElementClass::Node),
            _ => None,
        };
        if let Some((_, rect)) = node {
            let from = self.view.selection[0];
            let at = Point::new(rect.x1 + NEXT_TO_GAP + rect.width() / 2.0, rect.center().y);
            return CanvasAction::ConnectToNew { from, item, at };
        }
        let (w, h) = self.view_size;
        let c = self.view.camera.screen_to_world(w / 2.0, h / 2.0);
        CanvasAction::AddFromPalette {
            item,
            at: c,
            parent: None,
        }
    }

    fn cache_element(&self, id: ElementId) -> Option<(ElementClass, kurbo::Rect)> {
        let rect = *self.engine.geometry().rects.get(&id)?;
        let e = self.engine.element(id)?;
        let class = if e.is_container {
            ElementClass::Container
        } else if e.ends.is_some() {
            ElementClass::Edge
        } else {
            ElementClass::Node
        };
        Some((class, rect))
    }
}

fn canvas_colors(theme: &Theme) -> CanvasColors {
    CanvasColors {
        bg: theme.canvas_bg(),
        grid_dot: theme.grid_dot(),
        selection: theme.selection(),
        handle_fill: theme.handle(),
        guide: theme.guide(),
        minimap_bg: theme.minimap_bg(),
        minimap_item: theme.text_secondary(),
        minimap_border: theme.border(),
    }
}

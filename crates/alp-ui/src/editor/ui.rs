//! The editor's frame: palette (left), canvas (centre), inspector (right).

use super::Editor;
use crate::inspector::{InspectorEdit, InspectorSelection, ShapeCatalogue};
use crate::palette::PaletteEvent;
use crate::theme::chrome::dock_frame;
use crate::theme::{Appearance, Theme, BODY_SIZE, RADIUS_POPUP, S3, S4, S5};
use alp_canvas::{CanvasAction, CanvasColors, CanvasSource, EguiMeasurer, ElementClass};
use alp_core::{ElementId, PropValue};
use alp_i18n::tr;
use kurbo::Point;
use std::sync::Arc;

/// Gap between a selected node and an item placed next to it by a palette double-click.
const NEXT_TO_GAP: f64 = 60.0;
/// Distance of the first canvas notice from the top of the canvas, in points.
const NOTICE_TOP: f32 = 12.0;
/// Gap between stacked canvas notices.
const NOTICE_GAP: f32 = 6.0;
/// Widest a canvas notice grows before its text wraps.
const NOTICE_MAX_WIDTH: f32 = 560.0;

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
        // While the type-switch dialog is open nothing else edits the document; Esc cancels
        // before the canvas can take it.
        let modal_open = self.pending_switch.is_some() || self.pending_foreign.is_some();
        if modal_open && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.cancel_type_switch();
            self.cancel_foreign();
        }
        // Refresh the cached palette and schema before the panels read them.
        self.cache.set_dark(theme.appearance.is_dark());
        self.cache.refresh(&self.engine);
        alp_canvas::set_hand_look(
            self.cache
                .config
                .as_ref()
                .is_some_and(|c| c.look() == "handDrawn"),
        );
        self.palette_panel.set_armed(self.view.armed.clone());

        let mut events = Vec::new();
        if self.show_palette {
            egui::Panel::left("alp_editor_palette")
                .frame(dock_frame(theme))
                .show_separator_line(true)
                .resizable(true)
                .default_size(252.0)
                .size_range(180.0..=380.0)
                .show(ui, |ui| {
                    let avail = ui.available_size();
                    let top_h = (avail.y - crate::badge::STRIP_H - 4.0).max(80.0);
                    ui.allocate_ui(egui::vec2(avail.x, top_h), |ui| {
                        if self.library_tabs(ui, theme) {
                            self.layer_list(ui, theme);
                            return;
                        }
                        let mut palette = self.cache.palette().clone();
                        let strict = match self.engine.tofu() {
                            Some(alp_core::tofu::TofuSidecar::V1(d)) if d.strict => self
                                .engine
                                .tofu_resolution()
                                .filter(|r| r.available)
                                .and_then(|r| alp_sync::catalogue_for(r.cloud.as_deref()?)),
                            _ => None,
                        };
                        if let Some(catalogue) = strict {
                            super::strict::filter(&mut palette, catalogue);
                        }
                        let kind = self.engine.kind().or_else(|| {
                            super::source::is_blank(&self.engine)
                                .then(super::source::starter_kind)
                                .flatten()
                        });
                        let icon = |item: &alp_core::PaletteItem| {
                            kind.and_then(|k| k.icon_scene(&item.icon_shape))
                        };
                        // Items of other types are drawn by their own type's icon builder.
                        let other_icon = |key: &str, item: &alp_core::PaletteItem| {
                            alp_sync::convert::kind_named(key)
                                .and_then(|k| k.icon_scene(&item.icon_shape))
                        };
                        events = self.palette_panel.show_with_others(
                            ui,
                            &palette,
                            if strict.is_some() {
                                &[]
                            } else {
                                self.cache.others()
                            },
                            theme,
                            &icon,
                            &other_icon,
                        );
                    });
                    ui.add_space(4.0);
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        crate::badge::make_in_india(ui, theme.appearance.is_dark());
                    });
                });
        }
        let mut edits: Vec<InspectorEdit> = Vec::new();
        if self.show_inspector {
            egui::Panel::right("alp_editor_inspector")
                .frame(dock_frame(theme))
                .show_separator_line(true)
                .resizable(true)
                .default_size(284.0)
                .size_range(240.0..=420.0)
                .show(ui, |ui| {
                    edits = self.inspector_ui(ui, theme);
                });
        }

        let mut actions: Vec<CanvasAction> = Vec::new();
        // Flush against the docks: no frame, the canvas paints its own floor.
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let canvas_rect = ui.available_rect_before_wrap();
                let avail = ui.available_size();
                self.view_size = (avail.x, avail.y);
                self.view.colors = Some(canvas_colors(theme));
                let marked = self.strict_marked();
                let src = self.cache.source(&self.engine, &*self.measurer);
                let controls = super::controls::Controls::new(
                    canvas_rect,
                    src.palette(),
                    self.view.armed_edge.is_some()
                        || self.engine.has_errors()
                        || self.last_error.is_some(),
                );
                actions = self.view.show_with_overlays(ui, &src, &controls.rects);
                Self::paint_strict_marks(&self.view, marked, ui, theme, canvas_rect, &src);
                if !modal_open {
                    events.extend(controls.show(ui, theme, &mut self.view));
                }
                // Notices float over the canvas and take no layout space.
                let mut top = canvas_rect.top() + NOTICE_TOP;
                if self.engine.has_errors() && !super::source::is_blank(&self.engine) {
                    top += paint_notice(
                        ui,
                        theme,
                        canvas_rect.center().x,
                        top,
                        &tr("editor-notice-code-errors"),
                    ) + NOTICE_GAP;
                }
                if let Some(e) = &self.last_error {
                    paint_notice(ui, theme, canvas_rect.center().x, top, e);
                }
            });

        if modal_open {
            events.clear();
            actions.clear();
            edits.clear();
        }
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
        self.type_switch_dialog(ui, theme);
        self.foreign_dialog(ui, theme);
    }

    fn library_tabs(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let tabs = [
            (false, tr("library-shapes"), true),
            (true, tr("library-layers"), true),
        ];
        if let Some(layers) = crate::theme::chrome::dock_tabs(ui, theme, self.layers_open, tabs) {
            self.layers_open = layers;
        }
        self.layers_open
    }

    fn layer_list(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let elements = self.engine.elements();
        egui::ScrollArea::vertical()
            .id_salt("layers")
            .auto_shrink([false, false])
            .show_rows(ui, 24.0, elements.len(), |ui, rows| {
                for el in &elements[rows] {
                    let label = if el.label.trim().is_empty() {
                        &el.layout_key
                    } else {
                        &el.label
                    };
                    let row = egui::Button::new(
                        egui::RichText::new(label.lines().next().unwrap_or_default())
                            .color(theme.text_primary()),
                    )
                    .selected(self.view.selection.contains(&el.id))
                    .frame(false)
                    .truncate();
                    if ui
                        .add_sized([ui.available_width(), 24.0], row)
                        .on_hover_text(&el.layout_key)
                        .clicked()
                    {
                        self.view.set_selection(vec![el.id]);
                        self.view.focus_element(el.id);
                    }
                }
            });
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, theme: &Theme) -> Vec<InspectorEdit> {
        let revision = self.engine.revision();
        let selected = match self.selection() {
            [id] => Some(*id),
            _ => None,
        };
        let store = self.store_layout_in_file();
        let available = match self.tofu_inspector_cache {
            Some((rev, id, setting, available))
                if (rev, id, setting) == (revision, selected, store) =>
            {
                available
            }
            _ => {
                let resolution = self.engine.tofu_resolution().filter(|r| r.available);
                let data = match self.engine.tofu() {
                    Some(alp_core::tofu::TofuSidecar::V1(d)) => Some(d.as_ref()),
                    _ => None,
                };
                let form = |key| {
                    resolution
                        .as_ref()
                        .filter(|_| store)
                        .and_then(|r| alp_sync::tofu_form::form(r, data, key))
                };
                let element = selected
                    .and_then(|id| self.engine.element(id))
                    .and_then(|e| form(Some(&e.layout_key)));
                self.inspector.set_tofu_forms(form(None), element);
                let available = resolution.is_some();
                self.tofu_inspector_cache = Some((revision, selected, store, available));
                available
            }
        };
        if available && !store {
            ui.label(tr("inspector-tofu-storage-warning"));
            if ui.button(tr("inspector-tofu-enable-storage")).clicked() {
                self.set_store_layout_in_file(true);
            }
        }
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
        // `style.*` fields are canvas-only: they live in the layout block, not in the model.
        let engine = &self.engine;
        let values = |id: ElementId, key: &str| match key.strip_prefix("style.") {
            Some(prop) => engine.style_of(id, prop).map(|v| match v.parse::<i64>() {
                Ok(n) if prop == "width" => PropValue::Int(n),
                _ => PropValue::Str(v.to_owned()),
            }),
            None => model.as_ref().and_then(|m| m.property(id, key)),
        };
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
            PaletteEvent::Arm(id) => {
                self.view.arm_edge(None);
                self.view.armed = Some(id);
            }
            PaletteEvent::Disarm => self.view.armed = None,
            PaletteEvent::EdgeStyle(id) => {
                let was_armed = self.view.armed_edge.as_ref().is_some_and(|e| e.item == id);
                if self
                    .dispatch(CanvasAction::SetDefaultEdgeFromPalette(id.clone()))
                    .is_ok()
                {
                    if was_armed {
                        self.view.arm_edge(None);
                    } else if let Some(edge) = self.armed_edge_spec(&id) {
                        self.view.arm_edge(Some(edge));
                    }
                }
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

pub(super) fn canvas_colors(theme: &Theme) -> CanvasColors {
    CanvasColors {
        bg: theme.canvas_bg(),
        grid_dot: theme.grid_dot(),
        accent: theme.canvas_select(),
        selection_fill: theme.canvas_select_fill(),
        handle_fill: theme.handle(),
        guide: theme.guide(),
        minimap_bg: theme.minimap_bg(),
        minimap_item: theme.text_secondary().gamma_multiply(0.6),
        minimap_border: theme.border(),
        motif: theme.motif_stroke(),
        hint_text: theme.text_secondary(),
        hues: std::array::from_fn(|i| theme.hue(i)),
    }
}

/// A floating notice (card background, 1 px border, 8 pt radius, popup shadow, error disc)
/// painted over the canvas, centred on `cx` with its top at `top`. Painted only, so it takes no
/// layout space and never intercepts the pointer. Returns its height.
fn paint_notice(ui: &egui::Ui, theme: &Theme, cx: f32, top: f32, text: &str) -> f32 {
    let pad = egui::vec2(S5, S3);
    let icon = 14.0;
    let max_text =
        (ui.max_rect().width() - 2.0 * (pad.x + S4) - icon - S3).clamp(80.0, NOTICE_MAX_WIDTH);
    let galley = ui.painter().layout(
        text.to_owned(),
        egui::FontId::proportional(BODY_SIZE),
        theme.text_primary(),
        max_text,
    );
    let size = egui::vec2(
        pad.x * 2.0 + icon + S3 + galley.size().x,
        pad.y * 2.0 + galley.size().y.max(icon),
    );
    let pill = egui::Rect::from_min_size(egui::pos2(cx - size.x / 2.0, top), size);
    let painter = ui.painter();
    let radius = egui::CornerRadius::same(RADIUS_POPUP);
    painter.add(theme.popup_shadow().as_shape(pill, radius));
    painter.rect_filled(pill, radius, theme.card_bg());
    painter.rect_stroke(
        pill,
        radius,
        egui::Stroke::new(1.0, theme.border()),
        egui::StrokeKind::Inside,
    );
    // Error glyph: a red disc with an exclamation mark.
    let c = egui::pos2(pill.left() + pad.x + icon / 2.0, pill.center().y);
    painter.circle_filled(c, icon / 2.0, theme.error());
    painter.line_segment(
        [c + egui::vec2(0.0, -3.5), c + egui::vec2(0.0, 1.0)],
        egui::Stroke::new(1.6, theme.card_bg()),
    );
    painter.circle_filled(c + egui::vec2(0.0, 3.6), 1.0, theme.card_bg());
    let text_pos = egui::pos2(
        pill.left() + pad.x + icon + S3,
        pill.center().y - galley.size().y / 2.0,
    );
    painter.galley(text_pos, galley, theme.text_primary());
    size.y
}

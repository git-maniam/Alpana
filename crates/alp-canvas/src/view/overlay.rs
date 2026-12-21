//! Widgets drawn over the canvas: the in-place label editor (§8.8), the quick-add popover (§8.5),
//! palette drops (§7.4) and the right-click menu (§8.10).

use super::draw::label_anchor;
use super::{to_egui, CanvasView, Drag, DropHint};
use crate::quickadd;
use crate::source::{CanvasAction, CanvasSource, ElementClass, PaletteDragPayload};
use alp_core::{is_draft_edge_id, ElementId, PaletteAction};
use egui::{Key, Modifiers, Pos2};
use kurbo::{Point, Vec2};
use std::collections::HashSet;

/// Consume a Return press without Shift or Alt. (`consume_key` ignores extra Shift, which would
/// swallow Shift+Return, the line-break key.)
fn take_plain_enter(ui: &egui::Ui) -> bool {
    ui.input_mut(|i| {
        let at = i.events.iter().position(|e| {
            matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. }
                if !modifiers.shift && !modifiers.alt)
        });
        at.map(|p| i.events.remove(p)).is_some()
    })
}

const EDIT_ID: &str = "alp-label-edit";

impl CanvasView {
    fn world_of(&self, p: Pos2, rect: egui::Rect) -> Point {
        self.camera
            .screen_to_world(p.x - rect.min.x, p.y - rect.min.y)
    }

    // --- in-place label editing -----------------------------------------------------------

    /// Close the editor, emitting `EditLabel` when `commit` is set and the text changed.
    fn finish_edit(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        src: &dyn CanvasSource,
        commit: bool,
        out: &mut Vec<CanvasAction>,
    ) {
        let text = std::mem::take(&mut self.edit_buf);
        if let Some(id) = self.editing_label.take() {
            let changed = self.el(src, id).is_some_and(|e| e.label != text);
            if commit && changed && src.editable() {
                out.push(CanvasAction::EditLabel { id, text });
            }
        }
        self.edit_seen = None;
        self.edit_age = 0;
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(EDIT_ID)));
        resp.request_focus();
    }

    pub(super) fn edit_overlay(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        let Some(id) = self.editing_label else {
            self.edit_seen = None;
            return;
        };
        let Some(el) = self.el(src, id) else {
            self.editing_label = None;
            self.edit_seen = None;
            return;
        };
        if !src.editable() {
            self.editing_label = None;
            self.edit_seen = None;
            return;
        }
        let ctx = ui.ctx().clone();
        if self.edit_seen != Some(id) {
            self.edit_buf = el.label.clone();
            self.edit_seen = Some(id);
            self.edit_select_all = true;
            self.edit_age = 0;
        }
        let cancel = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let commit = take_plain_enter(ui);
        if cancel || commit {
            self.finish_edit(&ctx, resp, src, commit, out);
            return;
        }

        let zoom = self.camera.zoom;
        let (centre, size) = if el.kind == ElementClass::Edge {
            (
                label_anchor(src.route(id), el.rect),
                egui::vec2(140.0, 28.0),
            )
        } else {
            (
                el.rect.center(),
                egui::vec2(
                    (el.rect.width() * zoom) as f32,
                    (el.rect.height() * zoom) as f32,
                ),
            )
        };
        let size = egui::vec2(size.x.clamp(120.0, 600.0), size.y.clamp(28.0, 400.0));
        let at = to_egui(centre, &self.camera, rect.min) - size / 2.0;

        let edit_id = egui::Id::unique(EDIT_ID);
        if self.edit_age == 1 {
            // The editor has focus from its second frame on; set the selection then.
            let mut state = egui::text_edit::TextEditState::load(&ctx, edit_id).unwrap_or_default();
            let range = if self.edit_select_all {
                egui::text_selection::CCursorRange::select_all_str(&self.edit_buf)
            } else {
                egui::text_selection::CCursorRange::one(egui::text::CCursor::new(
                    self.edit_buf.chars().count(),
                ))
            };
            state.cursor.set_char_range(Some(range));
            state.store(&ctx, edit_id);
        }
        let mut buf = std::mem::take(&mut self.edit_buf);
        let area = egui::Area::new(egui::Id::unique("alp-label-area"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(&ctx, |ui| {
                let r = ui.add(
                    egui::TextEdit::multiline(&mut buf)
                        .id(edit_id)
                        .desired_width(size.x)
                        .desired_rows(1)
                        .hint_text("Label")
                        .align(egui::Align2::CENTER_CENTER)
                        // Plain Return commits (consumed above); Shift+Return is a line break.
                        .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                );
                crate::name_widget(ui.ctx(), edit_id, &alp_i18n::tr("canvas-a11y-label-editor"));
                r
            });
        self.edit_buf = buf;
        if self.edit_age == 0 {
            ctx.memory_mut(|m| m.request_focus(edit_id));
        }
        let age = self.edit_age;
        self.edit_age = age.saturating_add(1);
        let area_rect = area.response.rect;
        let pressed_outside = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area_rect.contains(p))
        });
        if pressed_outside || (age >= 2 && area.inner.lost_focus()) {
            self.finish_edit(&ctx, resp, src, true, out);
        }
    }

    // --- quick-add popover ------------------------------------------------------------------

    pub(super) fn quick_add_overlay(
        &mut self,
        ui: &mut egui::Ui,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        let Some(mut q) = self.quick_add.take() else {
            return;
        };
        if !src.editable() || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return;
        }
        let ctx = ui.ctx().clone();
        let limit = if q.query.trim().is_empty() {
            quickadd::COMMON_COUNT
        } else {
            8
        };
        let items: Vec<(String, String)> = quickadd::search_items(src.palette(), &q.query, limit)
            .into_iter()
            .map(|i| (i.id.clone(), i.name.clone()))
            .collect();
        let mut chosen: Option<String> = None;
        let search_id = egui::Id::unique("alp-quick-add-search");
        let area = egui::Area::new(egui::Id::unique("alp-quick-add"))
            .order(egui::Order::Foreground)
            .fixed_pos(q.pos)
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut q.query)
                            .id(search_id)
                            .hint_text("Search shapes")
                            .desired_width(180.0),
                    );
                    crate::name_widget(
                        ui.ctx(),
                        search_id,
                        &alp_i18n::tr("canvas-a11y-shape-search"),
                    );
                    if q.fresh {
                        search.request_focus();
                    }
                    let enter = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.separator();
                    for (id, name) in &items {
                        if ui.button(name).clicked() {
                            chosen = Some(id.clone());
                        }
                    }
                    if enter {
                        chosen = items.first().map(|(id, _)| id.clone());
                    }
                });
            });
        if let Some(item) = chosen {
            self.last_item = Some(item.clone());
            out.push(CanvasAction::ConnectToNew {
                from: q.from,
                item,
                at: q.at,
            });
            return;
        }
        let rect = area.response.rect;
        let outside = !q.fresh
            && ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
            });
        if outside {
            return;
        }
        q.fresh = false;
        self.quick_add = Some(q);
    }

    // --- palette drag and drop ------------------------------------------------------------

    fn drop_hint_at(&self, src: &dyn CanvasSource, w: Point) -> Option<DropHint> {
        let edge = self
            .hit_at(src, w)
            .and_then(|id| self.el(src, id))
            .filter(|e| e.kind == ElementClass::Edge);
        match edge {
            Some(e) => Some(DropHint::Edge(e.id)),
            None => self
                .container_at(src, w, &HashSet::new())
                .map(DropHint::Container),
        }
    }

    fn is_edge_style(src: &dyn CanvasSource, item: &str) -> bool {
        src.palette()
            .sections
            .iter()
            .flat_map(|s| s.items.iter())
            .any(|i| i.id == item && matches!(i.action, PaletteAction::EdgeStyle { .. }))
    }

    pub(super) fn palette_drop(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        self.drop_hint = None;
        let editable = src.editable();

        // An armed edge style is not placed: it becomes the default for new connections.
        if let Some(a) = self.armed.clone() {
            if Self::is_edge_style(src, &a) {
                self.armed = None;
                if editable {
                    out.push(CanvasAction::SetDefaultEdgeFromPalette(a));
                }
            }
        }

        let pointer = ui.input(|i| i.pointer.latest_pos());
        if editable && resp.dnd_hover_payload::<PaletteDragPayload>().is_some() {
            if let Some(p) = pointer {
                self.drop_hint = self.drop_hint_at(src, self.world_of(p, rect));
            }
        }
        let Some(payload) = resp.dnd_release_payload::<PaletteDragPayload>() else {
            return;
        };
        if !editable {
            return;
        }
        let item = payload.0.clone();
        if Self::is_edge_style(src, &item) {
            out.push(CanvasAction::SetDefaultEdgeFromPalette(item));
            return;
        }
        let Some(p) = pointer else { return };
        let mods = ui.input(|i| i.modifiers);
        let w = self.world_of(p, rect);
        let at = self.snap_point(w, mods);
        self.last_item = Some(item.clone());
        out.push(match self.drop_hint_at(src, w) {
            Some(DropHint::Edge(edge)) => CanvasAction::InsertInEdge { item, edge },
            Some(DropHint::Container(c)) => CanvasAction::AddFromPalette {
                item,
                at,
                parent: Some(c),
            },
            None => CanvasAction::AddFromPalette {
                item,
                at,
                parent: None,
            },
        });
    }

    // --- drop indicator ---------------------------------------------------------------------

    /// Ask the source where the thing being dragged would land (structured kinds): a moved
    /// element, a palette item held over the canvas or a connector being drawn.
    pub(super) fn update_drop_line(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        rect: egui::Rect,
        src: &dyn CanvasSource,
    ) {
        self.drop_line = None;
        if !src.editable() {
            return;
        }
        if let Drag::Row {
            owner, group, cur, ..
        } = &self.drag
        {
            self.drop_line = super::row_gap(&src.member_rows(*owner), *group, *cur).map(|g| g.1);
            return;
        }
        let moving = match &self.drag {
            Drag::Move {
                roots,
                duplicate: false,
                ..
            } => roots.first().map(|id| Some(*id)),
            Drag::Connect { .. } => Some(None),
            Drag::None => resp
                .dnd_hover_payload::<PaletteDragPayload>()
                .filter(|p| !Self::is_edge_style(src, &p.0))
                .map(|_| None),
            _ => None,
        };
        let (Some(moving), Some(p)) = (moving, ui.input(|i| i.pointer.latest_pos())) else {
            return;
        };
        self.drop_line = src.drop_indicator(moving, self.world_of(p, rect));
    }

    /// Floating HUD indicator shown when an edge style is armed for freehand/snap drawing (CR-002).
    pub(super) fn edge_draw_banner(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(edge) = self.armed_edge.as_ref() else {
            return;
        };
        let label = if edge.dangling {
            alp_i18n::tr_args("canvas-edge-draw-banner", &[("name", &edge.label)])
        } else {
            alp_i18n::tr_args("canvas-branch-draw-banner", &[("name", &edge.label)])
        };
        let mut exit = false;
        let v = ui.visuals();
        egui::Area::new(egui::Id::unique("alp-edge-draw-banner"))
            .fixed_pos(egui::pos2(rect.center().x, rect.top() + 12.0))
            .pivot(egui::Align2::CENTER_TOP)
            .interactable(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(v.window_fill.gamma_multiply(0.95))
                    .stroke(egui::Stroke::new(1.0, v.selection.stroke.color))
                    .corner_radius(999.0)
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(dot.center(), 3.5, v.selection.stroke.color);
                            ui.label(egui::RichText::new(label).small().color(v.text_color()));
                            if ui.small_button("Done").clicked() {
                                exit = true;
                            }
                        });
                    });
            });
        if exit {
            self.armed_edge = None;
        }
    }

    // --- context menu -----------------------------------------------------------------------

    pub(super) fn context_menu(
        &mut self,
        resp: &egui::Response,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        if resp.secondary_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let w = self.world_of(p, rect);
                let target = self.hit_at(src, w);
                self.ctx_target = target;
                self.ctx_pos = w;
                if let Some(t) = target {
                    if !self.selection.contains(&t) {
                        self.selection = vec![t];
                    }
                }
            }
        }
        let editable = src.editable();
        let (target, at) = (self.ctx_target, self.ctx_pos);
        let this = &*self;
        let mut edit: Option<ElementId> = None;
        let mut fit = false;
        let mut deleted: Vec<ElementId> = Vec::new();
        resp.context_menu(|ui| {
            let button = |ui: &mut egui::Ui, on: bool, text: &str| {
                ui.add_enabled(on, egui::Button::new(text)).clicked()
            };
            if let Some(t) = target {
                if is_draft_edge_id(t) {
                    if let Some(d) = this.draft_edge(src, t) {
                        if button(ui, editable && d.points.len() > 2, "Reset Edge Route") {
                            let straight = vec![d.points[0], d.points[d.points.len() - 1]];
                            out.push(CanvasAction::UpdateDraftEdge {
                                id: t,
                                from: d.from,
                                to: d.to,
                                points: straight,
                            });
                            ui.close();
                        }
                    }
                    if button(ui, editable, "Delete") {
                        deleted = vec![t];
                        out.push(CanvasAction::Delete(vec![t]));
                        ui.close();
                    }
                } else {
                    let dup_ids = this.duplicable_selection(src);
                    let del_ids: Vec<ElementId> = this
                        .selection
                        .iter()
                        .copied()
                        .filter(|id| this.el(src, *id).is_some_and(|e| !e.locked))
                        .collect();
                    let is_bent_edge = this
                        .el(src, t)
                        .is_some_and(|e| e.kind == ElementClass::Edge)
                        && src.route(t).is_some_and(|r| r.len() > 2);
                    if button(ui, editable, "Edit Label") {
                        edit = Some(t);
                        ui.close();
                    }
                    if is_bent_edge && button(ui, editable, "Reset Edge Route") {
                        out.push(CanvasAction::SetEdgeRoute {
                            edge: t,
                            route: Vec::new(),
                        });
                        ui.close();
                    }
                    if button(ui, editable && !dup_ids.is_empty(), "Duplicate") {
                        out.push(CanvasAction::Duplicate {
                            ids: dup_ids.clone(),
                            offset: Vec2::new(20.0, 20.0),
                        });
                        ui.close();
                    }
                    if button(ui, editable && !del_ids.is_empty(), "Delete") {
                        deleted = del_ids.clone();
                        out.push(CanvasAction::Delete(del_ids));
                        ui.close();
                    }
                    if button(ui, true, "Reveal in Code") {
                        out.push(CanvasAction::RevealInCode(t));
                        ui.close();
                    }
                }
            } else {
                let items = quickadd::common_items(src.palette(), 3);
                for item in items {
                    if button(ui, editable, &format!("Add {} here", item.name)) {
                        out.push(CanvasAction::AddFromPalette {
                            item: item.id.clone(),
                            at,
                            parent: this.container_at(src, at, &HashSet::new()),
                        });
                        ui.close();
                    }
                }
            }
            ui.separator();
            if button(ui, true, "Zoom to Fit") {
                fit = true;
                ui.close();
            }
        });
        self.selection.retain(|s| !deleted.contains(s));
        if fit {
            self.request_fit_all();
        }
        if let Some(t) = edit {
            self.selection = vec![t];
            self.start_edit(t);
        }
    }
}

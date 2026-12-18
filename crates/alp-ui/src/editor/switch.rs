//! The type-switch flow (ADR-0013, spec §5.5 and §7.4). Using a shape from "Other Shapes"
//! (drop, click-to-place, double-click, edge style) asks whether to change the diagram type.
//! On confirmation the engine's type-switch command replaces the header (old body kept as `%%`
//! comments) and the shape is added through the new type's own insertion path, both in one undo
//! step. A blank or header-only document switches without asking.
//!
//! Nothing here names a diagram type: everything goes through the registry.

use super::{Editor, EditorError};
use crate::palette::split_foreign_item_id;
use crate::theme::chrome::{primary_button, secondary_button};
use crate::theme::{font, Role, Theme, S3, S5};
use alp_canvas::CanvasAction;
use alp_core::{DiagramKind, ModelCommand, PaletteAction};
use alp_sync::{convert, ChangeReport, EngineError};
use kurbo::Point;

/// UI strings of the type-switch dialog (`editor.ftl`). Type names are never translated.
pub mod strings {
    use alp_i18n::{tr, tr_args};

    /// Dialog title.
    #[must_use]
    pub fn title() -> String {
        tr("editor-switch-title")
    }

    /// The button that switches.
    #[must_use]
    pub fn confirm() -> String {
        tr("editor-switch-confirm")
    }

    /// The button that leaves everything as it is (the default).
    #[must_use]
    pub fn cancel() -> String {
        tr("editor-switch-cancel")
    }

    /// The dialog's message for a switch from type `from` to type `to`.
    #[must_use]
    pub fn message(from: Option<&str>, to: &str) -> String {
        let current = match from {
            Some(f) => tr_args("editor-switch-from", &[("from", f)]),
            None => tr("editor-switch-from-none"),
        };
        tr_args(
            "editor-switch-message",
            &[("current", &current), ("to", to)],
        )
    }
}

/// A type switch waiting for the user's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingTypeSwitch {
    /// Display name of the document's type, if it has one.
    pub from: Option<&'static str>,
    /// Id of the type to switch to.
    pub to_id: &'static str,
    /// Display name of the type to switch to.
    pub to: &'static str,
    /// The item of the new type to add (its plain palette id).
    pub item: String,
    /// Where to add it; `None` for an edge style (it becomes the default connection).
    pub at: Option<Point>,
    focus_requested: bool,
}

impl PendingTypeSwitch {
    /// The dialog's message.
    #[must_use]
    pub fn message(&self) -> String {
        strings::message(self.from, self.to)
    }
}

/// A foreign shape waiting for the user's answer (ADR-0028).
#[derive(Debug, Clone, PartialEq)]
pub struct PendingForeign {
    /// Id of the kind the shape comes from.
    pub kind_id: &'static str,
    /// Display name of that kind.
    pub kind: &'static str,
    /// The palette item (its plain id in that kind).
    pub item: String,
    /// Display name of the shape ("Actor").
    pub shape: String,
    /// Where to put it.
    pub at: Point,
    /// A shape to connect it to, when the drop came from a connector's "add and connect".
    pub connect_from: Option<alp_core::ElementId>,
    focus_requested: bool,
}

impl PendingForeign {
    /// The dialog's message.
    #[must_use]
    pub fn message(&self) -> String {
        foreign_strings::message(&self.shape)
    }
}

/// UI strings of the foreign-shape dialog (`editor.ftl`). Kind and shape names are never
/// translated.
pub mod foreign_strings {
    use alp_i18n::{tr, tr_args};

    /// Dialog title.
    #[must_use]
    pub fn title() -> String {
        tr("editor-foreign-title")
    }

    /// The question for a shape called `shape`.
    #[must_use]
    pub fn message(shape: &str) -> String {
        tr_args("editor-foreign-message", &[("shape", shape)])
    }

    /// The Yes button.
    #[must_use]
    pub fn yes() -> String {
        tr("editor-foreign-yes")
    }

    /// The No button (the default).
    #[must_use]
    pub fn no() -> String {
        tr("editor-foreign-no")
    }

    /// Why a document without Python cannot take a shape of another type.
    #[must_use]
    pub fn refused(host: &str, shape: &str) -> String {
        tr_args(
            "editor-foreign-refused",
            &[("host", host), ("shape", shape)],
        )
    }
}

/// Where [`Editor::route_foreign`] sent an action.
pub(super) enum Routed {
    /// An action on the current type's items (an id of the current type is made plain).
    Own(CanvasAction),
    /// The action was about another type: handled (asked, switched or refused).
    Done(Result<ChangeReport, EditorError>),
}

/// `action` with its palette item replaced by `item`.
fn with_item(action: CanvasAction, item: String) -> CanvasAction {
    match action {
        CanvasAction::AddFromPalette { at, parent, .. } => {
            CanvasAction::AddFromPalette { item, at, parent }
        }
        CanvasAction::ConnectToNew { from, at, .. } => {
            CanvasAction::ConnectToNew { from, item, at }
        }
        CanvasAction::InsertInEdge { edge, .. } => CanvasAction::InsertInEdge { item, edge },
        CanvasAction::SetDefaultEdgeFromPalette(_) => CanvasAction::SetDefaultEdgeFromPalette(item),
        other => other,
    }
}

impl Editor {
    /// The type switch waiting for confirmation, if any.
    pub fn pending_type_switch(&self) -> Option<&PendingTypeSwitch> {
        self.pending_switch.as_ref()
    }

    /// Answer "Change type" to the pending switch: one undo step that changes the type and adds
    /// the shape. `NothingToDo` when nothing is pending.
    pub fn confirm_type_switch(&mut self) -> Result<ChangeReport, EditorError> {
        let p = self.pending_switch.take().ok_or(EditorError::NothingToDo)?;
        let result = self.switch_now(&p);
        if let Err(e) = &result {
            self.last_error = Some(e.to_string());
        }
        result
    }

    /// Answer "Cancel": nothing changes.
    pub fn cancel_type_switch(&mut self) {
        self.pending_switch = None;
    }

    /// The foreign shape waiting for confirmation, if any.
    pub fn pending_foreign(&self) -> Option<&PendingForeign> {
        self.pending_foreign.as_ref()
    }

    /// Answer "Yes": the shape is added to the canvas, the Mermaid stays as it is. `NothingToDo`
    /// when nothing is pending.
    pub fn confirm_foreign(&mut self) -> Result<ChangeReport, EditorError> {
        let p = self
            .pending_foreign
            .take()
            .ok_or(EditorError::NothingToDo)?;
        let (w, h) = super::source::FOREIGN_SIZE;
        let rect = kurbo::Rect::new(
            p.at.x - w / 2.0,
            p.at.y - h / 2.0,
            p.at.x + w / 2.0,
            p.at.y + h / 2.0,
        );
        let result = self
            .engine
            .add_foreign(p.kind_id, &p.item, "", rect)
            .map_err(|_| EditorError::UnknownItem(p.item.clone()))
            .map(|id| {
                if let Some(from) = p.connect_from {
                    self.engine
                        .add_foreign_link(from, id, None, &self.default_edge);
                }
                self.view.set_selection(vec![id]);
                self.view.editing_label = Some(id);
                ChangeReport {
                    geometry_changed: true,
                    ..ChangeReport::default()
                }
            });
        if let Err(e) = &result {
            self.last_error = Some(e.to_string());
        }
        result
    }

    /// Answer "No": nothing changes.
    pub fn cancel_foreign(&mut self) {
        self.pending_foreign = None;
    }

    /// The modal question about a pending foreign shape. No has the focus; Esc and a click
    /// outside answer No.
    pub(super) fn foreign_dialog(&mut self, ui: &egui::Ui, theme: &Theme) {
        let Some(pending) = self.pending_foreign.as_mut() else {
            return;
        };
        let focus_no = !std::mem::replace(&mut pending.focus_requested, true);
        let message = pending.message();
        let mut answer: Option<bool> = None;
        let modal = egui::Modal::new(egui::Id::unique("alp_foreign_shape")).show(ui.ctx(), |ui| {
            ui.set_max_width(420.0);
            ui.label(
                egui::RichText::new(foreign_strings::title())
                    .font(font(ui.ctx(), Role::Title))
                    .color(theme.text_primary()),
            );
            ui.add_space(S3);
            ui.label(egui::RichText::new(message).color(theme.text_primary()));
            ui.add_space(S5);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, theme, &foreign_strings::yes()).clicked() {
                    answer = Some(true);
                }
                let no = secondary_button(ui, theme, &foreign_strings::no());
                if focus_no {
                    no.request_focus();
                }
                if no.clicked() {
                    answer = Some(false);
                }
            });
        });
        if answer.is_none() && modal.should_close() {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                let _ = self.confirm_foreign();
            }
            Some(false) => self.cancel_foreign(),
            None => {}
        }
    }

    /// The type of the document, or the starter type of a blank one.
    fn current_kind(&self) -> Option<&'static dyn DiagramKind> {
        self.engine.kind().or_else(|| {
            super::source::is_blank(&self.engine)
                .then(super::source::starter_kind)
                .flatten()
        })
    }

    /// Send an action that names an item of another type to the type-switch flow.
    pub(super) fn route_foreign(&mut self, action: CanvasAction) -> Routed {
        let item = match &action {
            CanvasAction::AddFromPalette { item, .. }
            | CanvasAction::ConnectToNew { item, .. }
            | CanvasAction::InsertInEdge { item, .. }
            | CanvasAction::SetDefaultEdgeFromPalette(item) => item,
            _ => return Routed::Own(action),
        };
        let Some((key, plain)) = split_foreign_item_id(item) else {
            return Routed::Own(action);
        };
        let (key, plain, full) = (key.to_owned(), plain.to_owned(), item.clone());
        let current = self.current_kind();
        if current.is_some_and(|k| k.id().as_str() == key) {
            return Routed::Own(with_item(action, plain));
        }
        // The canvas must not offer this item again on a plain double-click.
        self.view.forget_last_item();
        self.view.armed = None;
        self.view.arm_edge(None);
        let Some(target) = convert::kind_named(&key) else {
            return Routed::Done(Err(EditorError::UnknownItem(full)));
        };
        let known = target
            .palette()
            .sections
            .iter()
            .flat_map(|s| &s.items)
            .any(|i| i.id == plain);
        if !known {
            return Routed::Done(Err(EditorError::UnknownItem(full)));
        }
        let blank = super::source::is_blank(&self.engine);
        if !blank && self.engine.has_errors() {
            return Routed::Done(Err(EngineError::ReadOnly.into()));
        }
        // A shape (not an edge style) dropped on a document that has content: it stays on the
        // canvas next to the Mermaid when the host has Python, and is refused when it has none
        // (ADR-0028). A blank or header-only document still just becomes the other type.
        let shape_name = target
            .palette()
            .sections
            .iter()
            .flat_map(|s| &s.items)
            .find(|i| i.id == plain && matches!(i.action, PaletteAction::AddElement { .. }))
            .map(|i| i.name.clone());
        if let (Some(shape), false) = (
            shape_name,
            blank || convert::is_header_only(self.engine.body()),
        ) {
            let place = match &action {
                CanvasAction::AddFromPalette { at, .. } => Some((*at, None)),
                CanvasAction::ConnectToNew { at, from, .. } => Some((*at, Some(*from))),
                _ => None,
            };
            if let Some((at, connect_from)) = place {
                if !current.is_some_and(|k| k.python_target().is_available()) {
                    let host_name = current.map_or("this", |k| k.display_name());
                    return Routed::Done(Err(EditorError::ForeignRefused(
                        foreign_strings::refused(host_name, &shape),
                    )));
                }
                self.pending_foreign = Some(PendingForeign {
                    kind_id: target.id().as_str(),
                    kind: target.display_name(),
                    item: plain,
                    shape,
                    at,
                    connect_from,
                    focus_requested: false,
                });
                return Routed::Done(Ok(ChangeReport::default()));
            }
        }
        let at = match &action {
            CanvasAction::AddFromPalette { at, .. } | CanvasAction::ConnectToNew { at, .. } => {
                Some(*at)
            }
            CanvasAction::InsertInEdge { edge, .. } => self
                .engine
                .geometry()
                .routes
                .get(edge)
                .and_then(|r| super::actions::route_midpoint(r)),
            _ => None,
        };
        let pending = PendingTypeSwitch {
            from: (!blank)
                .then(|| current.map(|k| k.display_name()))
                .flatten(),
            to_id: target.id().as_str(),
            to: target.display_name(),
            item: plain,
            at,
            focus_requested: false,
        };
        if blank || convert::is_header_only(self.engine.body()) {
            return Routed::Done(self.switch_now(&pending));
        }
        self.pending_switch = Some(pending);
        Routed::Done(Ok(ChangeReport::default()))
    }

    /// Change the type and add the item, as one undo step.
    fn switch_now(&mut self, p: &PendingTypeSwitch) -> Result<ChangeReport, EditorError> {
        let target = convert::kind_named(p.to_id).ok_or(EngineError::UnknownKind)?;
        let group = Some(self.next_group());
        let report = self.engine.change_kind(target, group)?;
        self.view.selection.clear();
        self.view.editing_label = None;
        self.view.armed = None;
        self.palette_panel.set_armed(None);
        self.default_edge.clear();
        self.default_relation = None;
        self.palette_panel.set_edge_style(None);
        self.after_change(&report, false);
        match self.palette_item(&p.item)?.action {
            PaletteAction::EdgeStyle { props } => {
                self.default_edge = props;
                self.palette_panel.set_edge_style(Some(p.item.clone()));
                Ok(report)
            }
            PaletteAction::AddElement { kind, props } => {
                let cmd = ModelCommand::AddElement {
                    kind,
                    id_hint: None,
                    props,
                    parent: None,
                };
                match self.run(cmd, p.at, group) {
                    Ok(mut r) => {
                        r.body_changed = true;
                        r.removed.extend(report.removed);
                        self.open_label_editor(&r);
                        Ok(r)
                    }
                    Err(e) => Err(self.abandon(e)),
                }
            }
        }
    }

    /// The modal confirmation of a pending switch. Cancel has the focus; Esc and a click outside
    /// cancel.
    pub(super) fn type_switch_dialog(&mut self, ui: &egui::Ui, theme: &Theme) {
        let Some(pending) = self.pending_switch.as_mut() else {
            return;
        };
        let focus_cancel = !std::mem::replace(&mut pending.focus_requested, true);
        let message = pending.message();
        let mut answer: Option<bool> = None;
        let modal = egui::Modal::new(egui::Id::unique("alp_type_switch")).show(ui.ctx(), |ui| {
            ui.set_max_width(380.0);
            ui.label(
                egui::RichText::new(strings::title())
                    .font(font(ui.ctx(), Role::Title))
                    .color(theme.text_primary()),
            );
            ui.add_space(S3);
            ui.label(egui::RichText::new(message).color(theme.text_primary()));
            ui.add_space(S5);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, theme, &strings::confirm()).clicked() {
                    answer = Some(true);
                }
                let cancel = secondary_button(ui, theme, &strings::cancel());
                if focus_cancel {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    answer = Some(false);
                }
            });
        });
        if answer.is_none() && modal.should_close() {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                let _ = self.confirm_type_switch();
            }
            Some(false) => self.cancel_type_switch(),
            None => {}
        }
    }
}

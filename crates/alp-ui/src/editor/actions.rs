//! Turning [`CanvasAction`]s into model and layout commands on the engine.

use super::{Editor, EditorError};
use alp_canvas::CanvasAction;
use alp_core::{
    DiagramModel, ElementId, ElementKind, InspectorSchema, ModelCommand, PaletteAction,
    PaletteItem, PropKey, PropValue,
};
use alp_sync::{ApplyOptions, ChangeReport, EngineError, VerifyPolicy};
use kurbo::{Point, Vec2};

type Props = Vec<(PropKey, PropValue)>;

/// Split a connector's properties into those the type's `Connect` takes and the canvas-only
/// `style.*` ones (as `(name, value)` text, without the `style.` prefix).
fn split_styles(props: Props) -> (Props, Vec<(String, String)>) {
    let (styles, rest): (Props, Props) = props
        .into_iter()
        .partition(|(k, _)| k.starts_with("style."));
    let styles = styles
        .into_iter()
        .filter_map(|(k, v)| {
            let name = k.strip_prefix("style.")?.to_owned();
            v.as_str().map(|s| (name, s.to_owned()))
        })
        .collect();
    (rest, styles)
}

/// Every property of `id` that the inspector schema offers for its kind, except the Mermaid id.
fn copy_props(
    model: &dyn DiagramModel,
    schema: &InspectorSchema,
    id: ElementId,
    kind: &ElementKind,
) -> Props {
    let mut out: Props = Vec::new();
    for field in schema
        .sections
        .iter()
        .filter(|s| s.applies_to.contains(kind))
        .flat_map(|s| &s.fields)
    {
        if field.key == "id" || out.iter().any(|(k, _)| *k == field.key) {
            continue;
        }
        match model.property(id, &field.key) {
            None | Some(PropValue::None) => {}
            Some(PropValue::Str(s)) if s.is_empty() => {}
            Some(v) => out.push((field.key.clone(), v)),
        }
    }
    out
}

impl Editor {
    /// Apply what the canvas asked for. Every action becomes one undo step. A refused action
    /// leaves the document unchanged, is returned and remembered in [`Editor::last_error`];
    /// nothing here panics.
    pub fn dispatch(&mut self, action: CanvasAction) -> Result<ChangeReport, EditorError> {
        let result = self.dispatch_inner(action);
        match &result {
            // A refused placement or slot command is a successful no-op with a reason.
            Ok(r) => self.last_error = r.refused.clone(),
            Err(EditorError::NothingToDo) => {}
            Err(e) => self.last_error = Some(e.to_string()),
        }
        result
    }

    fn dispatch_inner(&mut self, action: CanvasAction) -> Result<ChangeReport, EditorError> {
        // An item of another diagram type asks to change the type first (ADR-0013).
        let action = match self.route_foreign(action) {
            super::switch::Routed::Own(a) => a,
            super::switch::Routed::Done(r) => return r,
        };
        match action {
            CanvasAction::RevealInCode(id) => return self.reveal_in_code(id),
            CanvasAction::SetDefaultEdgeFromPalette(item) => return self.set_default_edge(&item),
            _ => {}
        }
        // Clearing the code leaves a blank slate; the first thing added starts a new flowchart.
        if super::source::is_blank(&self.engine) {
            self.engine.replace_source(
                super::source::STARTER_SOURCE.to_owned(),
                alp_sync::SourceChange::Paste,
            );
        }
        if self.engine.has_errors() {
            return Err(EngineError::ReadOnly.into());
        }
        // Shapes of another kind live in the layout block, not in the model (ADR-0028): split
        // them out before any model path sees their ids.
        let action = match self.dispatch_foreign(action) {
            super::switch::Routed::Own(a) => a,
            super::switch::Routed::Done(r) => return r,
        };
        match action {
            CanvasAction::SetRects(rects) => {
                let r = self.engine.apply_layout(rects, None);
                self.after_change(&r, false);
                Ok(r)
            }
            CanvasAction::Delete(ids) => {
                let (draft_ids, model_raw): (Vec<_>, Vec<_>) = ids
                    .into_iter()
                    .partition(|id| alp_core::is_draft_edge_id(*id));
                let mut deleted_draft = false;
                if !draft_ids.is_empty() {
                    deleted_draft = self.engine.remove_draft_edges(&draft_ids);
                }
                let model_ids = self.existing(model_raw);
                if model_ids.is_empty() {
                    return if deleted_draft {
                        Ok(ChangeReport {
                            geometry_changed: true,
                            ..ChangeReport::default()
                        })
                    } else {
                        Err(EditorError::NothingToDo)
                    };
                }
                let cmd = ModelCommand::RemoveElements {
                    ids: model_ids,
                    keep_children: false,
                };
                self.run(cmd, None, None)
            }
            CanvasAction::Duplicate { ids, offset } => self.duplicate(ids, offset),
            CanvasAction::SurroundWith(ids) => {
                let item = self
                    .engine
                    .kind()
                    .and_then(|k| k.surround_item())
                    .ok_or(EditorError::NothingToDo)?;
                let ids = self.existing(ids);
                if ids.is_empty() {
                    return Err(EditorError::NothingToDo);
                }
                let (kind, mut props) = self.add_spec(item)?;
                // One `around` property per selected element; the kind finds the rows they span.
                props.extend(
                    ids.iter()
                        .map(|id| ("around".to_owned(), PropValue::Int(id.0 as i64))),
                );
                let cmd = ModelCommand::AddElement {
                    kind,
                    id_hint: None,
                    props,
                    parent: None,
                };
                self.run(cmd, None, None)
            }
            CanvasAction::AddFromPalette { item, at, parent } => {
                let (kind, props) = self.add_spec(&item)?;
                let cmd = ModelCommand::AddElement {
                    kind,
                    id_hint: None,
                    props,
                    parent,
                };
                let r = self.run(cmd, Some(at), None)?;
                self.open_label_editor(&r);
                Ok(r)
            }
            CanvasAction::ConnectToNew { from, item, at } => self.connect_to_new(from, &item, at),
            CanvasAction::Connect { from, to, at } => {
                let (props, styles) = split_styles(self.default_edge.clone());
                let report = self.run(ModelCommand::Connect { from, to, props }, Some(at), None)?;
                self.style_new_edges(&report, &styles);
                self.relate_new_edges(&report);
                Ok(report)
            }
            CanvasAction::Reconnect { edge, end, to } => {
                self.run(ModelCommand::Reconnect { edge, end, to }, None, None)
            }
            CanvasAction::Reparent { ids, parent } => {
                self.run(ModelCommand::Reparent { ids, parent }, None, None)
            }
            CanvasAction::MoveRow { owner, from, to } => {
                let cmd = match (self.engine.model(), self.engine.kind()) {
                    (Some(m), Some(k)) => k.move_row(&**m, owner, from, to),
                    _ => None,
                };
                match cmd {
                    Some(cmd) => self.run(cmd, None, None),
                    None => Ok(ChangeReport::default()),
                }
            }
            CanvasAction::EditLabel { id, text } => {
                // Blanks only is an empty label (Grid Layout and Agentflow cannot write it).
                let text = if text.trim().is_empty() {
                    String::new()
                } else {
                    text
                };
                let same = self
                    .engine
                    .model()
                    .and_then(|m| m.property(id, "label"))
                    .is_some_and(|v| v.as_str() == Some(text.as_str()));
                if same {
                    return Ok(ChangeReport::default());
                }
                self.run(set_label(id, text), None, None)
            }
            CanvasAction::InsertInEdge { item, edge } => self.insert_in_edge(&item, edge),
            CanvasAction::Undo => self.step_history(true),
            CanvasAction::Redo => self.step_history(false),
            CanvasAction::SetEdgeRoute { edge, route } => {
                let r = self.engine.set_edge_waypoints(edge, route, None);
                self.after_change(&r, false);
                Ok(r)
            }
            CanvasAction::AddDraftEdge {
                from,
                to,
                points,
                style_item,
                label,
                props,
            } => {
                let (props, _) = split_styles(props);
                if let Some(id) = self
                    .engine
                    .add_draft_edge(from, to, points, style_item, label, props)
                {
                    self.view.set_selection(vec![id]);
                    Ok(ChangeReport {
                        geometry_changed: true,
                        ..ChangeReport::default()
                    })
                } else {
                    Err(EditorError::NothingToDo)
                }
            }
            CanvasAction::UpdateDraftEdge {
                id,
                from,
                to,
                points,
            } => {
                let changed = self.engine.update_draft_edge(id, from, to, points, None);
                Ok(ChangeReport {
                    geometry_changed: changed,
                    ..ChangeReport::default()
                })
            }
            CanvasAction::PromoteDraftEdge {
                id,
                from,
                to,
                at,
                route,
            } => {
                let r = self
                    .engine
                    .promote_draft_edge(id, from, to, at, route, &*self.measurer)?;
                self.after_change(&r, false);
                Ok(r)
            }
            CanvasAction::RevealInCode(_) | CanvasAction::SetDefaultEdgeFromPalette(_) => {
                unreachable!("handled above")
            }
        }
    }

    // ---- foreign shapes (ADR-0028) ------------------------------------------------------------

    /// Handle an action that names a foreign shape or connector, or a foreign palette item. An
    /// action that names none is handed back unchanged. No foreign id leaves this function.
    fn dispatch_foreign(&mut self, action: CanvasAction) -> super::switch::Routed {
        use super::switch::Routed::{Done, Own};
        let is_f = alp_core::is_foreign_id;
        let refuse = || {
            Done(Err(EditorError::ForeignRefused(alp_i18n::tr(
                "editor-foreign-not-supported",
            ))))
        };
        let ok = |r: ChangeReport| Done(Ok(r));
        match action {
            CanvasAction::SetRects(rects) if rects.iter().any(|(id, _)| is_f(*id)) => {
                let (foreign, model): (Vec<_>, Vec<_>) =
                    rects.into_iter().partition(|(id, _)| is_f(*id));
                let key = Some(self.next_group());
                let mut r = self.engine.set_foreign_rects(&foreign, key);
                if !model.is_empty() {
                    r = self.engine.apply_layout(model, key);
                }
                self.after_change(&r, false);
                ok(ChangeReport {
                    geometry_changed: true,
                    ..r
                })
            }
            CanvasAction::Delete(ids) if ids.iter().any(|id| is_f(*id)) => {
                let (foreign, model): (Vec<_>, Vec<_>) = ids.into_iter().partition(|id| is_f(*id));
                let mut any = false;
                for id in foreign {
                    if self.engine.foreign_shape(id).is_some() {
                        self.engine.remove_foreign(id);
                        any = true;
                    } else if self.engine.foreign_exists(id) {
                        self.engine.remove_foreign_link(id);
                        any = true;
                    }
                }
                let mut report = ChangeReport {
                    geometry_changed: any,
                    ..ChangeReport::default()
                };
                let model = self.existing(model);
                if !model.is_empty() {
                    let cmd = ModelCommand::RemoveElements {
                        ids: model,
                        keep_children: false,
                    };
                    match self.run(cmd, None, None) {
                        Ok(r) => report = r,
                        Err(e) => return Done(Err(e)),
                    }
                } else if !any {
                    return Done(Err(EditorError::NothingToDo));
                }
                self.after_change(&report, false);
                ok(report)
            }
            CanvasAction::Duplicate { ids, offset } if ids.iter().any(|id| is_f(*id)) => {
                let (foreign, model): (Vec<_>, Vec<_>) = ids.into_iter().partition(|id| is_f(*id));
                let mut copies = Vec::new();
                for id in foreign {
                    let Some(f) = self.engine.foreign_shape(id).cloned() else {
                        continue;
                    };
                    if let Ok(n) =
                        self.engine
                            .add_foreign(&f.kind, &f.item, &f.label, f.rect + offset)
                    {
                        copies.push(n);
                    }
                }
                let mut report = ChangeReport {
                    geometry_changed: !copies.is_empty(),
                    ..ChangeReport::default()
                };
                let model = self.existing(model);
                if !model.is_empty() {
                    match self.duplicate(model, offset) {
                        Ok(r) => report = r,
                        Err(e) => return Done(Err(e)),
                    }
                }
                if !copies.is_empty() {
                    self.view.set_selection(copies);
                } else if !report.geometry_changed {
                    return Done(Err(EditorError::NothingToDo));
                }
                ok(report)
            }
            CanvasAction::Connect { from, to, .. } if is_f(from) || is_f(to) => {
                match self
                    .engine
                    .add_foreign_link(from, to, None, &self.default_edge)
                {
                    Some(id) => {
                        self.view.set_selection(vec![id]);
                        ok(ChangeReport {
                            geometry_changed: true,
                            ..ChangeReport::default()
                        })
                    }
                    None => Done(Err(EditorError::NothingToDo)),
                }
            }
            CanvasAction::EditLabel { id, text } if is_f(id) => {
                if self.engine.foreign_shape(id).is_none() {
                    return Done(Err(EditorError::NothingToDo));
                }
                let r = self.engine.set_foreign_label(id, &text);
                ok(r)
            }
            CanvasAction::PromoteDraftEdge { id, from, to, .. } if is_f(from) || is_f(to) => {
                let style = self
                    .engine
                    .draft_edges()
                    .iter()
                    .find(|d| d.id == id)
                    .map_or_else(|| self.default_edge.clone(), |d| d.props.clone());
                self.engine.remove_draft_edges(&[id]);
                match self.engine.add_foreign_link(from, to, None, &style) {
                    Some(l) => {
                        self.view.set_selection(vec![l]);
                        ok(ChangeReport {
                            geometry_changed: true,
                            ..ChangeReport::default()
                        })
                    }
                    None => Done(Err(EditorError::NothingToDo)),
                }
            }
            CanvasAction::AddDraftEdge {
                from,
                to,
                points,
                style_item,
                label,
                props,
            } if from.is_some_and(is_f) || to.is_some_and(is_f) => {
                Own(CanvasAction::AddDraftEdge {
                    from: from.filter(|i| !is_f(*i)),
                    to: to.filter(|i| !is_f(*i)),
                    points,
                    style_item,
                    label,
                    props,
                })
            }
            CanvasAction::UpdateDraftEdge {
                id,
                from,
                to,
                points,
            } if from.is_some_and(is_f) || to.is_some_and(is_f) => {
                Own(CanvasAction::UpdateDraftEdge {
                    id,
                    from: from.filter(|i| !is_f(*i)),
                    to: to.filter(|i| !is_f(*i)),
                    points,
                })
            }
            CanvasAction::SetEdgeRoute { edge, .. } if is_f(edge) => ok(ChangeReport::default()),
            CanvasAction::Reparent { ids, .. } if ids.iter().any(|i| is_f(*i)) => refuse(),
            CanvasAction::Reparent {
                parent: Some(p), ..
            } if is_f(p) => refuse(),
            CanvasAction::Reconnect { edge, to, .. } if is_f(edge) || is_f(to) => refuse(),
            CanvasAction::InsertInEdge { edge, .. } if is_f(edge) => refuse(),
            CanvasAction::ConnectToNew { from, item, at } if is_f(from) => {
                Done(self.connect_foreign_to_new(from, &item, at))
            }
            CanvasAction::AddFromPalette {
                parent: Some(p), ..
            } if is_f(p) => refuse(),
            other => Own(other),
        }
    }

    // ---- shared helpers -----------------------------------------------------------------------

    /// Apply one model command through the engine and follow its report.
    pub(crate) fn run(
        &mut self,
        cmd: ModelCommand,
        at: Option<Point>,
        coalesce: Option<u64>,
    ) -> Result<ChangeReport, EditorError> {
        let opts = ApplyOptions {
            at,
            coalesce,
            policy: VerifyPolicy::Default,
        };
        let report = self.engine.apply_command_opts(cmd, &*self.measurer, opts)?;
        self.after_change(&report, true);
        Ok(report)
    }

    /// Keep the selection valid after any change: adopt the engine's hint (new elements) when
    /// asked, drop ids that no longer exist, close an editor whose element is gone.
    pub(crate) fn after_change(&mut self, report: &ChangeReport, use_hint: bool) {
        if use_hint && !report.selection_hint.is_empty() {
            self.view.selection.clone_from(&report.selection_hint);
        }
        let engine = &self.engine;
        self.view
            .selection
            .retain(|i| engine.element(*i).is_some() || engine.foreign_exists(*i));
        if self
            .view
            .editing_label
            .is_some_and(|i| engine.element(i).is_none() && !engine.foreign_exists(i))
        {
            self.view.editing_label = None;
        }
    }

    fn existing(&self, ids: Vec<ElementId>) -> Vec<ElementId> {
        ids.into_iter()
            .filter(|i| self.engine.element(*i).is_some())
            .collect()
    }

    pub(super) fn palette_item(&self, id: &str) -> Result<PaletteItem, EditorError> {
        if let Some(relation) = super::strict::relation_of(id) {
            return Ok(super::strict::relation_item(relation));
        }
        self.engine
            .kind()
            .or_else(|| {
                super::source::is_blank(&self.engine)
                    .then(super::source::starter_kind)
                    .flatten()
            })
            .map(|k| k.palette())
            .and_then(|p| {
                p.sections
                    .into_iter()
                    .flat_map(|s| s.items)
                    .find(|i| i.id == id)
            })
            .ok_or_else(|| EditorError::UnknownItem(id.to_owned()))
    }

    fn add_spec(&self, item: &str) -> Result<(ElementKind, Props), EditorError> {
        match self.palette_item(item)?.action {
            PaletteAction::AddElement { kind, props } => Ok((kind, props)),
            PaletteAction::EdgeStyle { .. } => Err(EditorError::UnknownItem(item.to_owned())),
        }
    }

    /// Open the in-place label editor on the first new non-edge element of `report`.
    pub(super) fn open_label_editor(&mut self, report: &ChangeReport) {
        let target = report
            .selection_hint
            .iter()
            .chain(&report.new_elements)
            .copied()
            .find(|i| self.engine.element(*i).is_some_and(|e| e.ends.is_none()));
        if let Some(id) = target {
            self.view.editing_label = Some(id);
        }
    }

    // ---- compound actions ---------------------------------------------------------------------

    /// A coalescing key no inspector field uses, so that the steps of one gesture are one undo
    /// step while each step still gets its own minimal text edit.
    pub(super) fn next_group(&mut self) -> u64 {
        self.group_seq += 1;
        (1 << 63) | self.group_seq
    }

    /// Undo everything done under the open group after a later step failed.
    pub(super) fn abandon(&mut self, e: EditorError) -> EditorError {
        self.engine.undo();
        let engine = &self.engine;
        self.view
            .selection
            .retain(|i| engine.element(*i).is_some() || engine.foreign_exists(*i));
        e
    }

    /// Give the connections `report` created the canvas-only styles of the palette's connector
    /// (`style.*` properties, kept in the layout block, not in the Mermaid text).
    fn style_new_edges(&mut self, report: &ChangeReport, styles: &[(String, String)]) {
        if styles.is_empty() {
            return;
        }
        let edges: Vec<ElementId> = report
            .new_elements
            .iter()
            .copied()
            .filter(|i| self.engine.element(*i).is_some_and(|e| e.ends.is_some()))
            .collect();
        for id in edges {
            for (key, value) in styles {
                self.engine.set_style(id, key, Some(value), None);
            }
        }
    }

    /// Gives each new connection the relation of the armed Infrastructure Connector. A
    /// relation the two ends cannot carry leaves the connection without one, which Strict
    /// marks.
    fn relate_new_edges(&mut self, report: &ChangeReport) {
        let Some(relation) = self.default_relation.clone() else {
            return;
        };
        let keys: Vec<String> = report
            .new_elements
            .iter()
            .filter_map(|i| self.engine.element(*i))
            .filter(|e| e.ends.is_some())
            .map(|e| e.layout_key.clone())
            .collect();
        for key in keys {
            let Some(cloud) = self.engine.tofu_resolution().and_then(|r| r.cloud) else {
                return;
            };
            let _ = self.apply_inspector_edit(crate::inspector::InspectorEdit::Tofu {
                target: format!("{cloud}/link/{key}"),
                key: Some("@relation".into()),
                value: relation.clone(),
            });
        }
    }

    fn new_node(&self, report: &ChangeReport) -> Option<ElementId> {
        report
            .new_elements
            .iter()
            .copied()
            .find(|i| self.engine.element(*i).is_some_and(|e| e.ends.is_none()))
    }

    fn connect_to_new(
        &mut self,
        from: ElementId,
        item: &str,
        at: Point,
    ) -> Result<ChangeReport, EditorError> {
        let (kind, props) = self.add_spec(item)?;
        if self.is_hierarchy() {
            // A Hierarchy connector is a branch: the new node is a child of `from` (CR-008).
            let add = ModelCommand::AddElement {
                kind,
                id_hint: None,
                props,
                parent: Some(from),
            };
            let report = self.run(add, None, None)?;
            self.open_label_editor(&report);
            return Ok(report);
        }
        let group = Some(self.next_group());
        let parent = self.engine.element(from).and_then(|e| e.parent);
        let add = ModelCommand::AddElement {
            kind,
            id_hint: None,
            props,
            parent,
        };
        let mut report = self.run(add, Some(at), group)?;
        if report.refused.is_some() {
            // Nothing was added, so there is nothing to abandon.
            return Ok(report);
        }
        let Some(to) = self.new_node(&report) else {
            return Err(self.abandon(EditorError::NothingToDo));
        };
        let (props, styles) = split_styles(self.default_edge.clone());
        match self.run(ModelCommand::Connect { from, to, props }, None, group) {
            Ok(second) => {
                self.style_new_edges(&second, &styles);
                self.relate_new_edges(&second);
                merge(&mut report, second);
            }
            Err(e) => return Err(self.abandon(e)),
        }
        self.after_change(&report, true);
        self.open_label_editor(&report);
        Ok(report)
    }

    /// Connect-to-new from a foreign shape: the target is a normal node of the host kind, linked
    /// to the foreign shape by a foreign link (ADR-0028).
    fn connect_foreign_to_new(
        &mut self,
        from: ElementId,
        item: &str,
        at: Point,
    ) -> Result<ChangeReport, EditorError> {
        if !self.engine.foreign_exists(from) {
            return Err(EditorError::NothingToDo);
        }
        let (kind, props) = self.add_spec(item)?;
        let group = Some(self.next_group());
        let add = ModelCommand::AddElement {
            kind,
            id_hint: None,
            props,
            parent: None,
        };
        let mut report = self.run(add, Some(at), group)?;
        if report.refused.is_some() {
            return Ok(report);
        }
        let Some(to) = self.new_node(&report) else {
            return Err(self.abandon(EditorError::NothingToDo));
        };
        if self
            .engine
            .add_foreign_link(from, to, None, &self.default_edge)
            .is_none()
        {
            return Err(self.abandon(EditorError::NothingToDo));
        }
        report.geometry_changed = true;
        self.after_change(&report, true);
        self.open_label_editor(&report);
        Ok(report)
    }

    fn insert_in_edge(&mut self, item: &str, edge: ElementId) -> Result<ChangeReport, EditorError> {
        let (kind, props) = self.add_spec(item)?;
        let model = self.engine.model().ok_or(EngineError::NoModel)?.clone();
        let kind_def = self.engine.kind().ok_or(EngineError::UnknownKind)?;
        let el = self.engine.element(edge).ok_or(EditorError::NothingToDo)?;
        let (a, b) = el.ends.ok_or(EditorError::NothingToDo)?;
        let parent = self.engine.element(a).and_then(|e| e.parent);
        let first = copy_props(
            &*model,
            &kind_def.inspector_schema(),
            edge,
            &el.kind.clone(),
        );
        let second: Props = first
            .iter()
            .filter(|(k, _)| k != "label" && k != "markdown")
            .cloned()
            .collect();
        let at = self
            .engine
            .geometry()
            .routes
            .get(&edge)
            .and_then(|r| route_midpoint(r));
        let group = Some(self.next_group());
        let add = ModelCommand::AddElement {
            kind,
            id_hint: None,
            props,
            parent,
        };
        let mut report = self.run(add, at, group)?;
        if report.refused.is_some() {
            return Ok(report);
        }
        let Some(new) = self.new_node(&report) else {
            return Err(self.abandon(EditorError::NothingToDo));
        };
        let steps = [
            ModelCommand::Connect {
                from: a,
                to: new,
                props: first,
            },
            ModelCommand::Connect {
                from: new,
                to: b,
                props: second,
            },
            ModelCommand::RemoveElements {
                ids: vec![edge],
                keep_children: false,
            },
        ];
        for step in steps {
            match self.run(step, None, group) {
                Ok(r) => merge(&mut report, r),
                Err(e) => return Err(self.abandon(e)),
            }
        }
        report.selection_hint = vec![new];
        self.after_change(&report, true);
        Ok(report)
    }

    fn duplicate(
        &mut self,
        ids: Vec<ElementId>,
        offset: Vec2,
    ) -> Result<ChangeReport, EditorError> {
        let model = self.engine.model().ok_or(EngineError::NoModel)?.clone();
        let schema = self
            .engine
            .kind()
            .ok_or(EngineError::UnknownKind)?
            .inspector_schema();
        let sources: Vec<_> = ids
            .iter()
            .filter_map(|i| self.engine.element(*i))
            .filter(|e| e.ends.is_none())
            .cloned()
            .collect();
        if sources.is_empty() {
            return Err(EditorError::NothingToDo);
        }
        let group = Some(self.next_group());
        let mut total: Option<ChangeReport> = None;
        let mut copies = Vec::new();
        for e in &sources {
            let at = self
                .engine
                .geometry()
                .rects
                .get(&e.id)
                .map(|r| r.center() + offset);
            let cmd = ModelCommand::AddElement {
                kind: e.kind.clone(),
                id_hint: None,
                props: copy_props(&*model, &schema, e.id, &e.kind),
                parent: e.parent.filter(|p| !ids.contains(p)),
            };
            match self.run(cmd, at, group) {
                Ok(r) => {
                    copies.extend(self.new_node(&r));
                    match &mut total {
                        Some(t) => merge(t, r),
                        None => total = Some(r),
                    }
                }
                Err(err) => return Err(self.abandon(err)),
            }
        }
        let mut report = total.unwrap_or_default();
        report.selection_hint = copies;
        self.after_change(&report, true);
        Ok(report)
    }

    fn step_history(&mut self, undo: bool) -> Result<ChangeReport, EditorError> {
        let r = if undo {
            self.engine.undo()
        } else {
            self.engine.redo()
        };
        let r = r.ok_or(EditorError::NothingToDo)?;
        self.after_change(&r, !undo);
        Ok(r)
    }

    /// Undo (`true`) or redo (`false`) one document step from the Code tab. Unlike a canvas
    /// action it also works while the code has errors, because the step may be what fixes them.
    ///
    /// # Errors
    /// [`EditorError::NothingToDo`] when the history has no such step.
    pub fn step_code_history(&mut self, undo: bool) -> Result<ChangeReport, EditorError> {
        self.step_history(undo)
    }

    /// [`Editor::set_source`] with the analysis of `text` computed on a worker thread.
    pub fn set_source_analyzed(
        &mut self,
        text: String,
        analysis: alp_sync::pipeline::Analysis,
        change: alp_sync::SourceChange,
    ) -> ChangeReport {
        if text == self.engine.body() {
            return ChangeReport::default();
        }
        let report = self.engine.replace_source_with(text, analysis, change);
        self.after_change(&report, false);
        report
    }

    /// Format Document (spec §9.7), one undo step; see [`alp_sync::DocumentEngine::format_document`].
    ///
    /// # Errors
    /// The engine's refusal, for example when formatting would remove comments.
    pub fn format_document(&mut self) -> Result<ChangeReport, EditorError> {
        let report = self.engine.format_document()?;
        self.after_change(&report, false);
        Ok(report)
    }

    fn reveal_in_code(&mut self, id: ElementId) -> Result<ChangeReport, EditorError> {
        let span = self
            .engine
            .model()
            .and_then(|m| m.source_spans().spans.get(&id).cloned())
            .ok_or(EditorError::NothingToDo)?;
        self.reveal = Some((id, span));
        Ok(ChangeReport::default())
    }

    /// Whether the open diagram's connector is a Branch (a line-document tree kind, CR-008).
    fn is_hierarchy(&self) -> bool {
        self.engine.kind().is_some_and(|k| k.branch_connector())
    }

    pub(super) fn armed_edge_spec(&self, item: &str) -> Option<alp_canvas::ArmedEdge> {
        let palette_item = self.palette_item(item).ok()?;
        let PaletteAction::EdgeStyle { props } = palette_item.action else {
            return None;
        };
        Some(alp_canvas::ArmedEdge {
            item: item.to_owned(),
            label: palette_item.name,
            props,
            dangling: !self.is_hierarchy(),
        })
    }

    fn set_default_edge(&mut self, item: &str) -> Result<ChangeReport, EditorError> {
        match self.palette_item(item)?.action {
            PaletteAction::EdgeStyle { props } => {
                self.default_edge = props;
                self.default_relation = super::strict::relation_of(item).map(str::to_owned);
                self.palette_panel.set_edge_style(Some(item.to_owned()));
                Ok(ChangeReport::default())
            }
            PaletteAction::AddElement { .. } => Err(EditorError::UnknownItem(item.to_owned())),
        }
    }
}

/// Fold the report of a later step of one gesture into the first.
fn merge(into: &mut ChangeReport, next: ChangeReport) {
    into.body_changed |= next.body_changed;
    into.geometry_changed |= next.geometry_changed;
    into.fell_back |= next.fell_back;
    if into.refused.is_none() {
        into.refused = next.refused;
    }
    into.new_elements.extend(next.new_elements);
    into.removed.extend(next.removed);
}

pub(crate) fn set_label(id: ElementId, text: String) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id],
        key: "label".to_owned(),
        value: PropValue::Str(text),
    }
}

/// The point halfway along a polyline, by length.
pub(super) fn route_midpoint(route: &[Point]) -> Option<Point> {
    let total: f64 = route.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total / 2.0;
    for w in route.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len && len > 0.0 {
            return Some(w[0].lerp(w[1], left / len));
        }
        left -= len;
    }
    route.first().copied()
}

//! Inspector glue: what the inspector shows (values, config, shape catalogue) and how its edits
//! become commands.

use super::actions::set_label;
use super::{Editor, EditorError};
use crate::inspector::{InspectorConfigView, InspectorEdit};
use alp_core::{ElementId, ModelCommand, PropValue};
use alp_mermaid_common::config::LAYOUTS;
use alp_mermaid_common::preamble::parse_preamble;
use alp_sync::{ChangeReport, EngineError};
use serde_json::{json, Value};
use std::hash::{Hash, Hasher};

impl Editor {
    /// Apply one edit the inspector committed. Typed values of the same field merge into one
    /// undo step.
    pub fn apply_inspector_edit(
        &mut self,
        edit: InspectorEdit,
    ) -> Result<ChangeReport, EditorError> {
        let result = self.inspector_edit_inner(edit);
        match &result {
            Ok(_) => self.last_error = None,
            Err(e) => self.last_error = Some(e.to_string()),
        }
        result
    }

    fn inspector_edit_inner(&mut self, edit: InspectorEdit) -> Result<ChangeReport, EditorError> {
        if self.engine.has_errors() {
            return Err(EngineError::ReadOnly.into());
        }
        match edit {
            InspectorEdit::Element { ids, key, value } => {
                let ids: Vec<ElementId> = ids
                    .into_iter()
                    .filter(|i| self.engine.element(*i).is_some())
                    .collect();
                if ids.is_empty() {
                    return Err(EditorError::NothingToDo);
                }
                let coalesce = Some(field_key(&ids, &key));
                if let Some(prop) = key.strip_prefix("style.") {
                    return self.set_style_prop(&ids, prop, &value, coalesce);
                }
                let cmd = if key == "label" {
                    match value {
                        PropValue::Str(s) if ids.len() == 1 => set_label(ids[0], s),
                        value => ModelCommand::SetProperty { ids, key, value },
                    }
                } else {
                    ModelCommand::SetProperty { ids, key, value }
                };
                self.run(cmd, None, coalesce)
            }
            InspectorEdit::Diagram { key, value } => {
                if key == "tofu-region" {
                    if !self.store_layout_in_file() {
                        return Err(EditorError::NothingToDo);
                    }
                    use alp_core::tofu::{TofuData, TofuSidecar, TofuValue};
                    if !self
                        .engine
                        .tofu_resolution()
                        .is_some_and(|r| r.available && r.cloud.as_deref() == Some("aws"))
                    {
                        return Err(EditorError::NothingToDo);
                    }
                    let mut data = match self.engine.tofu() {
                        None => TofuData::default(),
                        Some(TofuSidecar::V1(data)) => (**data).clone(),
                        _ => return Err(EditorError::NothingToDo),
                    };
                    if data
                        .provider
                        .get("region")
                        .is_some_and(|v| !matches!(v, TofuValue::String { .. }))
                    {
                        return Err(EditorError::NothingToDo);
                    }
                    match value {
                        PropValue::Str(value) if !value.is_empty() => {
                            data.provider
                                .insert("region".into(), TofuValue::String { value });
                        }
                        PropValue::Str(_) | PropValue::None => {
                            data.provider.shift_remove("region");
                        }
                        _ => return Err(EditorError::NothingToDo),
                    }
                    let report = self.engine.set_tofu(data);
                    self.after_change(&report, false);
                    return Ok(report);
                }
                let coalesce = Some(field_key(&[], &key));
                self.run(
                    ModelCommand::SetDiagramProperty { key, value },
                    None,
                    coalesce,
                )
            }
            InspectorEdit::Config { path, value } => {
                let mut full: Vec<&str> = vec!["config"];
                full.extend(path.iter().map(String::as_str));
                self.edit_preamble(&full, value)
            }
            InspectorEdit::ConfigMany(entries) => {
                let entries: Vec<_> = entries
                    .into_iter()
                    .map(|(path, value)| {
                        let mut full = vec!["config".to_owned()];
                        full.extend(path);
                        (full, value)
                    })
                    .collect();
                let report = self.engine.edit_preamble_many(&entries)?;
                self.after_change(&report, false);
                Ok(report)
            }
            InspectorEdit::Title(title) => self.edit_preamble(&["title"], title.map(Value::String)),
        }
    }

    /// A canvas-only style edit: sidecar only, the Mermaid text is untouched. An empty value
    /// clears the property.
    fn set_style_prop(
        &mut self,
        ids: &[ElementId],
        prop: &str,
        value: &PropValue,
        coalesce: Option<u64>,
    ) -> Result<ChangeReport, EditorError> {
        let text = match value {
            PropValue::Str(s) if !s.is_empty() => Some(s.clone()),
            PropValue::Int(n) => Some(n.to_string()),
            PropValue::Num(n) => Some(n.to_string()),
            PropValue::Bool(b) => Some(b.to_string()),
            PropValue::Str(_) | PropValue::None => None,
        };
        let mut report = ChangeReport::default();
        for id in ids {
            report = self.engine.set_style(*id, prop, text.as_deref(), coalesce);
        }
        self.after_change(&report, false);
        Ok(report)
    }

    fn edit_preamble(
        &mut self,
        path: &[&str],
        value: Option<Value>,
    ) -> Result<ChangeReport, EditorError> {
        let report = self.engine.edit_preamble(path, value)?;
        self.after_change(&report, false);
        Ok(report)
    }

    /// The frontmatter and config the inspector's Diagram tab shows.
    pub(crate) fn config_view(&self) -> InspectorConfigView {
        let pre = parse_preamble(self.engine.body());
        let (title, config) = pre
            .frontmatter
            .map_or((None, Value::Null), |f| (f.title, f.config));
        let mut fm = serde_json::Map::new();
        if let Some(t) = title {
            fm.insert("title".into(), json!(t));
        }
        if !config.is_null() {
            fm.insert("config".into(), config);
        }
        InspectorConfigView {
            kind_config_key: self
                .engine
                .kind()
                .map_or("flowchart", |k| k.defaults().config_key),
            kind_keys: Vec::new(),
            frontmatter: Value::Object(fm),
            valid_layouts: LAYOUTS.iter().map(|s| (*s).to_owned()).collect(),
            mermaid_disabled: self.engine.has_foreign(),
        }
    }
}

fn field_key(ids: &[ElementId], key: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ids.hash(&mut h);
    key.hash(&mut h);
    h.finish()
}

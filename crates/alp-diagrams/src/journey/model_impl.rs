//! `DiagramModel` for [`Journey`]: elements, properties and validation.

use super::model::{Group, Journey, Loc};
use super::syntax::{format_score, score_value};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::{Diagnostic, Severity};
use std::any::Any;
use std::collections::HashMap;

/// The actors of a task as one text: `Me, Cat`.
pub fn actors_text(actors: &[String]) -> String {
    actors.join(", ")
}

impl DiagramModel for Journey {
    fn kind_id(&self) -> DiagramTypeId {
        Journey::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let keys = self.layout_keys();
        let key = |id: ElementId| keys.get(&id).cloned().unwrap_or_default();
        let mut out = Vec::new();
        let task_ref = |t: &super::model::Task, parent: Option<ElementId>, ordinal: u32| {
            ElementRef {
                id: t.eid,
                kind: ElementKind::new("task"),
                mermaid_id: None,
                label: t.name.clone(),
                parent,
                ends: None,
                layout_key: key(t.eid),
                ordinal,
                is_container: false,
            }
        };
        let mut n = 0u32;
        for t in &self.lead {
            out.push(task_ref(t, None, n));
            n += 1;
        }
        for (si, s) in self.sections.iter().enumerate() {
            out.push(ElementRef {
                id: s.eid,
                kind: ElementKind::new("section"),
                mermaid_id: None,
                label: s.name.clone(),
                parent: None,
                ends: None,
                layout_key: key(s.eid),
                ordinal: si as u32,
                is_container: true,
            });
            for t in &s.tasks {
                out.push(task_ref(t, Some(s.eid), n));
                n += 1;
            }
        }
        for (i, a) in self.actors.iter().enumerate() {
            out.push(ElementRef {
                id: a.eid,
                kind: ElementKind::new("actor"),
                mermaid_id: None,
                label: a.name.clone(),
                parent: None,
                ends: None,
                layout_key: key(a.eid),
                ordinal: i as u32,
                is_container: false,
            });
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        let s = |v: &str| Some(PropValue::Str(v.to_owned()));
        match self.locate(id)? {
            Loc::Section(si) => match key {
                "label" => s(&self.sections.get(si)?.name),
                _ => None,
            },
            Loc::Actor(i) => match key {
                "label" => s(&self.actors.get(i)?.name),
                _ => None,
            },
            Loc::Lead(_) | Loc::Task(..) => {
                let t = self.task(id)?;
                match key {
                    "label" => s(&t.name),
                    "score" => match t.score_value() {
                        Some(v) if v.fract() == 0.0 && v.abs() < 1e9 => {
                            Some(PropValue::Int(v as i64))
                        }
                        Some(v) => Some(PropValue::Num(v)),
                        None => s(&t.score),
                    },
                    "actors" => (!t.actors.is_empty()).then(|| PropValue::Str(actors_text(&t.actors))),
                    _ => None,
                }
            }
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "title" => self.title.as_ref().map(|t| PropValue::Str(t.text.clone())),
            "accTitle" | "accDescr" => {
                let all: Vec<&str> = self.acc.iter().map(String::as_str).collect();
                alp_mermaid_common::acc::get(&all, key).map(PropValue::Str)
            }
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for (_, _, t) in self.tasks() {
            let at = if t.spans.name.is_empty() {
                t.spans.stmt.clone()
            } else {
                t.spans.name.clone()
            };
            match t.score_value() {
                None => out.push(Diagnostic::new(
                    Severity::Warning,
                    t.spans.score.clone().unwrap_or(at.clone()),
                    "bad-score",
                    format!(
                        "`{}` is not a number; Mermaid draws this task without a face.",
                        t.score
                    ),
                )),
                Some(v) if !(1.0..=5.0).contains(&v) => out.push(Diagnostic::new(
                    Severity::Warning,
                    t.spans.score.clone().unwrap_or(at.clone()),
                    "score-range",
                    format!(
                        "The score {} is outside 1 to 5; Mermaid draws the face off its scale.",
                        format_score(v)
                    ),
                )),
                Some(_) => {}
            }
            if t.actors.is_empty() {
                out.push(Diagnostic::new(
                    Severity::Warning,
                    at.clone(),
                    "no-actors",
                    "This task has no actor, so no one is shown doing it.",
                ));
            }
            let mut seen: Vec<&str> = Vec::new();
            for a in &t.actors {
                if seen.contains(&a.as_str()) {
                    out.push(Diagnostic::new(
                        Severity::Warning,
                        t.spans.actors.clone().unwrap_or(at.clone()),
                        "duplicate-actor",
                        format!("The actor `{a}` is listed twice for this task."),
                    ));
                    break;
                }
                seen.push(a);
            }
        }
        out
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        let get = |e: ElementId| map.get(&e).copied().unwrap_or(e);
        for t in &mut self.lead {
            t.eid = get(t.eid);
        }
        for s in &mut self.sections {
            s.eid = get(s.eid);
            for t in &mut s.tasks {
                t.eid = get(t.eid);
            }
        }
        for a in &mut self.actors {
            a.eid = get(a.eid);
        }
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// True when `value` of the `score` property is acceptable to the model: an integer or a real
/// number, or text Mermaid reads as a number.
pub fn score_text(value: &PropValue) -> Result<String, ModelError> {
    let invalid = |m: &str| Err(ModelError::Invalid(m.to_owned()));
    match value {
        PropValue::Int(i) => Ok(i.to_string()),
        PropValue::Num(n) if n.is_finite() => Ok(format_score(*n)),
        PropValue::Num(_) => invalid("The score must be a finite number."),
        PropValue::Str(s) => {
            let t = s.trim();
            match score_value(t) {
                Some(_) if !t.is_empty() => Ok(t.to_owned()),
                _ => invalid("The score must be a number."),
            }
        }
        PropValue::None => invalid("A task needs a score."),
        PropValue::Bool(_) => invalid("The score must be a number."),
    }
}

/// The group a task goes in when a command gives no parent: the last section, else the lead.
pub fn default_group(j: &Journey) -> Group {
    match j.sections.len().checked_sub(1) {
        Some(i) => Group::Section(i),
        None => Group::Lead,
    }
}

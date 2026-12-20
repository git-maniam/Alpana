//! `DiagramModel` for [`Timeline`]: elements, properties and validation.

use super::model::{Loc, Timeline};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::{Diagnostic, Severity};
use std::any::Any;
use std::collections::{HashMap, HashSet};

fn s(v: &str) -> Option<PropValue> {
    Some(PropValue::Str(v.to_owned()))
}

impl DiagramModel for Timeline {
    fn kind_id(&self) -> DiagramTypeId {
        Timeline::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out = Vec::new();
        let (mut ns, mut np, mut ne) = (0u32, 0u32, 0u32);
        let push = |out: &mut Vec<ElementRef>,
                        p: &super::model::Period,
                        parent,
                        np: &mut u32,
                        ne: &mut u32| {
            let key = format!("timeline:p#{np}");
            out.push(ElementRef {
                id: p.eid,
                kind: ElementKind::new("period"),
                mermaid_id: None,
                label: p.text.clone(),
                parent,
                ends: None,
                layout_key: key.clone(),
                ordinal: *np,
                is_container: true,
            });
            for (k, e) in p.events.iter().enumerate() {
                out.push(ElementRef {
                    id: e.eid,
                    kind: ElementKind::new("event"),
                    mermaid_id: None,
                    label: e.text.clone(),
                    parent: Some(p.eid),
                    ends: None,
                    layout_key: format!("{key}/e#{k}"),
                    ordinal: *ne,
                    is_container: false,
                });
                *ne += 1;
            }
            *np += 1;
        };
        for p in &self.loose {
            push(&mut out, p, None, &mut np, &mut ne);
        }
        for sec in &self.sections {
            out.push(ElementRef {
                id: sec.eid,
                kind: ElementKind::new("section"),
                mermaid_id: None,
                label: sec.name.clone(),
                parent: None,
                ends: None,
                layout_key: format!("timeline:s#{ns}"),
                ordinal: ns,
                is_container: true,
            });
            ns += 1;
            for p in &sec.periods {
                push(&mut out, p, Some(sec.eid), &mut np, &mut ne);
            }
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        match (self.locate(id)?, key) {
            (Loc::Section(i), "label") => s(&self.sections.get(i)?.name),
            (Loc::Period(g, p), "label") => s(&self.period(g, p)?.text),
            (Loc::Period(g, p), "events") => {
                let texts: Vec<&str> = self
                    .period(g, p)?
                    .events
                    .iter()
                    .map(|e| e.text.as_str())
                    .collect();
                s(&texts.join("\n"))
            }
            (Loc::Event(g, p, e), "label") => s(&self.period(g, p)?.events.get(e)?.text),
            _ => None,
        }
    }

    /// Diagram keys: `title`, `direction` (`LR` or `TD`) and `disableMulticolor`.
    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "title" => self.title.as_ref().and_then(|t| s(&t.text)),
            "accTitle" | "accDescr" => {
                let all: Vec<&str> = self.acc.iter().map(|a| a.text.as_str()).collect();
                alp_mermaid_common::acc::get(&all, key).map(PropValue::Str)
            }
            "direction" => s(self.dir().word()),
            "disableMulticolor" => Some(PropValue::Bool(self.disable_multicolor)),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        if !self.sections.is_empty() {
            for p in &self.loose {
                out.push(Diagnostic::new(
                    Severity::Warning,
                    p.spans.text.clone(),
                    "period-before-section",
                    "Mermaid does not draw time periods that come before the first section when \
                     the diagram has sections.",
                ));
            }
        }
        let mut seen: HashSet<&str> = HashSet::new();
        for sec in &self.sections {
            if !seen.insert(sec.name.as_str()) {
                out.push(Diagnostic::new(
                    Severity::Warning,
                    sec.spans.text.clone(),
                    "duplicate-section",
                    format!(
                        "Mermaid draws sections with the same name (`{}`) with all their periods \
                         each.",
                        sec.name
                    ),
                ));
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
        let pick = |e: ElementId| map.get(&e).copied().unwrap_or(e);
        for p in &mut self.loose {
            p.eid = pick(p.eid);
            for e in &mut p.events {
                e.eid = pick(e.eid);
            }
        }
        for sec in &mut self.sections {
            sec.eid = pick(sec.eid);
            for p in &mut sec.periods {
                p.eid = pick(p.eid);
                for e in &mut p.events {
                    e.eid = pick(e.eid);
                }
            }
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

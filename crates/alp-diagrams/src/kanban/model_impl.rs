//! `DiagramModel` for [`Board`]: elements, properties and validation.

use super::model::{Board, Loc};
use super::syntax::{META_ASSIGNED, META_PRIORITY, META_TICKET, PRIORITIES};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::{Diagnostic, Severity};
use std::any::Any;
use std::collections::{HashMap, HashSet};

impl DiagramModel for Board {
    fn kind_id(&self) -> DiagramTypeId {
        Board::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let keys = self.layout_keys();
        let (mut cols, mut tasks) = (0u32, 0u32);
        let mut out = Vec::new();
        for (loc, n) in self.nodes() {
            let (kind, parent, is_container, ordinal) = match loc {
                Loc::Column(_) => {
                    cols += 1;
                    ("column", None, true, cols - 1)
                }
                Loc::Task(ci, _) => {
                    tasks += 1;
                    (
                        "task",
                        self.columns.get(ci).map(|c| c.node.eid),
                        false,
                        tasks - 1,
                    )
                }
            };
            out.push(ElementRef {
                id: n.eid,
                kind: ElementKind::new(kind),
                mermaid_id: n.id.clone(),
                label: n.label(),
                parent,
                ends: None,
                layout_key: keys.get(&n.eid).cloned().unwrap_or_default(),
                ordinal,
                is_container,
            });
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        let loc = self.locate(id)?;
        let n = self.at(loc)?;
        let s = |v: &str| Some(PropValue::Str(v.to_owned()));
        match key {
            "id" => n.id.as_deref().and_then(s),
            "label" => s(&n.label()),
            META_ASSIGNED | META_TICKET | META_PRIORITY if matches!(loc, Loc::Task(..)) => {
                n.meta_get(key).and_then(s)
            }
            _ => None,
        }
    }

    fn diagram_property(&self, _key: &str) -> Option<PropValue> {
        None
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for (_, n) in self.nodes() {
            let at = n.spans.id.clone().unwrap_or_else(|| n.spans.stmt.clone());
            if let Some(id) = n.id.as_deref() {
                if !seen.insert(id) {
                    out.push(Diagnostic::new(
                        Severity::Warning,
                        at.clone(),
                        "duplicate-id",
                        format!("The id `{id}` is used more than once."),
                    ));
                }
            }
            if let Some(p) = n.meta_get(META_PRIORITY) {
                if !PRIORITIES.contains(&p) {
                    out.push(Diagnostic::new(
                        Severity::Warning,
                        n.spans.meta.clone().unwrap_or(at),
                        "unknown-priority",
                        format!(
                            "Mermaid draws a stripe only for Very High, High, Low and Very Low; \
                             `{p}` has none."
                        ),
                    ));
                }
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
        for c in &mut self.columns {
            c.node.eid = map.get(&c.node.eid).copied().unwrap_or(c.node.eid);
            for t in &mut c.tasks {
                t.eid = map.get(&t.eid).copied().unwrap_or(t.eid);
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

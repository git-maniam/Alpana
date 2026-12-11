//! `DiagramModel` for [`Block`]: elements, properties and validation.

use super::model::{Block, Kind};
use super::syntax::{dirs_text, Cols, Head};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::{Diagnostic, Severity};
use std::any::Any;
use std::collections::HashMap;

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The inspector value of a container's `columns`: the number, none for auto.
pub fn cols_value(c: Option<Cols>) -> PropValue {
    match c {
        Some(Cols::N(n)) => PropValue::Int(i64::from(n)),
        _ => PropValue::None,
    }
}

/// The element kind string of an item.
pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Node => "block",
        Kind::Arrow => "arrow",
        Kind::Space => "space",
        Kind::Composite => "composite",
    }
}

impl DiagramModel for Block {
    fn kind_id(&self) -> DiagramTypeId {
        Block::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let keys = self.layout_keys();
        let mut out: Vec<(u32, ElementRef)> = Vec::new();
        let mut ord: HashMap<&'static str, u32> = HashMap::new();
        for it in self.items.values() {
            let name = kind_name(it.kind);
            let o = ord.entry(name).or_insert(0);
            let ordinal = *o;
            *o += 1;
            out.push((
                it.seq,
                ElementRef {
                    id: it.eid,
                    kind: ElementKind::new(name),
                    mermaid_id: it.id.clone(),
                    label: it.display().to_owned(),
                    parent: it.parent,
                    ends: None,
                    layout_key: keys.get(&it.eid).cloned().unwrap_or_default(),
                    ordinal,
                    is_container: it.kind == Kind::Composite,
                },
            ));
        }
        for (i, e) in self.edges.iter().enumerate() {
            out.push((
                e.seq,
                ElementRef {
                    id: e.eid,
                    kind: ElementKind::new("edge"),
                    mermaid_id: None,
                    label: e.label.clone().unwrap_or_default(),
                    // Links are drawn at diagram level wherever they are written.
                    parent: None,
                    ends: Some((e.from, e.to)),
                    layout_key: keys.get(&e.eid).cloned().unwrap_or_default(),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        out.sort_by_key(|(seq, _)| *seq);
        out.into_iter().map(|(_, r)| r).collect()
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(it) = self.items.get(&id) {
            return match (it.kind, key) {
                (Kind::Node | Kind::Arrow | Kind::Composite, "id") => it.id.as_deref().map(s),
                (Kind::Node, "label") => {
                    let shown = it.display();
                    Some(s(if shown.trim().is_empty() { "" } else { shown }))
                }
                (Kind::Arrow, "label") => Some(s(it.label.as_deref().unwrap_or(""))),
                (Kind::Node, "shape") => Some(s(&it.shape)),
                (Kind::Arrow, "direction") => Some(s(&dirs_text(&it.dirs))),
                (_, "span") => match it.kind {
                    Kind::Space => Some(PropValue::Int(i64::from(it.span.unwrap_or(1)))),
                    _ => it.span.map(|n| PropValue::Int(i64::from(n))),
                },
                (Kind::Composite, "columns") => Some(cols_value(it.scope.columns)),
                _ => None,
            };
        }
        let (_, e) = self.edge_by_eid(id)?;
        match key {
            "label" => Some(s(e.label.as_deref().unwrap_or(""))),
            "line" => Some(s(e.style.line.key())),
            "start_marker" => Some(s(if e.style.start_arrow {
                Head::Arrow.key()
            } else {
                Head::None.key()
            })),
            "end_marker" => Some(s(e.style.end.key())),
            _ => None,
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "columns" => Some(cols_value(self.root.columns)),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        if self.items.is_empty() {
            out.push(Diagnostic::new(
                Severity::Warning,
                self.header_span.clone(),
                "empty-diagram",
                "Mermaid needs at least one block after the header.",
            ));
        }
        let mut check = |cols: Option<Cols>, children: &[ElementId]| {
            let Some(Cols::N(n)) = cols else { return };
            for c in children {
                let Some(it) = self.items.get(c) else { continue };
                if it.span.is_some_and(|sp| sp > n) {
                    let at: Span = it
                        .mentions
                        .first()
                        .map(|m| m.span.clone())
                        .unwrap_or_else(|| it.site.clone());
                    out.push(Diagnostic::new(
                        Severity::Warning,
                        at,
                        "span-exceeds-columns",
                        format!("This block is wider than the {n} columns of its container."),
                    ));
                }
            }
        };
        check(self.root.columns, &self.root.children);
        for it in self.items.values().filter(|i| i.kind == Kind::Composite) {
            check(it.scope.columns, &it.scope.children);
        }
        out
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&alp_core::model::ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        let m = |id: ElementId| map.get(&id).copied().unwrap_or(id);
        let old = std::mem::take(&mut self.items);
        for (_, mut it) in old {
            it.eid = m(it.eid);
            it.parent = it.parent.map(m);
            it.scope.children = it.scope.children.iter().map(|c| m(*c)).collect();
            for mt in &mut it.mentions {
                let _ = mt;
            }
            self.items.insert(it.eid, it);
        }
        self.root.children = self.root.children.iter().map(|c| m(*c)).collect();
        for e in &mut self.edges {
            e.eid = m(e.eid);
            e.from = m(e.from);
            e.to = m(e.to);
            e.left.0 = m(e.left.0);
            e.right.0 = m(e.right.0);
        }
        self.reindex();
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

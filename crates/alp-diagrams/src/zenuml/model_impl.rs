//! `DiagramModel` for [`Zenuml`]: elements, properties, validation and id remapping.

use super::model::{Item, ItemKind, Zenuml};
use super::syntax::{takes_cond, unquote};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::{Diagnostic, Severity};
use std::any::Any;
use std::collections::{HashMap, HashSet};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The element kinds of a ZenUML diagram.
pub mod kinds {
    /// A participant.
    pub const PARTICIPANT: &str = "participant";
    /// A message (an edge): sync, async, `new` or `return`.
    pub const MESSAGE: &str = "message";
    /// A fragment (`if`, `while`, `opt`, ...).
    pub const FRAGMENT: &str = "fragment";
    /// A further branch of a fragment (`else`, `catch`, `finally`).
    pub const BRANCH: &str = "branch";
}

/// The text a message or fragment shows and edits in place; `None` when it has no text.
pub fn label_value(it: &Item) -> Option<String> {
    match &it.kind {
        ItemKind::Sync(m) => Some(format!("{}{}", m.method, m.args.as_ref().map_or_else(String::new, |a| format!("({a})")))),
        ItemKind::Async(a) => Some(a.text.clone()),
        ItemKind::Create(c) => Some(c.args.clone().unwrap_or_default()),
        ItemKind::Return(r) => Some(r.expr.clone()),
        ItemKind::Open(f) if takes_cond(&f.kw) => Some(f.cond.clone().unwrap_or_default()),
        ItemKind::Branch(b) if b.word.needs_cond() || b.word == super::model::BranchWord::Catch => {
            Some(b.cond.clone().unwrap_or_default())
        }
        _ => None,
    }
}

/// The kind string of an item that is an element.
pub fn item_kind_name(kind: &ItemKind) -> Option<&'static str> {
    match kind {
        ItemKind::Sync(_) | ItemKind::Async(_) | ItemKind::Create(_) | ItemKind::Return(_) => {
            Some(kinds::MESSAGE)
        }
        ItemKind::Open(_) => Some(kinds::FRAGMENT),
        ItemKind::Branch(_) => Some(kinds::BRANCH),
        _ => None,
    }
}

impl Zenuml {
    /// The type id of this diagram.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("zenuml")
    }

    /// The message type of an item: `sync`, `async`, `create` or `return`.
    pub fn message_type(kind: &ItemKind) -> Option<&'static str> {
        match kind {
            ItemKind::Sync(_) => Some("sync"),
            ItemKind::Async(_) => Some("async"),
            ItemKind::Create(_) => Some("create"),
            ItemKind::Return(_) => Some("return"),
            _ => None,
        }
    }
}

impl DiagramModel for Zenuml {
    fn kind_id(&self) -> DiagramTypeId {
        Zenuml::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let scopes = self.fragment_scopes();
        let mut out = Vec::with_capacity(self.items.len() + self.participants.len());
        let mut ord: HashMap<&'static str, u32> = HashMap::new();
        let mut parallel: HashMap<(usize, usize), u32> = HashMap::new();
        for (i, it) in self.items.iter().enumerate() {
            let Some(name) = item_kind_name(&it.kind) else {
                continue;
            };
            let o = ord.entry(name).or_insert(0);
            let ordinal = *o;
            *o += 1;
            let parent = scopes.get(i).copied().flatten().map(|o| self.items[o].eid);
            let mut key = format!("{name}#{ordinal}");
            let mut ends = None;
            if let Some(Some((a, b))) = self.ends.get(i) {
                let k = parallel.entry((*a, *b)).or_insert(0);
                key = format!("{}\u{2192}{}#{}", self.participants[*a].name, self.participants[*b].name, k);
                *k += 1;
                ends = Some((self.participants[*a].eid, self.participants[*b].eid));
            }
            out.push(ElementRef {
                id: it.eid,
                kind: ElementKind::new(name),
                mermaid_id: None,
                label: label_value(it).unwrap_or_default(),
                parent,
                ends,
                layout_key: key,
                ordinal,
                is_container: matches!(it.kind, ItemKind::Open(_)),
            });
        }
        for (n, part) in self.participants.iter().enumerate() {
            out.push(ElementRef {
                id: part.eid,
                kind: ElementKind::new(kinds::PARTICIPANT),
                mermaid_id: Some(part.name.clone()),
                label: part.label().to_owned(),
                parent: None,
                ends: None,
                layout_key: part.name.clone(),
                ordinal: n as u32,
                is_container: false,
            });
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(p) = self.participant_by_eid(id) {
            let part = &self.participants[p];
            return match key {
                "id" | "name" => Some(s(unquote(&part.name))),
                "label" => Some(s(part.label())),
                "alias" => Some(s(part.alias.as_deref().map_or("", unquote))),
                "type" => Some(s(part.annot.as_deref().unwrap_or(""))),
                "stereotype" | "width" => {
                    let decl = self.items.iter().find_map(|it| match &it.kind {
                        ItemKind::Decl(d) if d.name == part.name => Some(d),
                        _ => None,
                    });
                    let text = match (key, decl) {
                        ("width", Some(d)) => d.width.as_deref().unwrap_or(""),
                        (_, Some(d)) => d.stereo.as_deref().map_or("", |t| t.trim_start_matches("<<").trim_end_matches(">>")),
                        _ => "",
                    };
                    Some(s(text))
                }
                _ => None,
            };
        }
        let i = self.item_by_eid(id)?;
        let it = &self.items[i];
        let end_name = |pick: fn((usize, usize)) -> usize| {
            let (a, b) = self.ends.get(i).copied().flatten()?;
            let p = &self.participants[pick((a, b))];
            Some(s(if p.is_starter() { "" } else { unquote(&p.name) }))
        };
        match (&it.kind, key) {
            (_, "label") => label_value(it).map(|l| s(&l)),
            (ItemKind::Sync(m), "method") => Some(s(&m.method)),
            (ItemKind::Sync(m), "args") => Some(s(m.args.as_deref().unwrap_or(""))),
            (ItemKind::Create(c), "args") => Some(s(c.args.as_deref().unwrap_or(""))),
            (ItemKind::Sync(m), "assign") => Some(s(m.assign.as_ref().map_or("", |a| &a.var))),
            (ItemKind::Create(c), "assign") => Some(s(c.assign.as_ref().map_or("", |a| &a.var))),
            (ItemKind::Sync(m), "assign_type") => Some(s(m.assign.as_ref().and_then(|a| a.ty.as_deref()).unwrap_or(""))),
            (ItemKind::Create(c), "assign_type") => Some(s(c.assign.as_ref().and_then(|a| a.ty.as_deref()).unwrap_or(""))),
            (ItemKind::Sync(_) | ItemKind::Async(_) | ItemKind::Create(_) | ItemKind::Return(_), "from") => end_name(|e| e.0),
            (ItemKind::Sync(_) | ItemKind::Async(_) | ItemKind::Create(_) | ItemKind::Return(_), "to") => end_name(|e| e.1),
            (k, "kind") => Self::message_type(k).map(s),
            (ItemKind::Open(f), "type") => Some(s(&f.kw)),
            (ItemKind::Branch(b), "type") => Some(s(b.word.text())),
            _ => None,
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        (key == "availability").then(|| s("plugin"))
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        if self.participants.is_empty() && self.items.is_empty() {
            out.push(Diagnostic::new(
                Severity::Warning,
                self.header.clone(),
                "empty-diagram",
                "Nothing to draw yet: add a participant or a message.",
            ));
        }
        let mut seen: HashSet<&str> = HashSet::new();
        for it in &self.items {
            if let ItemKind::Decl(d) = &it.kind {
                if !seen.insert(d.name.as_str()) {
                    out.push(Diagnostic::new(
                        Severity::Warning,
                        it.span.clone(),
                        "duplicate-participant",
                        format!("`{}` is declared twice; only the first declaration counts.", d.name),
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
        let m = |id: ElementId| map.get(&id).copied().unwrap_or(id);
        for it in &mut self.items {
            it.eid = m(it.eid);
        }
        for p in &mut self.participants {
            p.eid = m(p.eid);
        }
        self.next_eid = self
            .items
            .iter()
            .map(|i| i.eid.0)
            .chain(self.participants.iter().map(|p| p.eid.0))
            .max()
            .unwrap_or(0);
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

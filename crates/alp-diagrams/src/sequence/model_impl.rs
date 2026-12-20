//! `DiagramModel` for [`Sequence`]: elements, properties, validation and id remapping.

use super::model::{Act, ItemKind, Place, Sequence};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::{Diagnostic, Severity};
use std::any::Any;
use std::collections::HashMap;

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The element kinds of a Sequence diagram.
pub mod kinds {
    /// A participant or actor.
    pub const PARTICIPANT: &str = "participant";
    /// A message (an edge).
    pub const MESSAGE: &str = "message";
    /// A note.
    pub const NOTE: &str = "note";
    /// A fragment (`loop`, `alt`, …).
    pub const FRAGMENT: &str = "fragment";
    /// A further branch of a fragment.
    pub const BRANCH: &str = "branch";
    /// A box group.
    pub const BOX: &str = "box";
    /// A statement that is not an element (`autonumber`, `title`, `link`, `create`, `destroy`),
    /// named by its `type` property. Adding one never selects anything.
    pub const STATEMENT: &str = "statement";
}

impl Sequence {
    /// The type id of this diagram.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("sequence")
    }

    /// The kind string of an item that is an element.
    pub fn item_kind_name(kind: &ItemKind) -> Option<&'static str> {
        match kind {
            ItemKind::Message(_) => Some(kinds::MESSAGE),
            ItemKind::Note(_) => Some(kinds::NOTE),
            ItemKind::Open(_) => Some(kinds::FRAGMENT),
            ItemKind::Branch(_) => Some(kinds::BRANCH),
            _ => None,
        }
    }

    /// The inspector text of a participant's type: `participant`, `actor` or a `@{}` type.
    pub fn type_value(&self, p: usize) -> &str {
        let part = &self.participants[p];
        match &part.ptype {
            Some(t) => t,
            None if part.actor => "actor",
            None => "participant",
        }
    }
}

impl DiagramModel for Sequence {
    fn kind_id(&self) -> DiagramTypeId {
        Sequence::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let scopes = self.scopes();
        let mut out = Vec::with_capacity(self.items.len() + self.participants.len());
        let mut ord: HashMap<&'static str, u32> = HashMap::new();
        let mut parallel: HashMap<(usize, usize), u32> = HashMap::new();
        let mut next = |name: &'static str| {
            let o = ord.entry(name).or_insert(0);
            *o += 1;
            *o - 1
        };
        for (i, it) in self.items.iter().enumerate() {
            let Some(name) = Self::item_kind_name(&it.kind) else {
                continue;
            };
            let ordinal = next(name);
            let parent = scopes
                .get(i)
                .copied()
                .flatten()
                .and_then(|o| match self.items[o].kind {
                    ItemKind::Open(_) => Some(self.items[o].eid),
                    _ => None,
                });
            let (mut label, mut ends, mut key) = (String::new(), None, format!("{name}#{ordinal}"));
            let mut container = false;
            match &it.kind {
                ItemKind::Message(m) => {
                    label.clone_from(&m.text);
                    let k = parallel.entry((m.from, m.to)).or_insert(0);
                    key = format!("{}\u{2192}{}#{}", self.participants[m.from].id, self.participants[m.to].id, k);
                    *k += 1;
                    ends = Some((self.participants[m.from].eid, self.participants[m.to].eid));
                }
                ItemKind::Note(n) => label.clone_from(&n.text),
                ItemKind::Open(f) => {
                    label.clone_from(&f.label);
                    container = true;
                }
                ItemKind::Branch(b) => label.clone_from(&b.label),
                _ => {}
            }
            out.push(ElementRef {
                id: it.eid,
                kind: ElementKind::new(name),
                mermaid_id: None,
                label,
                parent,
                ends,
                layout_key: key,
                ordinal,
                is_container: container,
            });
        }
        for (n, &p) in self.order.iter().enumerate() {
            let part = &self.participants[p];
            out.push(ElementRef {
                id: part.eid,
                kind: ElementKind::new(kinds::PARTICIPANT),
                mermaid_id: Some(part.id.clone()),
                label: part.label().to_owned(),
                parent: part.box_idx.and_then(|b| self.boxes.get(b)).map(|b| b.eid),
                ends: None,
                layout_key: part.id.clone(),
                ordinal: n as u32,
                is_container: false,
            });
        }
        for (n, b) in self.boxes.iter().enumerate() {
            out.push(ElementRef {
                id: b.eid,
                kind: ElementKind::new(kinds::BOX),
                mermaid_id: None,
                label: b.label.clone(),
                parent: None,
                ends: None,
                layout_key: format!("box#{n}"),
                ordinal: n as u32,
                is_container: true,
            });
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(p) = self.participant_by_eid(id) {
            let part = &self.participants[p];
            return match key {
                "id" => Some(s(&part.id)),
                "label" => Some(s(&alp_mermaid_common::entities::decode_entities(part.label()))),
                "alias" => Some(s(&alp_mermaid_common::entities::decode_entities(part.alias.as_deref().unwrap_or("")))),
                "type" => Some(s(self.type_value(p))),
                _ => None,
            };
        }
        if let Some(b) = self.box_by_eid(id) {
            let bd = &self.boxes[b];
            return match key {
                "label" => Some(s(&alp_mermaid_common::entities::decode_entities(&bd.label))),
                "color" => Some(s(bd.color.as_deref().unwrap_or(""))),
                _ => None,
            };
        }
        let it = &self.items[self.item_by_eid(id)?];
        let name = |p: usize| s(&self.participants[p].id);
        match (&it.kind, key) {
            (ItemKind::Message(m), "label") => Some(s(&alp_mermaid_common::entities::decode_entities(&m.text))),
            (ItemKind::Message(m), "arrow") => Some(s(m.arrow.token)),
            (ItemKind::Message(m), "activate") => Some(s(m.act.text())),
            (ItemKind::Message(m), "from_central") => Some(PropValue::Bool(m.from_c)),
            (ItemKind::Message(m), "to_central") => Some(PropValue::Bool(m.to_c)),
            (ItemKind::Message(m), "from") => Some(name(m.from)),
            (ItemKind::Message(m), "to") => Some(name(m.to)),
            (ItemKind::Note(n), "label") => Some(s(&alp_mermaid_common::entities::decode_entities(&n.text))),
            (ItemKind::Note(n), "placement") => Some(s(n.place.text())),
            (ItemKind::Note(n), "participant") => Some(name(n.p1)),
            (ItemKind::Note(n), "participant2") => {
                Some(n.p2.map_or_else(|| s(""), name))
            }
            (ItemKind::Open(f), "label") => Some(s(&alp_mermaid_common::entities::decode_entities(&f.label))),
            (ItemKind::Open(f), "type") => Some(s(f.kind)),
            (ItemKind::Branch(b), "label") => Some(s(&alp_mermaid_common::entities::decode_entities(&b.label))),
            _ => None,
        }
    }

    fn diagram_property(&self, _key: &str) -> Option<PropValue> {
        None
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
        for b in &mut self.boxes {
            b.eid = m(b.eid);
        }
        self.next_eid = self
            .items
            .iter()
            .map(|i| i.eid.0)
            .chain(self.participants.iter().map(|p| p.eid.0))
            .chain(self.boxes.iter().map(|b| b.eid.0))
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

/// The note placements as inspector choices.
pub fn place_from(text: &str) -> Option<Place> {
    match text {
        "left of" => Some(Place::Left),
        "right of" => Some(Place::Right),
        "over" => Some(Place::Over),
        _ => None,
    }
}

/// The activation marker from its inspector text.
pub fn act_from(text: &str) -> Option<Act> {
    match text {
        "" => Some(Act::None),
        "+" => Some(Act::Plus),
        "-" => Some(Act::Minus),
        _ => None,
    }
}

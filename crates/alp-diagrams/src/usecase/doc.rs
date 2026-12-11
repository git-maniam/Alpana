//! The parsed document ([`Usecase`]) and its [`DiagramModel`] implementation: element listing,
//! property reads, id remapping.

use super::model::{
    Acc, Boundary, ClassAssign, ClassDef, Dir, EKind, Entity, IdRef, Json, MetaAssign, Note,
    Relation, Shape, StyleStmt,
};
use alp_core::{
    DiagramModel, DiagramTypeId, ElementId, ElementKind, ElementRef, ModelCommand, ModelError,
    PropValue, SerializeStyle, SpanMap,
};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::entities::decode_entities;
use alp_mermaid_common::Diagnostic;
use indexmap::IndexMap;
use std::any::Any;
use std::collections::HashMap;

/// The parsed document.
#[derive(Debug, Clone, Default)]
pub struct Usecase {
    /// `direction`.
    pub direction: Option<Dir>,
    /// The `direction` statement.
    pub direction_stmt: Option<Span>,
    /// The header keyword.
    pub header_span: Span,
    /// `accTitle`.
    pub acc_title: Option<Acc>,
    /// `accDescr`.
    pub acc_descr: Option<Acc>,
    /// Actors and use cases by id, in element order.
    pub entities: IndexMap<String, Entity>,
    /// Boundaries in element order.
    pub boundaries: Vec<Boundary>,
    /// Notes in element order.
    pub notes: Vec<Note>,
    /// JSON tables in element order.
    pub jsons: Vec<Json>,
    /// Relationships in element order.
    pub rels: Vec<Relation>,
    /// `classDef` statements.
    pub class_defs: Vec<ClassDef>,
    /// `class` statements.
    pub class_assigns: Vec<ClassAssign>,
    /// `style` statements.
    pub styles: Vec<StyleStmt>,
    /// Folded `Id@{ ... }` statements.
    pub meta_assigns: Vec<MetaAssign>,
    /// Every written id (parser output, used by renames).
    pub refs: Vec<IdRef>,
    /// Element to statement spans.
    pub span_map: SpanMap,
}

/// A located element.
pub enum Found<'a> {
    /// Actor or use case.
    Entity(&'a Entity),
    /// Boundary.
    Boundary(&'a Boundary),
    /// Note.
    Note(&'a Note),
    /// JSON table.
    Json(&'a Json),
    /// Relationship.
    Rel(&'a Relation),
}

/// Words that cannot be ids because the lexer reads them as keywords.
pub const RESERVED: &[&str] = &[
    "actor",
    "systemBoundary",
    "end",
    "direction",
    "TD",
    "TB",
    "BT",
    "LR",
    "RL",
    "note",
    "for",
    "json",
    "classDef",
    "class",
    "style",
    "include",
    "extend",
    "true",
    "false",
    "allowmixing",
    "newpage",
    "package",
    "rectangle",
    "skinparam",
];

/// True for `[A-Za-z0-9_]+` that is not a keyword.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !RESERVED.iter().any(|r| r.eq_ignore_ascii_case(s))
}

impl Usecase {
    /// An empty diagram.
    pub fn new() -> Self {
        Self::default()
    }

    /// The element with this id.
    pub fn find(&self, id: ElementId) -> Option<Found<'_>> {
        if let Some(e) = self.entities.values().find(|e| e.eid == id) {
            return Some(Found::Entity(e));
        }
        if let Some(b) = self.boundaries.iter().find(|b| b.eid == id) {
            return Some(Found::Boundary(b));
        }
        if let Some(n) = self.notes.iter().find(|n| n.eid == id) {
            return Some(Found::Note(n));
        }
        if let Some(j) = self.jsons.iter().find(|j| j.eid == id) {
            return Some(Found::Json(j));
        }
        self.rels.iter().find(|r| r.eid == id).map(Found::Rel)
    }

    /// The element id of a Mermaid id (entity, boundary or JSON table).
    pub fn eid_of(&self, id: &str) -> Option<ElementId> {
        self.entities
            .get(id)
            .map(|e| e.eid)
            .or_else(|| self.boundaries.iter().find(|b| b.id == id).map(|b| b.eid))
            .or_else(|| self.jsons.iter().find(|j| j.id == id).map(|j| j.eid))
    }

    /// True when `id` names an entity, boundary, JSON table or edge.
    pub fn id_taken(&self, id: &str) -> bool {
        self.entities.contains_key(id)
            || self.boundaries.iter().any(|b| b.id == id)
            || self.jsons.iter().any(|j| j.id == id)
            || self.rels.iter().any(|r| r.id.as_deref() == Some(id))
    }

    /// The next free element id and order value, for elements created by commands.
    pub fn next_counters(&self) -> (u64, u64) {
        let (mut eid, mut ord) = (0, 0);
        let mut see = |e: ElementId, o: u64| {
            eid = eid.max(e.0);
            ord = ord.max(o);
        };
        self.entities.values().for_each(|e| see(e.eid, e.ord));
        self.boundaries.iter().for_each(|e| see(e.eid, e.ord));
        self.notes.iter().for_each(|e| see(e.eid, e.ord));
        self.jsons.iter().for_each(|e| see(e.eid, e.ord));
        self.rels.iter().for_each(|e| see(e.eid, e.ord));
        (eid + 1, ord + 1)
    }

    /// Classes of an id: inline marks, then `class` statements, without repeats.
    pub fn classes_of(&self, id: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let marks: &[String] = if let Some(e) = self.entities.get(id) {
            &e.marks
        } else if let Some(b) = self.boundaries.iter().find(|b| b.id == id) {
            &b.marks
        } else if let Some(j) = self.jsons.iter().find(|j| j.id == id) {
            &j.marks
        } else {
            &[]
        };
        let assigned = self
            .class_assigns
            .iter()
            .filter(|a| a.targets.iter().any(|t| t == id))
            .flat_map(|a| a.classes.iter());
        for c in marks.iter().chain(assigned) {
            if !out.contains(c) {
                out.push(c.clone());
            }
        }
        out
    }

    /// `style` declarations for an id.
    pub fn styles_of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a StyleStmt> + 'a {
        self.styles.iter().filter(move |s| s.target == id)
    }

    /// The layout key of the relation at `index`.
    pub fn rel_key(&self, index: usize) -> String {
        let r = &self.rels[index];
        if let Some(id) = &r.id {
            return id.clone();
        }
        let k = self.rels[..index]
            .iter()
            .filter(|o| o.id.is_none() && o.from == r.from && o.to == r.to)
            .count();
        format!("{}\u{2192}{}#{k}", r.from, r.to)
    }

    /// The layout key of the note at `index`.
    pub fn note_key(&self, index: usize) -> String {
        let n = &self.notes[index];
        let k = self.notes[..index]
            .iter()
            .filter(|o| o.target == n.target)
            .count();
        format!("note:{}#{k}", n.target)
    }

    /// Members of a boundary, in element order.
    pub fn members<'a>(&'a self, boundary: &'a str) -> impl Iterator<Item = &'a Entity> + 'a {
        self.entities
            .values()
            .filter(move |e| e.parent.as_deref() == Some(boundary))
    }

    /// Rebuild the element-to-span map.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for e in self.entities.values() {
            let span = e
                .occs
                .iter()
                .find(|o| o.declares)
                .or(e.occs.first())
                .map(|o| o.stmt.clone());
            m.insert(e.eid, span.unwrap_or(0..0));
        }
        self.boundaries.iter().for_each(|b| {
            m.insert(b.eid, b.block.clone());
        });
        self.notes.iter().for_each(|n| {
            m.insert(n.eid, n.stmt.clone());
        });
        self.jsons.iter().for_each(|j| {
            m.insert(j.eid, j.stmt.clone());
        });
        self.rels.iter().for_each(|r| {
            m.insert(r.eid, r.stmt.clone());
        });
        self.span_map = SpanMap { spans: m };
    }

    /// Assign element ids `1..` in element order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut order: Vec<(u64, u8, usize)> = Vec::new();
        order.extend(self.entities.values().enumerate().map(|(i, e)| (e.ord, 0, i)));
        order.extend(self.boundaries.iter().enumerate().map(|(i, e)| (e.ord, 1, i)));
        order.extend(self.notes.iter().enumerate().map(|(i, e)| (e.ord, 2, i)));
        order.extend(self.jsons.iter().enumerate().map(|(i, e)| (e.ord, 3, i)));
        order.extend(self.rels.iter().enumerate().map(|(i, e)| (e.ord, 4, i)));
        order.sort_unstable();
        for (n, (_, kind, i)) in order.into_iter().enumerate() {
            let id = ElementId(n as u64 + 1);
            match kind {
                0 => {
                    if let Some((_, e)) = self.entities.get_index_mut(i) {
                        e.eid = id;
                    }
                }
                1 => self.boundaries[i].eid = id,
                2 => self.notes[i].eid = id,
                3 => self.jsons[i].eid = id,
                _ => self.rels[i].eid = id,
            }
        }
        self.rebuild_span_map();
    }

    fn sorted_refs(&self) -> Vec<(u64, u8, ElementRef)> {
        let mut out = Vec::new();
        let (mut actors, mut cases) = (0u32, 0u32);
        for e in self.entities.values() {
            let (name, n) = match e.kind {
                EKind::Actor => ("actor", &mut actors),
                EKind::UseCase => ("usecase", &mut cases),
            };
            out.push((
                e.ord,
                0,
                ElementRef {
                    id: e.eid,
                    kind: ElementKind::new(name),
                    mermaid_id: Some(e.id.clone()),
                    label: decode_entities(&e.label.text),
                    parent: e
                        .parent
                        .as_deref()
                        .and_then(|p| self.boundaries.iter().find(|b| b.id == p))
                        .map(|b| b.eid),
                    ends: None,
                    layout_key: e.id.clone(),
                    ordinal: *n,
                    is_container: false,
                },
            ));
            *n += 1;
        }
        for (i, b) in (0u32..).zip(&self.boundaries) {
            out.push((
                b.ord,
                0,
                ElementRef {
                    id: b.eid,
                    kind: ElementKind::new("boundary"),
                    mermaid_id: Some(b.id.clone()),
                    label: decode_entities(&b.label.text),
                    parent: None,
                    ends: None,
                    layout_key: b.id.clone(),
                    ordinal: i,
                    is_container: true,
                },
            ));
        }
        for (i, n) in self.notes.iter().enumerate() {
            out.push((
                n.ord,
                0,
                ElementRef {
                    id: n.eid,
                    kind: ElementKind::new("note"),
                    mermaid_id: None,
                    label: decode_entities(&n.label.text),
                    parent: None,
                    ends: None,
                    layout_key: self.note_key(i),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        for (i, j) in (0u32..).zip(&self.jsons) {
            out.push((
                j.ord,
                0,
                ElementRef {
                    id: j.eid,
                    kind: ElementKind::new("json"),
                    mermaid_id: Some(j.id.clone()),
                    label: j.id.clone(),
                    parent: None,
                    ends: None,
                    layout_key: j.id.clone(),
                    ordinal: i,
                    is_container: false,
                },
            ));
        }
        for (i, r) in self.rels.iter().enumerate() {
            let ends = match (self.eid_of(&r.from), self.eid_of(&r.to)) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => None,
            };
            out.push((
                r.ord,
                1,
                ElementRef {
                    id: r.eid,
                    kind: ElementKind::new("relation"),
                    mermaid_id: r.id.clone(),
                    label: r
                        .label
                        .as_ref()
                        .map(|l| decode_entities(&l.text))
                        .unwrap_or_default(),
                    parent: None,
                    ends,
                    layout_key: self.rel_key(i),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        // Element order is the canonical text order, so it survives a round trip however the
        // original text was arranged.
        let is_top = |e: &&Entity| {
            e.parent
                .as_ref()
                .is_none_or(|p| !self.boundaries.iter().any(|b| &b.id == p))
        };
        let mut canon: Vec<ElementId> = Vec::new();
        for kind in [EKind::Actor, EKind::UseCase] {
            canon.extend(
                self.entities
                    .values()
                    .filter(is_top)
                    .filter(|e| e.kind == kind)
                    .map(|e| e.eid),
            );
        }
        for b in &self.boundaries {
            canon.push(b.eid);
            canon.extend(self.members(&b.id).map(|e| e.eid));
        }
        canon.extend(self.notes.iter().map(|e| e.eid));
        canon.extend(self.jsons.iter().map(|e| e.eid));
        canon.extend(self.rels.iter().map(|e| e.eid));
        let pos: HashMap<ElementId, usize> =
            canon.iter().enumerate().map(|(i, e)| (*e, i)).collect();
        out.sort_by_key(|(_, _, r)| pos.get(&r.id).copied().unwrap_or(usize::MAX));
        out
    }
}

fn s(v: impl Into<String>) -> Option<PropValue> {
    Some(PropValue::Str(v.into()))
}

fn opt(v: &Option<String>) -> Option<PropValue> {
    v.as_ref().map(|x| PropValue::Str(x.clone()))
}

fn entity_prop(m: &Usecase, e: &Entity, key: &str) -> Option<PropValue> {
    match key {
        "id" => s(&e.id),
        "label" => s(decode_entities(&e.label.text)),
        "markdown" => Some(PropValue::Bool(e.label.markdown)),
        "variant" if e.kind == EKind::Actor => s(if e.icon.is_some() {
            "icon"
        } else {
            e.actor_type.as_str()
        }),
        "icon" if e.kind == EKind::Actor => opt(&e.icon),
        "business" => Some(PropValue::Bool(e.business)),
        "shape" if e.kind == EKind::UseCase => s(match e.shape {
            Shape::Ellipse => "ellipse",
            Shape::Rect => "rect",
        }),
        "stereotype" => opt(&e.stereotype),
        "classes" => s(e.marks.join(" ")),
        "parent" => e.parent.as_deref().and_then(|p| m.eid_of(p)).map(|i| PropValue::Int(i.0 as i64)),
        _ => None,
    }
}

impl DiagramModel for Usecase {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("usecase")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        self.sorted_refs().into_iter().map(|(_, _, r)| r).collect()
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        match self.find(id)? {
            Found::Entity(e) => entity_prop(self, e, key),
            Found::Boundary(b) => match key {
                "id" => s(&b.id),
                "label" | "title" => s(decode_entities(&b.label.text)),
                "markdown" => Some(PropValue::Bool(b.label.markdown)),
                "type" => s(b.btype.as_str()),
                "classes" => s(b.marks.join(" ")),
                _ => None,
            },
            Found::Note(n) => match key {
                "label" => s(decode_entities(&n.label.text)),
                "markdown" => Some(PropValue::Bool(n.label.markdown)),
                "target" => s(&n.target),
                _ => None,
            },
            Found::Json(j) => match key {
                "id" => s(&j.id),
                "json" => s(&j.raw),
                "classes" => s(j.marks.join(" ")),
                _ => None,
            },
            Found::Rel(r) => match key {
                "id" => opt(&r.id),
                "kind" => s(r.kind.as_str()),
                "arrow" => s(r.arrow.as_str()),
                "label" => s(r
                    .label
                    .as_ref()
                    .map(|l| decode_entities(&l.text))
                    .unwrap_or_default()),
                "markdown" => Some(PropValue::Bool(
                    r.label.as_ref().is_some_and(|l| l.markdown),
                )),
                "min_len" => Some(PropValue::Int(i64::from(r.minlen))),
                "animation" => s(r.anim.as_str()),
                _ => None,
            },
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => s(self.direction.unwrap_or(Dir::LR).as_str()),
            "acc_title" => self.acc_title.as_ref().and_then(|a| s(&a.text)),
            "acc_descr" => self.acc_descr.as_ref().and_then(|a| s(&a.text)),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let refs = self.sorted_refs();
        let map: HashMap<ElementId, ElementId> =
            refs.iter().map(|(_, _, r)| (r.id, choose(r))).collect();
        let to = |old: ElementId| map.get(&old).copied().unwrap_or(old);
        self.entities.values_mut().for_each(|e| e.eid = to(e.eid));
        self.boundaries.iter_mut().for_each(|e| e.eid = to(e.eid));
        self.notes.iter_mut().for_each(|e| e.eid = to(e.eid));
        self.jsons.iter_mut().for_each(|e| e.eid = to(e.eid));
        self.rels.iter_mut().for_each(|e| e.eid = to(e.eid));
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

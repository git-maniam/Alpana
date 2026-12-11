//! The ER model: entities, relationships and subgraphs with every source span the planner needs.
//!
//! Span conventions: all spans are absolute byte offsets into the text the model was parsed
//! from. A statement span runs from its first token to its last, without the line break and
//! without a trailing comment. The model is only edited through [`super::edits::apply`], which
//! keeps the structure valid but does not keep the spans up to date: the planner always works
//! on a freshly parsed model.

use super::attr::Attribute;
use super::syntax::{Card, Dir, Op};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::Diagnostic;
use indexmap::IndexMap;
use std::any::Any;
use std::collections::HashMap;

/// CST node kinds of the ER parser.
pub mod nk {
    use super::NodeKind;
    /// `erDiagram`.
    pub const HEADER: NodeKind = NodeKind(1);
    /// An entity statement (name, alias, classes, attribute block).
    pub const ENTITY: NodeKind = NodeKind(2);
    /// A relationship statement.
    pub const REL: NodeKind = NodeKind(3);
    /// A `subgraph … end` block; its children are the statements inside.
    pub const SUBGRAPH: NodeKind = NodeKind(4);
    /// `direction LR`.
    pub const DIRECTION: NodeKind = NodeKind(5);
    /// `classDef`, `class` and `style` statements.
    pub const STYLING: NodeKind = NodeKind(6);
    /// `accTitle` and `accDescr`, kept verbatim.
    pub const ACC: NodeKind = NodeKind(7);
    /// A statement that could not be understood, kept verbatim.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// One place an entity is named: the name token and the statement around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The name token, quotes included.
    pub span: Span,
    /// The statement the token is in.
    pub stmt: Span,
}

/// `{ … }` of an entity statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttrBlock {
    /// The whole statement (`NAME[alias]:::c { … }`).
    pub stmt: Span,
    /// The `{`.
    pub open: Span,
    /// The `}`.
    pub close: Span,
}

/// `[alias]` of an entity statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasSite {
    /// `[`, the alias and `]`.
    pub bracket: Span,
    /// The alias token between the brackets (quotes included).
    pub inner: Span,
}

/// An entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over all elements.
    pub seq: u32,
    /// The name (the Mermaid id), without quotes.
    pub name: String,
    /// The alias shown instead of the name; the first one in the source wins (Mermaid).
    pub alias: Option<String>,
    /// Every `[alias]` in the source, so that a removal can delete them all.
    pub alias_sites: Vec<AliasSite>,
    /// Classes from `:::a,b` marks, in order, without duplicates.
    pub classes: Vec<String>,
    /// Attributes of all blocks, in order.
    pub attrs: Vec<Attribute>,
    /// The `{ … }` blocks, in order.
    pub blocks: Vec<AttrBlock>,
    /// Enclosing subgraph.
    pub parent: Option<String>,
    /// Every mention of the name, in source order.
    pub mentions: Vec<Mention>,
    /// Statements that only declare this entity (no relationship).
    pub decls: Vec<Span>,
}

impl Entity {
    /// A new entity with no source.
    pub fn new(name: &str) -> Entity {
        Entity {
            eid: ElementId(0),
            seq: 0,
            name: name.to_owned(),
            alias: None,
            alias_sites: Vec::new(),
            classes: Vec::new(),
            attrs: Vec::new(),
            blocks: Vec::new(),
            parent: None,
            mentions: Vec::new(),
            decls: Vec::new(),
        }
    }

    /// The text drawn in the title: the alias, else the name.
    pub fn display(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

/// One end of a relationship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct End {
    /// Entity name or subgraph id.
    pub name: String,
    /// True when `name` is a subgraph that was complete at this point of the source.
    pub sub: bool,
}

/// Spans of a relationship statement.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RelSpans {
    /// The whole statement.
    pub stmt: Span,
    /// The first name token.
    pub from: Span,
    /// The second name token.
    pub to: Span,
    /// From the start of the left cardinality to the end of the right one.
    pub op: Span,
    /// The label token, quotes included.
    pub label: Span,
}

/// A relationship between two entities or subgraphs.
#[derive(Debug, Clone, PartialEq)]
pub struct Relationship {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over all elements.
    pub seq: u32,
    /// First end.
    pub from: End,
    /// Second end.
    pub to: End,
    /// Cardinalities and line.
    pub op: Op,
    /// The label without quotes (may be empty).
    pub label: String,
    /// The subgraph the statement is written in.
    pub scope: Option<String>,
    /// Source spans.
    pub spans: RelSpans,
}

/// Spans of a subgraph.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubSpans {
    /// `subgraph id [title]`.
    pub header: Span,
    /// The id token, quotes included.
    pub id: Span,
    /// `[title]`, brackets included.
    pub bracket: Option<Span>,
    /// What is between the brackets.
    pub title_inner: Option<Span>,
    /// The `end` keyword.
    pub end_kw: Span,
    /// From `subgraph` to `end`.
    pub block: Span,
}

/// A subgraph.
#[derive(Debug, Clone, PartialEq)]
pub struct Subgraph {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over all elements.
    pub seq: u32,
    /// The id, without quotes.
    pub name: String,
    /// The explicit `[title]`; the id is shown when absent.
    pub title: Option<String>,
    /// Enclosing subgraph.
    pub parent: Option<String>,
    /// Direction from the last `direction` statement inside.
    pub direction: Option<Dir>,
    /// Source spans.
    pub spans: SubSpans,
}

impl Subgraph {
    /// A new subgraph with no source.
    pub fn new(name: &str) -> Subgraph {
        Subgraph {
            eid: ElementId(0),
            seq: 0,
            name: name.to_owned(),
            title: None,
            parent: None,
            direction: None,
            spans: SubSpans::default(),
        }
    }

    /// The text drawn in the title.
    pub fn display(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }
}

/// A `direction` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirStmt {
    /// The statement.
    pub stmt: Span,
    /// The value token.
    pub value: Span,
    /// The subgraph it is in; `None` for the diagram.
    pub scope: Option<String>,
    /// The value.
    pub dir: Dir,
}

/// `classDef a,b css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    /// Class names.
    pub names: Vec<String>,
    /// The CSS text.
    pub css: String,
    /// The statement.
    pub span: Span,
}

/// `class a,b name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassAssign {
    /// Targets (entity names or subgraph ids) with their spans.
    pub targets: Vec<(String, Span)>,
    /// The class.
    pub class: String,
    /// The statement.
    pub span: Span,
}

/// `style a css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleStmt {
    /// The target with its span.
    pub target: (String, Span),
    /// The CSS text.
    pub css: String,
    /// The statement.
    pub span: Span,
}

/// A statement kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passthrough {
    /// The lines of the statement, trimmed.
    pub lines: Vec<String>,
    /// The statement.
    pub span: Span,
    /// The subgraph it is in.
    pub scope: Option<String>,
}

/// An ER diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Er {
    /// The `erDiagram` token.
    pub header_span: Span,
    /// The diagram direction (last top-level `direction`).
    pub direction: Option<Dir>,
    /// Entities by name, in creation order.
    pub entities: IndexMap<String, Entity>,
    /// Relationships in source order.
    pub relationships: Vec<Relationship>,
    /// Subgraphs in header order.
    pub subgraphs: Vec<Subgraph>,
    /// Every `direction` statement.
    pub dirs: Vec<DirStmt>,
    /// `classDef` statements.
    pub class_defs: Vec<ClassDef>,
    /// `class` statements.
    pub class_assigns: Vec<ClassAssign>,
    /// `style` statements.
    pub styles: Vec<StyleStmt>,
    /// Statements kept verbatim.
    pub passthrough: Vec<Passthrough>,
    /// Element to statement spans.
    pub span_map: SpanMap,
    /// Next creation number.
    pub next_seq: u32,
}

impl Default for Er {
    fn default() -> Self {
        Er::new()
    }
}

impl Er {
    /// An empty diagram.
    pub fn new() -> Er {
        Er {
            header_span: 0..0,
            direction: None,
            entities: IndexMap::new(),
            relationships: Vec::new(),
            subgraphs: Vec::new(),
            dirs: Vec::new(),
            class_defs: Vec::new(),
            class_assigns: Vec::new(),
            styles: Vec::new(),
            passthrough: Vec::new(),
            span_map: SpanMap::default(),
            next_seq: 0,
        }
    }

    /// Hand out the next creation number.
    pub fn bump_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq += 1;
        s
    }

    /// The subgraph with id `name`.
    pub fn subgraph(&self, name: &str) -> Option<&Subgraph> {
        self.subgraphs.iter().find(|s| s.name == name)
    }

    /// The internal id an end refers to.
    pub fn resolve(&self, end: &End) -> Option<ElementId> {
        if end.sub {
            self.subgraph(&end.name).map(|s| s.eid)
        } else {
            self.entities.get(&end.name).map(|e| e.eid)
        }
    }

    /// The entity with internal id `id`.
    pub fn entity_by_eid(&self, id: ElementId) -> Option<&Entity> {
        self.entities.values().find(|e| e.eid == id)
    }

    /// The relationship with internal id `id`.
    pub fn rel_by_eid(&self, id: ElementId) -> Option<(usize, &Relationship)> {
        self.relationships
            .iter()
            .enumerate()
            .find(|(_, r)| r.eid == id)
    }

    /// The subgraph with internal id `id`.
    pub fn subgraph_by_eid(&self, id: ElementId) -> Option<&Subgraph> {
        self.subgraphs.iter().find(|s| s.eid == id)
    }

    /// Subgraph ids from the nearest ancestor of `name` outward.
    pub fn ancestors_of(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = self.subgraph(name).and_then(|s| s.parent.clone());
        while let Some(p) = cur {
            if out.contains(&p) || out.len() > 2000 {
                break;
            }
            cur = self.subgraph(&p).and_then(|s| s.parent.clone());
            out.push(p);
        }
        out
    }

    /// True when `inner` is `outer` or nested in it.
    pub fn is_within(&self, inner: &str, outer: &str) -> bool {
        inner == outer || self.ancestors_of(inner).iter().any(|a| a == outer)
    }

    /// Layout key of an entity: its name, kept apart from a subgraph of the same id.
    pub fn entity_key(&self, e: &Entity) -> String {
        if self.subgraph(&e.name).is_some() {
            format!("{}#entity", e.name)
        } else {
            e.name.clone()
        }
    }

    /// Layout key of a relationship: `from→to#k` with `k` its index among earlier ones with the
    /// same ends (ADR-0003).
    pub fn rel_key(&self, index: usize) -> String {
        let r = &self.relationships[index];
        let k = self.relationships[..index]
            .iter()
            .filter(|o| o.from == r.from && o.to == r.to)
            .count();
        format!("{}\u{2192}{}#{}", r.from.name, r.to.name, k)
    }

    /// Reassign element ids sequentially from 1 in creation order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut order: Vec<(u32, u8, usize)> = Vec::new();
        order.extend(self.entities.values().enumerate().map(|(i, e)| (e.seq, 0, i)));
        order.extend(self.relationships.iter().enumerate().map(|(i, r)| (r.seq, 1, i)));
        order.extend(self.subgraphs.iter().enumerate().map(|(i, s)| (s.seq, 2, i)));
        order.sort_unstable();
        for (n, &(_, kind, i)) in order.iter().enumerate() {
            let id = ElementId(n as u64 + 1);
            match kind {
                0 => {
                    if let Some((_, e)) = self.entities.get_index_mut(i) {
                        e.eid = id;
                    }
                }
                1 => self.relationships[i].eid = id,
                _ => self.subgraphs[i].eid = id,
            }
        }
        self.rebuild_span_map();
    }

    /// Recompute the span map from the element spans.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for e in self.entities.values() {
            if let Some(first) = e.mentions.iter().map(|x| x.stmt.clone()).min_by_key(|s| s.start) {
                m.insert(e.eid, first);
            }
        }
        for r in &self.relationships {
            m.insert(r.eid, r.spans.stmt.clone());
        }
        for s in &self.subgraphs {
            m.insert(s.eid, s.spans.block.clone());
        }
        self.span_map = SpanMap { spans: m };
    }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

impl DiagramModel for Er {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("er")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out: Vec<(u32, ElementRef)> = Vec::new();
        for (ord, e) in (0u32..).zip(self.entities.values()) {
            let parent = e.parent.as_deref().and_then(|p| self.subgraph(p)).map(|x| x.eid);
            out.push((
                e.seq,
                ElementRef {
                    id: e.eid,
                    kind: ElementKind::new("entity"),
                    mermaid_id: Some(e.name.clone()),
                    label: e.display().to_owned(),
                    parent,
                    ends: None,
                    layout_key: self.entity_key(e),
                    ordinal: ord,
                    is_container: false,
                },
            ));
        }
        for (i, r) in self.relationships.iter().enumerate() {
            let ends = match (self.resolve(&r.from), self.resolve(&r.to)) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => None,
            };
            out.push((
                r.seq,
                ElementRef {
                    id: r.eid,
                    kind: ElementKind::new("relationship"),
                    mermaid_id: None,
                    label: r.label.clone(),
                    parent: r.scope.as_deref().and_then(|p| self.subgraph(p)).map(|x| x.eid),
                    ends,
                    layout_key: self.rel_key(i),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        for (i, sg) in self.subgraphs.iter().enumerate() {
            out.push((
                sg.seq,
                ElementRef {
                    id: sg.eid,
                    kind: ElementKind::new("subgraph"),
                    mermaid_id: Some(sg.name.clone()),
                    label: sg.display().to_owned(),
                    parent: sg.parent.as_deref().and_then(|p| self.subgraph(p)).map(|x| x.eid),
                    ends: None,
                    layout_key: sg.name.clone(),
                    ordinal: i as u32,
                    is_container: true,
                },
            ));
        }
        out.sort_by_key(|(seq, _)| *seq);
        out.into_iter().map(|(_, r)| r).collect()
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(e) = self.entity_by_eid(id) {
            return match key {
                "id" | "name" => Some(s(&e.name)),
                // The alias is what the label field edits; without one the name is the label.
                "alias" | "label" => e.alias.as_deref().map(s),
                "attributes" => Some(PropValue::Str(
                    e.attrs.iter().map(Attribute::text).collect::<Vec<_>>().join("\n"),
                )),
                "classes" => Some(PropValue::Str(e.classes.join(" "))),
                _ => None,
            };
        }
        if let Some((_, r)) = self.rel_by_eid(id) {
            return match key {
                "label" => Some(s(&r.label)),
                "left_card" => Some(s(r.op.left.key())),
                "right_card" => Some(s(r.op.right.key())),
                "identifying" => Some(PropValue::Bool(r.op.identifying)),
                _ => None,
            };
        }
        if let Some(sg) = self.subgraph_by_eid(id) {
            return match key {
                "id" => Some(s(&sg.name)),
                "title" | "label" => Some(s(sg.display())),
                "direction" => sg.direction.map(|d| s(d.as_str())),
                _ => None,
            };
        }
        None
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => Some(s(self.direction.unwrap_or(Dir::TB).as_str())),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for e in self.entities.values() {
            if self.subgraph(&e.name).is_some() {
                let at = e.mentions.first().map_or(0..0, |m| m.span.clone());
                out.push(Diagnostic::new(
                    Severity::Warning,
                    at,
                    "entity-named-like-subgraph",
                    format!("`{}` is also a subgraph id; Mermaid does not draw the entity.", e.name),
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
        for e in self.entities.values_mut() {
            e.eid = map.get(&e.eid).copied().unwrap_or(e.eid);
        }
        for r in &mut self.relationships {
            r.eid = map.get(&r.eid).copied().unwrap_or(r.eid);
        }
        for sg in &mut self.subgraphs {
            sg.eid = map.get(&sg.eid).copied().unwrap_or(sg.eid);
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

/// The cardinality enum choices of the inspector: `(key, display name)`.
pub fn card_choices() -> Vec<(String, String)> {
    Card::ALL
        .iter()
        .map(|c| (c.key().to_owned(), c.name().to_owned()))
        .collect()
}

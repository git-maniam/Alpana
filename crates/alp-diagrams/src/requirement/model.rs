//! The Requirement model: requirement and element blocks, relations and styling statements with
//! every source span the planner needs.
//!
//! Span conventions: absolute byte offsets into the text the model was parsed from. A statement
//! span runs from its first token to its last, without the line break. The model is only edited
//! through [`super::edits::apply`], which keeps the structure valid but not the spans: the
//! planner always works on a freshly parsed model.

use super::syntax::{canon_req_type, canon_risk, canon_verify, Dir, Key};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind as CstKind;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use indexmap::IndexMap;
use std::any::Any;
use std::collections::HashMap;

/// CST node kinds of the Requirement parser.
pub mod nk {
    use super::CstKind;
    /// `requirementDiagram`.
    pub const HEADER: CstKind = CstKind(1);
    /// A requirement or element block, braces included.
    pub const BLOCK: CstKind = CstKind(2);
    /// A relation statement.
    pub const REL: CstKind = CstKind(3);
    /// `direction LR`.
    pub const DIRECTION: CstKind = CstKind(4);
    /// `classDef`, `class` and `style` statements.
    pub const STYLING: CstKind = CstKind(5);
    /// `accTitle` and `accDescr`, kept verbatim.
    pub const ACC: CstKind = CstKind(6);
    /// A statement that could not be understood, kept verbatim.
    pub const ERROR: CstKind = CstKind::ERROR;
}

/// Requirement or element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// One of the six requirement blocks.
    Requirement,
    /// `element name { type: …, docref: … }`.
    Element,
}

/// One `key: value` line of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Which field.
    pub key: Key,
    /// The value as written, without quotes. Risk and verify method keep their source case.
    pub value: String,
    /// The whole line from the key to the end of the value.
    pub stmt: Span,
    /// The value token, quotes included.
    pub value_span: Span,
}

/// Spans of a block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeSpans {
    /// From the keyword to the closing `}`.
    pub stmt: Span,
    /// The block keyword (`requirement`, `element`, …).
    pub kw: Span,
    /// The name token, quotes included.
    pub name: Span,
    /// `:::class`, colons included.
    pub mark: Option<Span>,
    /// The `{`.
    pub open: Span,
    /// The `}`.
    pub close: Span,
}

/// A requirement or an element.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over all elements.
    pub seq: u32,
    /// Requirement or element.
    pub kind: NodeKind,
    /// The block keyword as written (`functionalRequirement`, `element`).
    pub kw: String,
    /// The name (the Mermaid id), without quotes.
    pub name: String,
    /// The class of a `:::class` mark.
    pub class: Option<String>,
    /// The fields in source order; the last one of a key wins.
    pub sites: Vec<Site>,
    /// Source spans.
    pub spans: NodeSpans,
}

impl Node {
    /// A new node with no source.
    pub fn new(kind: NodeKind, kw: &str, name: &str) -> Node {
        Node {
            eid: ElementId(0),
            seq: 0,
            kind,
            kw: kw.to_owned(),
            name: name.to_owned(),
            class: None,
            sites: Vec::new(),
            spans: NodeSpans::default(),
        }
    }

    /// The effective value of `key`: the last one written.
    pub fn value(&self, key: Key) -> Option<&str> {
        self.site(key).map(|s| s.value.as_str())
    }

    /// The last line of `key`.
    pub fn site(&self, key: Key) -> Option<&Site> {
        self.sites.iter().rev().find(|s| s.key == key)
    }

    /// The canonical block keyword, or `element`.
    pub fn type_name(&self) -> &str {
        match self.kind {
            NodeKind::Element => "element",
            NodeKind::Requirement => canon_req_type(&self.kw).unwrap_or("requirement"),
        }
    }

    /// The keys the block can hold, in canonical order.
    pub fn keys(&self) -> &'static [Key] {
        match self.kind {
            NodeKind::Requirement => &Key::REQUIREMENT,
            NodeKind::Element => &Key::ELEMENT,
        }
    }
}

/// Spans of a relation statement.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RelSpans {
    /// The whole statement.
    pub stmt: Span,
    /// The first name in the text (the destination of a backward relation).
    pub first: Span,
    /// The second name in the text.
    pub second: Span,
    /// The relation word.
    pub rel: Span,
}

/// `a - rel -> b` or `b <- rel - a`.
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over all elements.
    pub seq: u32,
    /// The source of the relation.
    pub from: String,
    /// The destination.
    pub to: String,
    /// True when written `to <- rel - from`.
    pub backward: bool,
    /// The relation word as written.
    pub rel: String,
    /// Source spans.
    pub spans: RelSpans,
}

impl Relation {
    /// The span of the source name.
    pub fn source_span(&self) -> &Span {
        if self.backward {
            &self.spans.second
        } else {
            &self.spans.first
        }
    }

    /// The span of the destination name.
    pub fn target_span(&self) -> &Span {
        if self.backward {
            &self.spans.first
        } else {
            &self.spans.second
        }
    }
}

/// A `direction` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirStmt {
    /// The statement.
    pub stmt: Span,
    /// The value token.
    pub value: Span,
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
    /// Targets with their spans.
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
    /// A second block with a name already in use: written after the nodes, so that the first
    /// block stays the one that counts when the text is read again.
    pub after_nodes: bool,
}

/// A Requirement diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    /// The `requirementDiagram` token.
    pub header_span: Span,
    /// The diagram direction (last `direction` statement).
    pub direction: Option<Dir>,
    /// Requirements and elements by name, in creation order.
    pub nodes: IndexMap<String, Node>,
    /// Relations in source order.
    pub relations: Vec<Relation>,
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

impl Default for Requirement {
    fn default() -> Self {
        Requirement::new()
    }
}

impl Requirement {
    /// An empty diagram.
    pub fn new() -> Requirement {
        Requirement {
            header_span: 0..0,
            direction: None,
            nodes: IndexMap::new(),
            relations: Vec::new(),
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

    /// The node with internal id `id`.
    pub fn node_by_eid(&self, id: ElementId) -> Option<&Node> {
        self.nodes.values().find(|n| n.eid == id)
    }

    /// The relation with internal id `id`, and its index.
    pub fn rel_by_eid(&self, id: ElementId) -> Option<(usize, &Relation)> {
        self.relations.iter().enumerate().find(|(_, r)| r.eid == id)
    }

    /// The internal id of the node called `name`.
    pub fn resolve(&self, name: &str) -> Option<ElementId> {
        self.nodes.get(name).map(|n| n.eid)
    }

    /// Layout key of a relation: `from→to#k` with `k` its index among earlier ones with the same
    /// ends (ADR-0003).
    pub fn rel_key(&self, index: usize) -> String {
        let r = &self.relations[index];
        let k = self.relations[..index]
            .iter()
            .filter(|o| o.from == r.from && o.to == r.to)
            .count();
        format!("{}\u{2192}{}#{}", r.from, r.to, k)
    }

    /// Reassign element ids sequentially from 1 in creation order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut order: Vec<(u32, bool, usize)> = Vec::new();
        order.extend(self.nodes.values().enumerate().map(|(i, n)| (n.seq, false, i)));
        order.extend(self.relations.iter().enumerate().map(|(i, r)| (r.seq, true, i)));
        order.sort_unstable();
        for (n, &(_, is_rel, i)) in order.iter().enumerate() {
            let id = ElementId(n as u64 + 1);
            if is_rel {
                self.relations[i].eid = id;
            } else if let Some((_, node)) = self.nodes.get_index_mut(i) {
                node.eid = id;
            }
        }
        self.rebuild_span_map();
    }

    /// Recompute the span map from the element spans.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for n in self.nodes.values() {
            m.insert(n.eid, n.spans.stmt.clone());
        }
        for r in &self.relations {
            m.insert(r.eid, r.spans.stmt.clone());
        }
        self.span_map = SpanMap { spans: m };
    }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The value of a field as the inspector sees it: enum fields in their canonical spelling.
fn field_value(key: Key, v: &str) -> String {
    match key {
        Key::Risk => canon_risk(v).unwrap_or(v).to_owned(),
        Key::Verify => canon_verify(v).unwrap_or(v).to_owned(),
        _ => v.to_owned(),
    }
}

impl DiagramModel for Requirement {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("requirement")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out: Vec<(u32, ElementRef)> = Vec::new();
        for (ord, n) in (0u32..).zip(self.nodes.values()) {
            let kind = match n.kind {
                NodeKind::Requirement => "requirement",
                NodeKind::Element => "element",
            };
            out.push((
                n.seq,
                ElementRef {
                    id: n.eid,
                    kind: ElementKind::new(kind),
                    mermaid_id: Some(n.name.clone()),
                    label: n.name.clone(),
                    parent: None,
                    ends: None,
                    layout_key: n.name.clone(),
                    ordinal: ord,
                    is_container: false,
                },
            ));
        }
        for (i, r) in self.relations.iter().enumerate() {
            let ends = self.resolve(&r.from).zip(self.resolve(&r.to));
            out.push((
                r.seq,
                ElementRef {
                    id: r.eid,
                    kind: ElementKind::new("relation"),
                    mermaid_id: None,
                    label: r.rel.clone(),
                    parent: None,
                    ends,
                    layout_key: self.rel_key(i),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        out.sort_by_key(|(seq, _)| *seq);
        out.into_iter().map(|(_, r)| r).collect()
    }

    /// Property keys: `name` (the Mermaid id; quoted when needed), `type` (the block keyword of a
    /// requirement, the `type:` field of an element), `id`, `text`, `risk`, `verifymethod`,
    /// `docref`, `classes`; relations have `type` and `direction` (`forward` or `backward`).
    /// There is no `label`: the name is the label, and renaming rewrites every mention, which
    /// is more than one line.
    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(n) = self.node_by_eid(id) {
            return match key {
                "name" => Some(s(&n.name)),
                "type" if n.kind == NodeKind::Requirement => Some(s(n.type_name())),
                "classes" => n.class.as_deref().map(s),
                _ => Key::parse(key)
                    .filter(|k| n.keys().contains(k))
                    .and_then(|k| n.value(k).map(|v| s(&field_value(k, v)))),
            };
        }
        let (_, r) = self.rel_by_eid(id)?;
        match key {
            "type" => Some(s(&r.rel.to_ascii_lowercase())),
            "direction" => Some(s(if r.backward { "backward" } else { "forward" })),
            _ => None,
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => Some(s(self.direction.unwrap_or(Dir::TB).as_str())),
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
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        for n in self.nodes.values_mut() {
            n.eid = map.get(&n.eid).copied().unwrap_or(n.eid);
        }
        for r in &mut self.relations {
            r.eid = map.get(&r.eid).copied().unwrap_or(r.eid);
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

/// The relation word as the inspector chooses it: `(value, label)`.
pub fn rel_choices() -> Vec<(String, String)> {
    super::syntax::RELS
        .iter()
        .map(|r| ((*r).to_owned(), (*r).to_owned()))
        .collect()
}

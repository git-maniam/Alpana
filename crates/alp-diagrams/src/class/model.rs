//! The Class diagram model: classes, namespaces, relations and notes with the source spans the
//! planner needs. Statements that are understood but not edited (interactions, `classDef`,
//! `cssClass`, `style`, accessibility) are kept as small records so they survive a round trip.
//!
//! Span conventions (all absolute byte offsets into the parsed text):
//! - an id span covers the id token, backticks included;
//! - a statement span runs from the first token to the last, without indentation, comment or
//!   line break; for a block (`class X { ... }`, `namespace N { ... }`) it ends after the `}`.

use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// Words that cannot be a class or namespace id (they start other statements).
pub const RESERVED: &[&str] = &[
    "class",
    "classDef",
    "classDiagram",
    "cssClass",
    "namespace",
    "note",
    "style",
    "link",
    "click",
    "callback",
    "href",
    "call",
    "direction",
    "accTitle",
    "accDescr",
];

/// Layout direction (`direction RL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Top to bottom.
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

impl Direction {
    /// Parse `TB`, `BT`, `LR` or `RL`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "TB" => Some(Self::TB),
            "BT" => Some(Self::BT),
            "LR" => Some(Self::LR),
            "RL" => Some(Self::RL),
            _ => None,
        }
    }

    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TB => "TB",
            Self::BT => "BT",
            Self::LR => "LR",
            Self::RL => "RL",
        }
    }
}

/// Solid (`--`) or dashed (`..`) line of a relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// `--`
    Solid,
    /// `..`
    Dashed,
}

impl Line {
    /// The operator text.
    pub fn text(self) -> &'static str {
        match self {
            Self::Solid => "--",
            Self::Dashed => "..",
        }
    }

    /// Property value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
        }
    }
}

/// The decoration at one end of a relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Plain end.
    None,
    /// Hollow triangle: `<|` or `|>`.
    Inherit,
    /// Filled diamond: `*`.
    Compose,
    /// Hollow diamond: `o`.
    Aggregate,
    /// Open arrow: `<` or `>`.
    Depend,
    /// Lollipop: `()`.
    Lollipop,
}

impl End {
    /// Every value, for tables.
    pub const ALL: [End; 6] = [
        End::None,
        End::Inherit,
        End::Compose,
        End::Aggregate,
        End::Depend,
        End::Lollipop,
    ];

    /// The operator text when written before the line (`<|--`).
    pub fn left_text(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Inherit => "<|",
            Self::Compose => "*",
            Self::Aggregate => "o",
            Self::Depend => "<",
            Self::Lollipop => "()",
        }
    }

    /// The operator text when written after the line (`--|>`).
    pub fn right_text(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Inherit => "|>",
            Self::Compose => "*",
            Self::Aggregate => "o",
            Self::Depend => ">",
            Self::Lollipop => "()",
        }
    }

    /// Property value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Inherit => "inherit",
            Self::Compose => "compose",
            Self::Aggregate => "aggregate",
            Self::Depend => "depend",
            Self::Lollipop => "lollipop",
        }
    }

    /// Parse a property value.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.as_str() == s)
    }
}

/// Where a member or annotation was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrcKind {
    /// A line inside `{ ... }`.
    Block,
    /// `X : member`.
    Colon,
    /// On the class line or inside a one-line block (`class X { +a }`, `class X <<i>>`).
    Inline,
    /// `<<interface>> X`.
    Standalone,
}

/// The text of one member or annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Src {
    /// The statement or line the text belongs to (a whole line for `Block` and `Colon`).
    pub stmt: Span,
    /// The member text, or `<<x>>` for an annotation.
    pub text: Span,
    /// Where it was written.
    pub kind: SrcKind,
}

/// Spans of a class.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassSpans {
    /// The first `class` statement, block included.
    pub decl: Option<Span>,
    /// Its id token.
    pub name: Option<Span>,
    /// `~G~`, tildes included.
    pub generic: Option<Span>,
    /// `["label"]`, brackets included.
    pub label: Option<Span>,
    /// `:::name`, colons included.
    pub mark: Option<Span>,
    /// `{ ... }`, braces included.
    pub block: Option<Span>,
    /// End of the declaration header: after name, generic, label and mark.
    pub header_end: usize,
    /// Annotations, parallel to [`Class::annotations`].
    pub ann: Vec<Src>,
    /// Members, parallel to [`Class::members`].
    pub mem: Vec<Src>,
}

/// A class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Class {
    /// Element id.
    pub eid: ElementId,
    /// Mermaid id (without backticks).
    pub id: String,
    /// Display label (`class A["label"]`).
    pub label: Option<String>,
    /// Raw generic type (`T` of `A~T~`).
    pub generic: Option<String>,
    /// The `:::name` class.
    pub mark: Option<String>,
    /// Annotations without the `<<>>`.
    pub annotations: Vec<String>,
    /// Raw members, one per entry.
    pub members: Vec<String>,
    /// Id of the namespace it is declared in.
    pub namespace: Option<String>,
    /// True when a `class` statement declares it.
    pub declared: bool,
    /// Creation order.
    pub seq: u32,
    /// Source spans.
    pub sp: ClassSpans,
}

impl Class {
    /// A class that was only mentioned.
    pub fn implicit(id: &str, seq: u32) -> Self {
        Self {
            eid: ElementId(0),
            id: id.to_owned(),
            label: None,
            generic: None,
            mark: None,
            annotations: Vec::new(),
            members: Vec::new(),
            namespace: None,
            declared: false,
            seq,
            sp: ClassSpans::default(),
        }
    }

    /// True when the serializer must write it (it carries more than a mention).
    pub fn is_emitted(&self) -> bool {
        self.declared
            || self.label.is_some()
            || self.generic.is_some()
            || self.mark.is_some()
            || !self.annotations.is_empty()
            || !self.members.is_empty()
            || self.namespace.is_some()
    }

    /// The label as drawn: label, else id.
    pub fn display_name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }
}

/// Spans of a namespace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NsSpans {
    /// Header through the closing brace.
    pub stmt: Span,
    /// Id token.
    pub name: Span,
    /// `["label"]`.
    pub label: Option<Span>,
}

/// A namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Namespace {
    /// Element id.
    pub eid: ElementId,
    /// Mermaid id, dots included (`Company.Engineering`).
    pub id: String,
    /// Display label.
    pub label: Option<String>,
    /// Enclosing namespace id (by syntactic nesting).
    pub parent: Option<String>,
    /// Creation order.
    pub seq: u32,
    /// Source spans.
    pub sp: NsSpans,
}

/// Spans of a relation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelSpans {
    /// The whole statement.
    pub stmt: Span,
    /// Left end, line and right end, contiguous.
    pub op: Span,
    /// Source id token.
    pub from: Span,
    /// End of the source (after an optional generic).
    pub from_end: usize,
    /// Target id token.
    pub to: Span,
    /// `"card"` at the source, quotes included.
    pub card_from: Option<Span>,
    /// `"card"` at the target, quotes included.
    pub card_to: Option<Span>,
    /// The `:` of the label.
    pub colon: Option<Span>,
    /// The label text, trimmed.
    pub label: Option<Span>,
}

/// A relation between two classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    /// Element id.
    pub eid: ElementId,
    /// Source class id.
    pub from: String,
    /// Target class id.
    pub to: String,
    /// Decoration at the source end.
    pub left: End,
    /// Line style.
    pub line: Line,
    /// Decoration at the target end.
    pub right: End,
    /// Cardinality at the source (without quotes).
    pub card_from: Option<String>,
    /// Cardinality at the target.
    pub card_to: Option<String>,
    /// Label after the colon.
    pub label: Option<String>,
    /// Creation order.
    pub seq: u32,
    /// Source spans.
    pub sp: RelSpans,
}

/// Spans of a note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteSpans {
    /// The whole statement.
    pub stmt: Span,
    /// Text between the quotes.
    pub text: Span,
    /// The class id token of `note for X`.
    pub target: Option<Span>,
}

/// A note (`note "t"` or `note for X "t"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Element id.
    pub eid: ElementId,
    /// The text.
    pub text: String,
    /// Class the note is for.
    pub target: Option<String>,
    /// Namespace it is written in.
    pub namespace: Option<String>,
    /// Creation order.
    pub seq: u32,
    /// Source spans.
    pub sp: NoteSpans,
}

/// `link`, `callback` or `click`, recorded and never executed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interaction {
    /// The keyword.
    pub keyword: String,
    /// The class id.
    pub target: String,
    /// Everything after the id, as written.
    pub rest: String,
    /// The statement.
    pub stmt: Span,
}

/// `classDef a,b css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    /// Class names.
    pub names: Vec<String>,
    /// The CSS.
    pub css: String,
    /// The statement.
    pub stmt: Span,
}

/// `cssClass "A,B" name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssClass {
    /// Target class ids.
    pub targets: Vec<String>,
    /// The class name applied.
    pub class: String,
    /// The statement.
    pub stmt: Span,
}

/// `style A css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleDecl {
    /// The class id.
    pub target: String,
    /// The CSS.
    pub css: String,
    /// The statement.
    pub stmt: Span,
}

/// A statement kept verbatim (accessibility lines, unparsable lines).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passthrough {
    /// The text, lines joined with `\n` and without indentation.
    pub text: String,
    /// Where it was.
    pub span: Span,
}

/// One mention of a class id, for renames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The id mentioned.
    pub class: String,
    /// Its span (backticks included).
    pub span: Span,
    /// Inside a `cssClass "A,B"` list, where the bare id is written.
    pub bare: bool,
}

/// The whole diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassDiagram {
    /// The header keyword as written.
    pub header: String,
    /// Direction.
    pub direction: Option<Direction>,
    /// The `direction` statement.
    pub direction_stmt: Option<Span>,
    /// The direction keyword.
    pub direction_span: Option<Span>,
    /// End of the header line (before any comment).
    pub header_end: usize,
    /// Classes in creation order.
    pub classes: Vec<Class>,
    /// Namespaces in creation order.
    pub namespaces: Vec<Namespace>,
    /// Relations in source order.
    pub relations: Vec<Relation>,
    /// Notes in source order.
    pub notes: Vec<Note>,
    /// `link`, `callback`, `click`.
    pub interactions: Vec<Interaction>,
    /// `classDef` statements.
    pub class_defs: Vec<ClassDef>,
    /// `cssClass` statements.
    pub css_classes: Vec<CssClass>,
    /// `style` statements.
    pub styles: Vec<StyleDecl>,
    /// Verbatim statements.
    pub passthrough: Vec<Passthrough>,
    /// Every mention of a class id.
    pub mentions: Vec<Mention>,
    /// Source span per element.
    pub span_map: SpanMap,
}

impl ClassDiagram {
    /// An empty diagram.
    pub fn new(header: &str) -> Self {
        Self {
            header: header.to_owned(),
            direction: None,
            direction_stmt: None,
            direction_span: None,
            header_end: 0,
            classes: Vec::new(),
            namespaces: Vec::new(),
            relations: Vec::new(),
            notes: Vec::new(),
            interactions: Vec::new(),
            class_defs: Vec::new(),
            css_classes: Vec::new(),
            styles: Vec::new(),
            passthrough: Vec::new(),
            mentions: Vec::new(),
            span_map: SpanMap::default(),
        }
    }

    /// The class with Mermaid id `id`.
    pub fn class(&self, id: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.id == id)
    }

    /// The class with element id `eid`.
    pub fn class_by_eid(&self, eid: ElementId) -> Option<&Class> {
        self.classes.iter().find(|c| c.eid == eid)
    }

    /// The namespace with Mermaid id `id`.
    pub fn namespace(&self, id: &str) -> Option<&Namespace> {
        self.namespaces.iter().find(|n| n.id == id)
    }

    /// The namespace with element id `eid`.
    pub fn namespace_by_eid(&self, eid: ElementId) -> Option<&Namespace> {
        self.namespaces.iter().find(|n| n.eid == eid)
    }

    /// The relation with element id `eid`.
    pub fn relation_by_eid(&self, eid: ElementId) -> Option<&Relation> {
        self.relations.iter().find(|r| r.eid == eid)
    }

    /// The note with element id `eid`.
    pub fn note_by_eid(&self, eid: ElementId) -> Option<&Note> {
        self.notes.iter().find(|n| n.eid == eid)
    }

    /// Next creation number.
    pub fn next_seq(&self) -> u32 {
        let c = self.classes.iter().map(|c| c.seq);
        let n = self.namespaces.iter().map(|n| n.seq);
        let r = self.relations.iter().map(|r| r.seq);
        let o = self.notes.iter().map(|n| n.seq);
        c.chain(n).chain(r).chain(o).max().map_or(0, |m| m + 1)
    }

    /// Next free element id.
    pub fn next_eid(&self) -> ElementId {
        let c = self.classes.iter().map(|c| c.eid.0);
        let n = self.namespaces.iter().map(|n| n.eid.0);
        let r = self.relations.iter().map(|r| r.eid.0);
        let o = self.notes.iter().map(|n| n.eid.0);
        ElementId(c.chain(n).chain(r).chain(o).max().unwrap_or(0) + 1)
    }

    /// True when `id` is used by a class or a namespace.
    pub fn id_taken(&self, id: &str) -> bool {
        self.class(id).is_some() || self.namespace(id).is_some()
    }

    /// Give every element an id, in creation order, and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut order: Vec<(u32, u8, usize)> = Vec::new();
        order.extend(self.classes.iter().enumerate().map(|(i, c)| (c.seq, 0, i)));
        order.extend(self.namespaces.iter().enumerate().map(|(i, n)| (n.seq, 1, i)));
        order.extend(self.relations.iter().enumerate().map(|(i, r)| (r.seq, 2, i)));
        order.extend(self.notes.iter().enumerate().map(|(i, n)| (n.seq, 3, i)));
        order.sort_unstable();
        for (n, &(_, kind, i)) in order.iter().enumerate() {
            let id = ElementId(n as u64 + 1);
            match kind {
                0 => self.classes[i].eid = id,
                1 => self.namespaces[i].eid = id,
                2 => self.relations[i].eid = id,
                _ => self.notes[i].eid = id,
            }
        }
        self.rebuild_span_map();
    }

    /// Recompute [`ClassDiagram::span_map`].
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for c in &self.classes {
            let span = c.sp.decl.clone().or_else(|| c.sp.mem.first().map(|s| s.stmt.clone()));
            m.insert(c.eid, span.unwrap_or(0..0));
        }
        for n in &self.namespaces {
            m.insert(n.eid, n.sp.stmt.clone());
        }
        for r in &self.relations {
            m.insert(r.eid, r.sp.stmt.clone());
        }
        for n in &self.notes {
            m.insert(n.eid, n.sp.stmt.clone());
        }
        self.span_map = SpanMap { spans: m };
    }

    /// Layout key of the relation at `index`: `from→to#k`, `k` counting parallel relations.
    pub fn relation_key(&self, index: usize) -> String {
        let r = &self.relations[index];
        let k = self.relations[..index]
            .iter()
            .filter(|o| o.from == r.from && o.to == r.to)
            .count();
        format!("{}\u{2192}{}#{k}", r.from, r.to)
    }

    /// The namespace a namespace draws inside: its syntactic parent, else the longest declared
    /// dotted prefix (`A.B` inside `A`).
    pub fn cluster_parent(&self, ns: &Namespace) -> Option<String> {
        if ns.parent.is_some() {
            return ns.parent.clone();
        }
        let mut id = ns.id.as_str();
        while let Some(i) = id.rfind('.') {
            id = &id[..i];
            if self.namespace(id).is_some() {
                return Some(id.to_owned());
            }
        }
        None
    }

    /// Elements with their creation order, sorted.
    fn sorted_refs(&self) -> Vec<(u32, ElementRef)> {
        let ns_eid = |id: &Option<String>| {
            id.as_deref().and_then(|n| self.namespace(n)).map(|n| n.eid)
        };
        let eid_of = |id: &str| self.class(id).map(|c| c.eid);
        let mut out = Vec::new();
        for c in &self.classes {
            out.push((c.seq, class_ref(c, ns_eid(&c.namespace))));
        }
        for n in &self.namespaces {
            out.push((
                n.seq,
                ElementRef {
                    id: n.eid,
                    kind: ElementKind::new("namespace"),
                    mermaid_id: Some(n.id.clone()),
                    label: n.label.clone().unwrap_or_else(|| n.id.clone()),
                    parent: ns_eid(&n.parent),
                    ends: None,
                    layout_key: format!("ns:{}", n.id),
                    ordinal: 0,
                    is_container: true,
                },
            ));
        }
        for (i, r) in self.relations.iter().enumerate() {
            let ends = eid_of(&r.from).zip(eid_of(&r.to));
            out.push((
                r.seq,
                ElementRef {
                    id: r.eid,
                    kind: ElementKind::new("relation"),
                    mermaid_id: None,
                    label: r.label.clone().unwrap_or_default(),
                    parent: None,
                    ends,
                    layout_key: self.relation_key(i),
                    ordinal: 0,
                    is_container: false,
                },
            ));
        }
        for (i, n) in self.notes.iter().enumerate() {
            out.push((
                n.seq,
                ElementRef {
                    id: n.eid,
                    kind: ElementKind::new("note"),
                    mermaid_id: None,
                    label: n.text.clone(),
                    parent: ns_eid(&n.namespace),
                    ends: None,
                    layout_key: format!("note#{i}"),
                    ordinal: 0,
                    is_container: false,
                },
            ));
        }
        out.sort_by_key(|(seq, r)| (*seq, r.id));
        let mut count: HashMap<String, u32> = HashMap::new();
        for (_, r) in &mut out {
            let n = count.entry(r.kind.0.clone()).or_insert(0);
            r.ordinal = *n;
            *n += 1;
        }
        out
    }
}

fn class_ref(c: &Class, parent: Option<ElementId>) -> ElementRef {
    ElementRef {
        id: c.eid,
        kind: ElementKind::new("class"),
        mermaid_id: Some(c.id.clone()),
        label: c.display_name().to_owned(),
        parent,
        ends: None,
        layout_key: c.id.clone(),
        ordinal: 0,
        is_container: false,
    }
}

impl DiagramModel for ClassDiagram {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("class")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        self.sorted_refs().into_iter().map(|(_, r)| r).collect()
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        super::edits::property(self, id, key)
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => self.direction.map(|d| PropValue::Str(d.as_str().into())),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for n in &self.notes {
            let Some(t) = n.target.as_deref().and_then(|t| self.class(t)) else {
                continue;
            };
            let known = t.is_emitted() || self.relations.iter().any(|r| r.from == t.id || r.to == t.id);
            if !known {
                let span = n.sp.target.clone().unwrap_or_else(|| n.sp.stmt.clone());
                out.push(Diagnostic::new(
                    Severity::Warning,
                    span,
                    "unknown-note-target",
                    format!("`{}` is not declared anywhere; the note stands alone.", t.id),
                ));
            }
        }
        out
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let refs = self.sorted_refs();
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for (_, r) in &refs {
            map.insert(r.id, choose(r));
        }
        let new = |e: ElementId| map.get(&e).copied().unwrap_or(e);
        for c in &mut self.classes {
            c.eid = new(c.eid);
        }
        for n in &mut self.namespaces {
            n.eid = new(n.eid);
        }
        for r in &mut self.relations {
            r.eid = new(r.eid);
        }
        for n in &mut self.notes {
            n.eid = new(n.eid);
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

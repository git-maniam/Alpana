//! The Block model: a tree of containers (the root and composite blocks) whose children are
//! blocks, block arrows, spaces and composites in reading order, plus the links between them.
//!
//! Mermaid semantics kept here: a block id may be mentioned several times (an edge statement
//! mentions the ids it joins); the first mention declares the block and puts it into the
//! container the statement is in, later ones only refine its shape and label. Spans are
//! absolute byte offsets into the parsed text. They are filled by the parser; the model is only
//! edited through [`super::edits::apply`], which keeps the structure valid but not the spans, so
//! the planner always works on a freshly parsed model.

use super::syntax::{ArrowDir, Cols, LinkStyle};
use alp_core::{DiagramTypeId, ElementId};
use alp_core::model::SpanMap;
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::Span;
use indexmap::IndexMap;
use std::collections::HashMap;

/// CST node kinds of the Block parser.
pub mod nk {
    use super::NodeKind;
    /// `block` or `block-beta`.
    pub const HEADER: NodeKind = NodeKind(1);
    /// A statement made of block mentions and links.
    pub const NODES: NodeKind = NodeKind(2);
    /// `space` or `space:n`.
    pub const SPACE: NodeKind = NodeKind(3);
    /// `columns n`.
    pub const COLUMNS: NodeKind = NodeKind(4);
    /// `block:id … end`; its children are the statements inside.
    pub const COMPOSITE: NodeKind = NodeKind(5);
    /// `classDef`, `class` and `style`.
    pub const STYLING: NodeKind = NodeKind(6);
    /// A statement kept verbatim.
    pub const PASSTHROUGH: NodeKind = NodeKind(7);
    /// A statement that could not be understood.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// `<open>"text"<close>` around a block's label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeSite {
    /// The opening delimiter.
    pub open: Span,
    /// The quoted text, quotes included.
    pub quoted: Span,
    /// The closing delimiter.
    pub close: Span,
}

/// `<["text"]>(dirs)` of a block arrow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrowSite {
    /// `<[`.
    pub open: Span,
    /// The quoted text, quotes included.
    pub quoted: Span,
    /// From `]>` to the closing `)`.
    pub tail: Span,
    /// The direction list between the parentheses.
    pub dirs: Span,
}

/// One place a block id is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The whole mention: id, shape and `:n`.
    pub span: Span,
    /// The id token.
    pub id: Span,
    /// The shape delimiters, when written.
    pub shape: Option<ShapeSite>,
    /// The arrow decoration, when written.
    pub arrow: Option<ArrowSite>,
    /// `:n` including the colon.
    pub colon: Option<Span>,
    /// True when the mention is an end of a link statement.
    pub in_link: bool,
}

/// A `columns` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColStmt {
    /// The statement.
    pub stmt: Span,
    /// The value token (`3` or `auto`).
    pub value: Span,
}

/// What a container holds: the root and every composite.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scope {
    /// Children in reading order.
    pub children: Vec<ElementId>,
    /// The effective `columns` (the last statement); `None` means auto.
    pub columns: Option<Cols>,
    /// Every `columns` statement, in source order.
    pub col_stmts: Vec<ColStmt>,
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A block.
    Node,
    /// A block arrow.
    Arrow,
    /// `space` or `space:n`.
    Space,
    /// `block:id … end`.
    Composite,
}

/// Source places of a composite.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompSites {
    /// The `block` keyword.
    pub kw: Span,
    /// The id token, when there is one.
    pub id: Option<Span>,
    /// `:n` including the colon.
    pub colon: Option<Span>,
    /// From `block` to the end of the header.
    pub header: Span,
    /// The `end` keyword.
    pub end_kw: Span,
    /// From `block` to `end`.
    pub block: Span,
}

/// A block, block arrow, space or composite.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over items and edges.
    pub seq: u32,
    /// What it is.
    pub kind: Kind,
    /// The containing composite; `None` at the top level.
    pub parent: Option<ElementId>,
    /// The Mermaid id (none for spaces and anonymous composites).
    pub id: Option<String>,
    /// The explicit label, without quotes.
    pub label: Option<String>,
    /// Shape key of [`alp_graphlike::shapes`] (`"rect"` when none is written).
    pub shape: String,
    /// True when the shape was written with brackets (`id["x"]`) rather than left bare.
    pub bracketed: bool,
    /// Arrow directions.
    pub dirs: Vec<ArrowDir>,
    /// The `:n` column span, as written.
    pub span: Option<u32>,
    /// Contents of a composite (empty otherwise).
    pub scope: Scope,
    /// Every mention of the id; the first declares the block.
    pub mentions: Vec<Mention>,
    /// Composite sites.
    pub comp: Option<CompSites>,
    /// The `space` token.
    pub site: Span,
}

impl Item {
    /// A new item with no source.
    pub fn new(kind: Kind) -> Item {
        Item {
            eid: ElementId(0),
            seq: 0,
            kind,
            parent: None,
            id: None,
            label: None,
            shape: "rect".to_owned(),
            bracketed: false,
            dirs: Vec::new(),
            span: None,
            scope: Scope::default(),
            mentions: Vec::new(),
            comp: None,
            site: 0..0,
        }
    }

    /// The text a block is drawn with: its label, else its id.
    pub fn display(&self) -> &str {
        match (&self.label, self.kind) {
            (Some(l), _) => l,
            (None, Kind::Node) => self.id.as_deref().unwrap_or(""),
            _ => "",
        }
    }
}

/// A link between two blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order over items and edges.
    pub seq: u32,
    /// Source end.
    pub from: ElementId,
    /// Target end.
    pub to: ElementId,
    /// Line and heads.
    pub style: LinkStyle,
    /// The label without quotes.
    pub label: Option<String>,
    /// The two mentions it joins: item and index into its mentions.
    pub left: (ElementId, usize),
    /// See `left`.
    pub right: (ElementId, usize),
    /// True when the statement chains more than one link (`a --> b --> c`).
    pub chained: bool,
    /// The link token, label included (between the two mentions).
    pub op: Span,
    /// The quoted label, quotes included.
    pub label_span: Option<Span>,
}

/// `classDef name css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    /// The class name.
    pub name: String,
    /// The CSS text, trimmed.
    pub css: String,
    /// The statement.
    pub span: Span,
}

/// `class a,b name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassAssign {
    /// Targets with their spans.
    pub targets: Vec<(String, Span)>,
    /// The class name.
    pub class: String,
    /// The statement.
    pub span: Span,
}

/// `style a,b css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleStmt {
    /// Targets with their spans.
    pub targets: Vec<(String, Span)>,
    /// The CSS text, trimmed (may be empty).
    pub css: String,
    /// The statement.
    pub span: Span,
}

/// A statement kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passthrough {
    /// The trimmed text.
    pub text: String,
    /// The statement.
    pub span: Span,
}

/// A Block diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The header token.
    pub header_span: Span,
    /// `block` or `block-beta`, as written.
    pub header: String,
    /// Items by internal id, in creation order.
    pub items: IndexMap<ElementId, Item>,
    /// Id lookup (items with a Mermaid id).
    pub by_id: HashMap<String, ElementId>,
    /// The top level container.
    pub root: Scope,
    /// Links in source order.
    pub edges: Vec<Edge>,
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

impl Default for Block {
    fn default() -> Self {
        Block::new()
    }
}

impl Block {
    /// An empty diagram.
    pub fn new() -> Block {
        Block {
            header_span: 0..0,
            header: "block".to_owned(),
            items: IndexMap::new(),
            by_id: HashMap::new(),
            root: Scope::default(),
            edges: Vec::new(),
            class_defs: Vec::new(),
            class_assigns: Vec::new(),
            styles: Vec::new(),
            passthrough: Vec::new(),
            span_map: SpanMap::default(),
            next_seq: 0,
        }
    }

    /// Hand out the next creation number (also the element id minus one).
    pub fn bump_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq += 1;
        s
    }

    /// The container of `parent` (`None` is the root).
    pub fn scope_of(&self, parent: Option<ElementId>) -> Option<&Scope> {
        match parent {
            None => Some(&self.root),
            Some(p) => self.items.get(&p).filter(|i| i.kind == Kind::Composite).map(|i| &i.scope),
        }
    }

    /// Mutable [`Block::scope_of`].
    pub fn scope_mut(&mut self, parent: Option<ElementId>) -> Option<&mut Scope> {
        match parent {
            None => Some(&mut self.root),
            Some(p) => self
                .items
                .get_mut(&p)
                .filter(|i| i.kind == Kind::Composite)
                .map(|i| &mut i.scope),
        }
    }

    /// The edge with internal id `id` and its index.
    pub fn edge_by_eid(&self, id: ElementId) -> Option<(usize, &Edge)> {
        self.edges.iter().enumerate().find(|(_, e)| e.eid == id)
    }

    /// True when `inner` is `outer` or inside it.
    pub fn is_within(&self, inner: ElementId, outer: ElementId) -> bool {
        let mut cur = Some(inner);
        let mut guard = 0;
        while let Some(c) = cur {
            if c == outer {
                return true;
            }
            guard += 1;
            if guard > self.items.len() + 1 {
                return false;
            }
            cur = self.items.get(&c).and_then(|i| i.parent);
        }
        false
    }

    /// How many composites enclose `id`.
    pub fn ancestors(&self, id: ElementId) -> usize {
        let mut n = 0;
        let mut cur = self.items.get(&id).and_then(|i| i.parent);
        while let Some(p) = cur {
            n += 1;
            if n > self.items.len() {
                break;
            }
            cur = self.items.get(&p).and_then(|i| i.parent);
        }
        n
    }

    /// Every item below `id`, nearest first (not `id` itself).
    pub fn descendants(&self, id: ElementId) -> Vec<ElementId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(c) = stack.pop() {
            if let Some(i) = self.items.get(&c) {
                for &ch in &i.scope.children {
                    out.push(ch);
                    stack.push(ch);
                }
            }
        }
        out
    }

    /// Rebuild `by_id` after ids changed.
    pub fn reindex(&mut self) {
        self.by_id = self
            .items
            .values()
            .filter_map(|i| i.id.clone().map(|id| (id, i.eid)))
            .collect();
    }

    /// The Mermaid id of an item, if it has one.
    pub fn mermaid_id(&self, id: ElementId) -> Option<&str> {
        self.items.get(&id).and_then(|i| i.id.as_deref())
    }

    /// Layout keys of all items and edges (ADR-0003): the id, or `kind:parent#k` for id-less
    /// items and `from→to#k` for edges.
    pub fn layout_keys(&self) -> HashMap<ElementId, String> {
        let mut keys = HashMap::new();
        let mut stack: Vec<(Option<ElementId>, String)> = vec![(None, "root".to_owned())];
        while let Some((parent, pkey)) = stack.pop() {
            let Some(scope) = self.scope_of(parent) else { continue };
            let (mut spaces, mut blocks) = (0, 0);
            for &c in &scope.children {
                let Some(it) = self.items.get(&c) else { continue };
                let key = match (&it.id, it.kind) {
                    (Some(id), _) => id.clone(),
                    (None, Kind::Space) => {
                        spaces += 1;
                        format!("space:{pkey}#{}", spaces - 1)
                    }
                    (None, _) => {
                        blocks += 1;
                        format!("block:{pkey}#{}", blocks - 1)
                    }
                };
                keys.insert(c, key.clone());
                if it.kind == Kind::Composite {
                    stack.push((Some(c), key));
                }
            }
        }
        let mut seen: HashMap<(ElementId, ElementId), usize> = HashMap::new();
        for e in &self.edges {
            let k = seen.entry((e.from, e.to)).or_insert(0);
            let a = self.mermaid_id(e.from).unwrap_or("?");
            let b = self.mermaid_id(e.to).unwrap_or("?");
            keys.insert(e.eid, format!("{a}\u{2192}{b}#{k}"));
            *k += 1;
        }
        keys
    }

    /// Recompute the span map from the sites.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for it in self.items.values() {
            let s = match it.kind {
                Kind::Composite => it.comp.as_ref().map(|c| c.block.clone()),
                Kind::Space => Some(it.site.clone()),
                _ => it.mentions.first().map(|x| x.span.clone()),
            };
            if let Some(s) = s {
                m.insert(it.eid, s);
            }
        }
        for e in &self.edges {
            let a = self.items.get(&e.left.0).and_then(|i| i.mentions.get(e.left.1));
            let b = self.items.get(&e.right.0).and_then(|i| i.mentions.get(e.right.1));
            if let (Some(a), Some(b)) = (a, b) {
                m.insert(e.eid, a.span.start..b.span.end.max(a.span.start));
            }
        }
        self.span_map = SpanMap { spans: m };
    }

    /// The kind id.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("block")
    }
}

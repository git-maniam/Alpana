//! The flowchart semantic model (spec §12.1): [`GraphModel`] with its nodes, edges, subgraphs and
//! styling statements, the CST node kinds the parser produces, and the [`DiagramModel`]
//! implementation.
//!
//! # For the edits worker: what the parser records
//!
//! Every element keeps the source spans it was read from (absolute byte offsets into the text the
//! model was parsed from; the same text as `Cst::text`):
//!
//! * [`NodeSpans`] for a node: every mention of its id, the statement and the exact span of its
//!   effective label and shape (classic delimiters or `@{ }` values), `:::class` marks and the
//!   `@{ }` blocks with one span per key.
//! * [`EdgeSpans`] for an edge: the enclosing statement, both endpoint tokens, the whole
//!   operator, the label and the edge id.
//! * [`SubgraphSpans`] for a subgraph: the header tokens, the whole block and the `end` keyword.
//! * Statement lists ([`ClassDef`], [`ClassAssign`], [`StyleStmt`], [`LinkStyle`], [`Click`],
//!   [`Passthrough`]) carry the span of their statement.
//!
//! Spans never include surrounding whitespace, comments or the `;` terminator, except where a
//! field says so.
//!
//! # CST node kinds
//!
//! One CST node per statement, kinds in [`nk`]. A subgraph node contains its header tokens, the
//! statement nodes of its body and the `end` keyword token. Tokens are fine-grained: ids, shape
//! delimiters, label text, operators, `&`, `@{ }` blocks and `:::` marks are separate tokens, and
//! whitespace between them is a `Whitespace` token inside the node.

use super::dialect::{Dialect, MetaClass};
use super::shapes;
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::DiagramTypeId;
use alp_core::ElementId;
use alp_mermaid_common::diag::{QuickFix, Severity, Span, TextEdit};
use alp_mermaid_common::Diagnostic;
use indexmap::IndexMap;
use std::any::Any;
use std::collections::{HashMap, HashSet};

/// CST node kinds of the flowchart parser (see the module docs).
pub mod nk {
    use alp_mermaid_common::cst::NodeKind;

    /// `flowchart TD` / `graph LR` (and a trailing `;`).
    pub const HEADER: NodeKind = NodeKind(1);
    /// A vertex statement: a node, `A & B`, a chain `A --> B --> C`, `id@{ … }` metadata, with
    /// every `:::class` suffix and an optional `;`.
    pub const VERTEX: NodeKind = NodeKind(2);
    /// `subgraph … end`. Children: the statements of the body.
    pub const SUBGRAPH: NodeKind = NodeKind(3);
    /// `direction TB`.
    pub const DIRECTION: NodeKind = NodeKind(4);
    /// `classDef a,b css`.
    pub const CLASSDEF: NodeKind = NodeKind(5);
    /// `class A,B name`.
    pub const CLASS: NodeKind = NodeKind(6);
    /// `style id css`.
    pub const STYLE: NodeKind = NodeKind(7);
    /// `linkStyle 0,1 css`.
    pub const LINKSTYLE: NodeKind = NodeKind(8);
    /// `click id …`.
    pub const CLICK: NodeKind = NodeKind(9);
    /// `accTitle: …` or `accDescr: …` / `accDescr { … }`.
    pub const ACC: NodeKind = NodeKind(10);
    /// A statement that could not be understood, kept verbatim (one token). Same value as
    /// [`NodeKind::ERROR`].
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// Longest id or label the model accepts (bytes); longer input is an error.
pub const MAX_NAME_LEN: usize = 4096;

// ---- small value types ------------------------------------------------------------------

/// Layout direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Top to bottom.
    TB,
    /// Top-down (same as TB).
    TD,
    /// Bottom to top.
    BT,
    /// Right to left.
    RL,
    /// Left to right.
    LR,
}

impl Direction {
    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::TB => "TB",
            Direction::TD => "TD",
            Direction::BT => "BT",
            Direction::RL => "RL",
            Direction::LR => "LR",
        }
    }

    /// Parse `TB`, `TD`, `BT`, `RL`, `LR` and Mermaid's symbol forms (`<` = RL, `>` = LR,
    /// `^` = BT, `v` = TB).
    pub fn parse(s: &str) -> Option<Direction> {
        Some(match s {
            "TB" | "v" => Direction::TB,
            "TD" => Direction::TD,
            "BT" | "^" => Direction::BT,
            "RL" | "<" => Direction::RL,
            "LR" | ">" => Direction::LR,
            _ => return None,
        })
    }
}

/// A node, edge or subgraph label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The label exactly as written between its delimiters (quotes and backticks included).
    /// Empty for labels created in memory.
    pub raw: String,
    /// The text to display: quotes and backticks removed, entity codes decoded, plain labels
    /// trimmed. `<br/>` and inline icons (`fa:fa-car`) stay as written.
    pub text: String,
    /// True for a markdown string (``"`…`"``).
    pub markdown: bool,
    /// True when the source used double quotes.
    pub quoted: bool,
}

impl Label {
    /// A plain label created in memory.
    pub fn plain(text: impl Into<String>) -> Label {
        Label {
            raw: String::new(),
            text: text.into(),
            markdown: false,
            quoted: false,
        }
    }

    /// A markdown label created in memory.
    pub fn markdown(text: impl Into<String>) -> Label {
        Label {
            raw: String::new(),
            text: text.into(),
            markdown: true,
            quoted: true,
        }
    }

    /// Interpret the text between a pair of delimiters (see [`Label::raw`]).
    pub fn from_source(raw: &str) -> Label {
        let t = raw.trim();
        let bytes = t.as_bytes();
        if bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
            let inner = &t[1..t.len() - 1];
            if !inner.contains('"') {
                return Label::from_quoted_inner(raw, inner);
            }
        }
        // Plain text; quotes inside are dropped like Mermaid joins the string parts.
        let decoded = alp_mermaid_common::entities::decode_entities(&t.replace('"', ""));
        Label {
            raw: raw.to_string(),
            text: decoded,
            markdown: false,
            quoted: false,
        }
    }

    /// Interpret the content of a quoted string (without the quotes).
    pub fn from_quoted_inner(raw: &str, inner: &str) -> Label {
        let md = inner.len() >= 2 && inner.starts_with('`') && inner.ends_with('`');
        let content = if md {
            &inner[1..inner.len() - 1]
        } else {
            inner
        };
        // Mermaid rejects `""`, so an empty label is written `" "`: blank text reads as empty.
        let blank = !md && content.trim().is_empty();
        Label {
            raw: raw.to_string(),
            text: if blank {
                String::new()
            } else {
                alp_mermaid_common::entities::decode_entities(content)
            },
            markdown: md,
            quoted: true,
        }
    }
}

/// The value of one `key: value` entry of an `@{ }` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaValue {
    /// The value without quotes.
    pub text: String,
    /// True when it was written in quotes (kept so the serializer writes it the same way).
    pub quoted: bool,
}

impl MetaValue {
    /// A bare value.
    pub fn bare(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            quoted: false,
        }
    }

    /// A quoted value.
    pub fn quoted(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            quoted: true,
        }
    }
}

/// Line style of an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineStyle {
    /// `---`, `-->`.
    Solid,
    /// `-.-`, `-.->`.
    Dotted,
    /// `===`, `==>`.
    Thick,
    /// `~~~` (layout only).
    Invisible,
}

impl LineStyle {
    /// Property value (`"solid"`, …).
    pub fn as_str(self) -> &'static str {
        match self {
            LineStyle::Solid => "solid",
            LineStyle::Dotted => "dotted",
            LineStyle::Thick => "thick",
            LineStyle::Invisible => "invisible",
        }
    }

    /// Inverse of [`LineStyle::as_str`].
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "solid" => LineStyle::Solid,
            "dotted" => LineStyle::Dotted,
            "thick" => LineStyle::Thick,
            "invisible" => LineStyle::Invisible,
            _ => return None,
        })
    }
}

/// What is drawn at one end of an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marker {
    /// Nothing (plain line).
    None,
    /// Arrow head (`>` / `<`).
    Arrow,
    /// Circle (`o`).
    Circle,
    /// Cross (`x`).
    Cross,
}

impl Marker {
    /// Property value (`"none"`, `"arrow"`, `"circle"`, `"cross"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Marker::None => "none",
            Marker::Arrow => "arrow",
            Marker::Circle => "circle",
            Marker::Cross => "cross",
        }
    }

    /// Inverse of [`Marker::as_str`].
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => Marker::None,
            "arrow" => Marker::Arrow,
            "circle" => Marker::Circle,
            "cross" => Marker::Cross,
            _ => return None,
        })
    }
}

// ---- spans recorded by the parser ---------------------------------------------------------

/// One `key: value` entry inside an `@{ }` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataEntry {
    /// Key as written.
    pub key: String,
    /// The key token.
    pub key_span: Span,
    /// The value token, quotes included.
    pub value_span: Span,
}

/// One `@{ … }` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSpans {
    /// From `@` to the closing `}`.
    pub block: Span,
    /// The statement the block is in (the statement of the whole `id@{ … }` or node).
    pub stmt: Span,
    /// The entries in order.
    pub entries: Vec<DataEntry>,
}

/// Where a node's shape is written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ShapeSite {
    /// Not written: the default shape (rect) or implied by an `icon`/`img` key.
    #[default]
    None,
    /// Classic delimiters: replace `open` and `close` to change the shape.
    Classic {
        /// The opening delimiter token(s), for example `[(`.
        open: Span,
        /// The closing delimiter token(s), for example `)]`.
        close: Span,
    },
    /// `shape: value` inside an `@{ }` block: the value token.
    Data {
        /// The value token, quotes included.
        value: Span,
    },
}

/// Where a node's label is written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LabelSite {
    /// No label written (the id is the label).
    #[default]
    None,
    /// Between classic delimiters; the span covers the whole content, quotes included.
    Classic(Span),
    /// `label: value` inside an `@{ }` block: the value token, quotes included.
    Data(Span),
}

/// How an id is mentioned in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MentionRole {
    /// In a vertex statement (a declaration, an edge end, an `id@{ }` statement).
    Vertex,
    /// In the id list of a `class` statement.
    ClassTarget,
    /// In a `style` statement.
    StyleTarget,
    /// In a `click` statement.
    ClickTarget,
    /// The id of a `subgraph` header.
    SubgraphHeader,
    /// In the list of a `classDef`: this is a class name, not an element id.
    ClassName,
}

/// One occurrence of an id in the text, for renames and deletions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The id token.
    pub span: Span,
    /// The statement containing it.
    pub stmt: Span,
    /// What kind of statement.
    pub role: MentionRole,
}

/// Source spans of a node.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeSpans {
    /// The statement that defines the node: the one that wrote its effective label or shape, or
    /// else the first mention's statement.
    pub stmt: Span,
    /// The first mention's id token.
    pub id: Span,
    /// The effective label.
    pub label: LabelSite,
    /// The effective shape.
    pub shape: ShapeSite,
    /// Every `@{ }` block of the node, in order.
    pub data: Vec<DataSpans>,
    /// Every `:::name` mark (the whole `:::name` including the colons).
    pub class_marks: Vec<Span>,
}

/// How an edge label is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelForm {
    /// No label.
    #[default]
    None,
    /// `-->|text|`.
    Pipe,
    /// `-- text -->`.
    Inline,
}

/// Source spans of an edge.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EdgeSpans {
    /// The vertex statement containing the edge. In a chain or a fan (`A & B --> C`) several
    /// edges share it.
    pub stmt: Span,
    /// The source endpoint's id token (shared by the fan-out edges of one source).
    pub from: Span,
    /// The target endpoint's id token.
    pub to: Span,
    /// The whole operator: for the inline form from the start link to the end of the end link
    /// (`-- text -->`); for the pipe form the link token only (`-->`).
    pub op: Span,
    /// How the label is written.
    pub label_form: LabelForm,
    /// Inline form: the start link token (`--`). Pipe form and no label: `None`.
    pub op_start: Option<Span>,
    /// The link token that carries the line style, markers and length (`-->`; in the inline form
    /// the end link).
    pub link: Span,
    /// The label content, quotes included (between the pipes, or the inline text).
    pub label: Option<Span>,
    /// The `|text|` including the pipes (pipe form only).
    pub label_with_pipes: Option<Span>,
    /// The edge id token without `@` (`e1` in `e1@-->`).
    pub id: Option<Span>,
    /// Every `@{ }` block of the edge (`e1@{ animate: true }`).
    pub data: Vec<DataSpans>,
    /// Set when the next id starts with `o` or `x` right after an operator that ends in a line
    /// character: the position where a space must go (the caller warns, spec §12.1).
    pub ox_hazard: Option<Span>,
}

/// Source spans of a subgraph.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubgraphSpans {
    /// From `subgraph` to the end of `end` (the whole block, no trivia).
    pub block: Span,
    /// The header line: `subgraph` to the end of the title.
    pub header: Span,
    /// The `subgraph` keyword.
    pub keyword: Span,
    /// The id token when the header has one.
    pub id: Option<Span>,
    /// The title content (quotes included): between `[` and `]`, or the quoted string.
    pub title: Option<Span>,
    /// The `end` keyword; `None` when the block is unterminated.
    pub end: Option<Span>,
    /// The statement of the first `direction` inside this subgraph, and its value token.
    pub direction: Option<(Span, Span)>,
    /// Every `@{ }` block (`id@{ view: collapsed }`).
    pub data: Vec<DataSpans>,
}

// ---- elements ------------------------------------------------------------------------------

/// A node.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order (source order of first mention).
    pub seq: u32,
    /// Mermaid id.
    pub name: String,
    /// The label, `None` when the id is shown.
    pub label: Option<Label>,
    /// Canonical shape key ([`shapes::SHAPES`]); an unknown name is kept as written (and
    /// reported by `validate`).
    pub shape: String,
    /// Metadata keys other than `shape` and `label` (`icon`, `form`, `pos`, `h`, `img`, `w`,
    /// `constraint` and unknown keys), in written order.
    pub meta: IndexMap<String, MetaValue>,
    /// Classes from `:::name` marks, in order (classes from `class` statements are in
    /// [`GraphModel::class_assigns`]).
    pub classes: Vec<String>,
    /// Id of the containing subgraph.
    pub parent: Option<String>,
    /// Name of the non-semantic block (`global`) the node was declared in. The node itself stays
    /// in `parent`; the serializer writes it back inside the block.
    pub region: Option<String>,
    /// The shape alias the node was written with (`task` for `rounded`); `shape` holds the
    /// canonical key.
    pub alias: Option<String>,
    /// The leading keyword of a keyword node (`connector`).
    pub keyword: Option<&'static str>,
    /// Source spans.
    pub spans: NodeSpans,
}

impl Node {
    /// The text the node displays: its label, or the id.
    pub fn display_text(&self) -> &str {
        self.label
            .as_ref()
            .map_or(self.name.as_str(), |l| l.text.as_str())
    }
}

/// An edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order.
    pub seq: u32,
    /// The edge id (`e1` in `e1@-->`).
    pub name: Option<String>,
    /// Source endpoint: a node id or a subgraph id.
    pub from: String,
    /// Target endpoint.
    pub to: String,
    /// Line style.
    pub line: LineStyle,
    /// Marker at the source end (`<`, `o`, `x`); Mermaid only has one when it equals `end`.
    pub start: Marker,
    /// Marker at the target end.
    pub end: Marker,
    /// Label.
    pub label: Option<Label>,
    /// Minimum length in ranks (1 = `-->`, 2 = `--->`).
    pub min_len: u32,
    /// Metadata (`animate`, `animation`, `curve`, `step`, unknown keys).
    pub meta: IndexMap<String, MetaValue>,
    /// Id of the subgraph whose body contains the statement; `None` at top level.
    pub scope: Option<String>,
    /// Source spans.
    pub spans: EdgeSpans,
}

/// A subgraph.
#[derive(Debug, Clone, PartialEq)]
pub struct Subgraph {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order.
    pub seq: u32,
    /// Mermaid id. When the header gave none, Mermaid's generated `subGraphN` (or the keyword
    /// plus a counter for a container keyword without ids).
    pub name: String,
    /// The container keyword that opened the block (`subgraph`, `flow`, `global`).
    pub keyword: &'static str,
    /// False for a region marker (`global`): not an element, its nodes stay at top level.
    pub semantic: bool,
    /// False when the id was generated (`subgraph "My title"`).
    pub explicit_id: bool,
    /// The title (equal to the id when the header has no `[title]`).
    pub title: Label,
    /// `direction` statement inside the block.
    pub direction: Option<Direction>,
    /// Enclosing subgraph.
    pub parent: Option<String>,
    /// Metadata (`view: collapsed`).
    pub meta: IndexMap<String, MetaValue>,
    /// Classes from `:::name` marks (not valid on subgraphs; kept for symmetry, always empty from
    /// the parser).
    pub classes: Vec<String>,
    /// Source spans.
    pub spans: SubgraphSpans,
}

/// `classDef a,b css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    /// Class names (`default` applies to all unclassed nodes).
    pub names: Vec<String>,
    /// The CSS declarations as written (`fill:#f9f,stroke:#333`), without a trailing `;`.
    pub css: String,
    /// The statement.
    pub span: Span,
    /// The css text.
    pub css_span: Span,
}

/// `class A,B name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassAssign {
    /// Targets: node, edge or subgraph ids.
    pub targets: Vec<String>,
    /// The class name.
    pub class: String,
    /// The statement.
    pub span: Span,
}

/// `style id css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleStmt {
    /// Target id.
    pub target: String,
    /// CSS declarations as written.
    pub css: String,
    /// The statement.
    pub span: Span,
    /// The css text.
    pub css_span: Span,
}

/// Which edges a `linkStyle` applies to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// `default`.
    Default,
    /// Edge indices in creation order.
    Indices(Vec<usize>),
}

/// `linkStyle <default|n,n> [interpolate curve] [css]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkStyle {
    /// The edges.
    pub target: LinkTarget,
    /// `interpolate <curve>`.
    pub interpolate: Option<String>,
    /// CSS declarations as written (may be empty with `interpolate`).
    pub css: String,
    /// The statement.
    pub span: Span,
}

/// What a `click` does. The app never runs callbacks; links open only on ⌘-click after a
/// confirmation (CLAUDE.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickAction {
    /// `click A callback` or `click A call callback(args)`.
    Callback {
        /// Function name.
        name: String,
        /// `Some` when written with `call` and parentheses: the text between them.
        args: Option<String>,
    },
    /// `click A "url"` or `click A href "url"`.
    Link {
        /// The url without quotes.
        url: String,
        /// Written with the `href` keyword.
        href: bool,
    },
}

/// `click id …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Click {
    /// Target id.
    pub target: String,
    /// The action.
    pub action: ClickAction,
    /// Tooltip text without quotes.
    pub tooltip: Option<String>,
    /// `_blank`, `_self`, `_parent` or `_top`.
    pub link_target: Option<String>,
    /// The statement.
    pub span: Span,
}

/// A statement that was not understood and is kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passthrough {
    /// The statement's span.
    pub span: Span,
    /// Its text.
    pub text: String,
}

/// `accTitle` / `accDescr`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acc {
    /// The text (multi-line for the block form).
    pub text: String,
    /// The statement.
    pub span: Span,
}

// ---- the model -----------------------------------------------------------------------------

/// A parsed flowchart.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphModel {
    /// The dialect this document is written in.
    pub dialect: &'static Dialect,
    /// The header keyword the document uses (one of `dialect.headers`; kept on save).
    pub header: &'static str,
    /// The direction after the header; `None` when absent (Mermaid defaults to TB).
    pub direction: Option<Direction>,
    /// Nodes by Mermaid id, in creation order.
    pub nodes: IndexMap<String, Node>,
    /// Edges in creation order (the order `linkStyle` indices count).
    pub edges: Vec<Edge>,
    /// Subgraphs in creation order (the order of their `subgraph` keywords). The tree is given
    /// by [`Subgraph::parent`] and [`Node::parent`].
    pub subgraphs: Vec<Subgraph>,
    /// `classDef` statements in order.
    pub class_defs: Vec<ClassDef>,
    /// `class` statements in order.
    pub class_assigns: Vec<ClassAssign>,
    /// `style` statements in order.
    pub styles: Vec<StyleStmt>,
    /// `linkStyle` statements in order.
    pub link_styles: Vec<LinkStyle>,
    /// `click` statements in order.
    pub clicks: Vec<Click>,
    /// `accTitle`.
    pub acc_title: Option<Acc>,
    /// `accDescr`.
    pub acc_descr: Option<Acc>,
    /// Statements kept verbatim.
    pub passthrough: Vec<Passthrough>,
    /// Every mention of every id, by id.
    pub mentions: HashMap<String, Vec<Mention>>,
    /// The header keyword token.
    pub header_span: Span,
    /// The direction token after the header.
    pub direction_span: Option<Span>,
    /// Element to statement spans.
    pub span_map: SpanMap,
    /// Next value of the creation counter.
    pub next_seq: u32,
}

impl GraphModel {
    /// An empty document in `dialect`, with the dialect's canonical header.
    pub fn new(dialect: &'static Dialect, direction: Option<Direction>) -> Self {
        GraphModel {
            dialect,
            header: dialect.headers.first().copied().unwrap_or(""),
            direction,
            nodes: IndexMap::new(),
            edges: Vec::new(),
            subgraphs: Vec::new(),
            class_defs: Vec::new(),
            class_assigns: Vec::new(),
            styles: Vec::new(),
            link_styles: Vec::new(),
            clicks: Vec::new(),
            acc_title: None,
            acc_descr: None,
            passthrough: Vec::new(),
            mentions: HashMap::new(),
            header_span: 0..0,
            direction_span: None,
            span_map: SpanMap::default(),
            next_seq: 0,
        }
    }

    /// The subgraph with Mermaid id `name`.
    pub fn subgraph(&self, name: &str) -> Option<&Subgraph> {
        self.subgraphs.iter().find(|s| s.name == name)
    }

    /// True when `name` is the id of a subgraph.
    pub fn is_subgraph(&self, name: &str) -> bool {
        self.subgraphs.iter().any(|s| s.name == name)
    }

    /// The internal id of the element an edge endpoint `name` refers to: a subgraph if one has
    /// that id, else the node.
    pub fn resolve(&self, name: &str) -> Option<ElementId> {
        self.subgraph(name)
            .map(|s| s.eid)
            .or_else(|| self.nodes.get(name).map(|n| n.eid))
    }

    /// The node with internal id `id`.
    pub fn node_by_eid(&self, id: ElementId) -> Option<&Node> {
        self.nodes.values().find(|n| n.eid == id)
    }

    /// The edge with internal id `id`.
    pub fn edge_by_eid(&self, id: ElementId) -> Option<&Edge> {
        self.edges.iter().find(|e| e.eid == id)
    }

    /// The subgraph with internal id `id`.
    pub fn subgraph_by_eid(&self, id: ElementId) -> Option<&Subgraph> {
        self.subgraphs.iter().find(|s| s.eid == id)
    }

    /// Every class applied to the node, edge or subgraph `name`: `:::` marks first, then
    /// `class` statements in order, without duplicates.
    pub fn effective_classes(&self, name: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(n) = self.nodes.get(name) {
            out.extend(n.classes.iter().cloned());
        }
        for a in &self.class_assigns {
            if a.targets.iter().any(|t| t == name) && !out.contains(&a.class) {
                out.push(a.class.clone());
            }
        }
        out
    }

    /// The `style` css strings for `name`, in order.
    pub fn styles_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a StyleStmt> + 'a {
        self.styles.iter().filter(move |s| s.target == name)
    }

    /// The layout key of an edge: its edge id, or `from→to#k` with `k` the index among the
    /// id-less edges with the same endpoints.
    pub fn edge_layout_key(&self, index: usize) -> String {
        let e = &self.edges[index];
        if let Some(n) = &e.name {
            return n.clone();
        }
        let k = self.edges[..index]
            .iter()
            .filter(|o| o.name.is_none() && o.from == e.from && o.to == e.to)
            .count();
        format!("{}\u{2192}{}#{}", e.from, e.to, k)
    }

    /// Hand out the next creation sequence number.
    pub fn bump_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq += 1;
        s
    }

    /// Reassign `ElementId`s sequentially from 1 in creation order (what the parser does at the
    /// end) and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut order: Vec<(u32, u8, usize)> = Vec::new();
        for (i, n) in self.nodes.values().enumerate() {
            order.push((n.seq, 0, i));
        }
        for (i, e) in self.edges.iter().enumerate() {
            order.push((e.seq, 1, i));
        }
        for (i, s) in self.subgraphs.iter().enumerate() {
            order.push((s.seq, 2, i));
        }
        order.sort_unstable();
        for (n, &(_, kind, i)) in order.iter().enumerate() {
            let id = ElementId(n as u64 + 1);
            match kind {
                0 => {
                    if let Some((_, node)) = self.nodes.get_index_mut(i) {
                        node.eid = id;
                    }
                }
                1 => self.edges[i].eid = id,
                _ => self.subgraphs[i].eid = id,
            }
        }
        self.rebuild_span_map();
    }

    /// Recompute [`GraphModel::span_map`] from the element spans.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for n in self.nodes.values() {
            m.insert(n.eid, n.spans.stmt.clone());
        }
        for e in &self.edges {
            m.insert(e.eid, e.spans.stmt.clone());
        }
        for s in self.subgraphs.iter().filter(|s| s.semantic) {
            m.insert(s.eid, s.spans.block.clone());
        }
        self.span_map = SpanMap { spans: m };
    }

    /// Ancestor chain of a subgraph id, nearest first.
    pub fn ancestors_of_subgraph(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = self.subgraph(name).and_then(|s| s.parent.clone());
        let mut guard = 0;
        while let Some(p) = cur {
            guard += 1;
            if guard > 2000 || out.contains(&p) {
                break;
            }
            cur = self.subgraph(&p).and_then(|s| s.parent.clone());
            out.push(p);
        }
        out
    }

    fn sorted_refs(&self) -> Vec<(u32, ElementRef)> {
        let mut out =
            Vec::with_capacity(self.nodes.len() + self.edges.len() + self.subgraphs.len());
        for (ord_node, n) in (0u32..).zip(self.nodes.values()) {
            out.push((
                n.seq,
                ElementRef {
                    id: n.eid,
                    kind: ElementKind::new(
                        n.keyword
                            .and_then(|k| self.dialect.keyword_node(k))
                            .map_or("node", |k| k.element_kind),
                    ),
                    mermaid_id: Some(n.name.clone()),
                    label: n.display_text().to_string(),
                    parent: n
                        .parent
                        .as_deref()
                        .and_then(|p| self.subgraph(p))
                        .map(|s| s.eid),
                    ends: None,
                    layout_key: n.name.clone(),
                    ordinal: ord_node,
                    is_container: false,
                },
            ));
        }
        for (i, e) in self.edges.iter().enumerate() {
            let ends = match (self.resolve(&e.from), self.resolve(&e.to)) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => None,
            };
            out.push((
                e.seq,
                ElementRef {
                    id: e.eid,
                    kind: ElementKind::new("edge"),
                    mermaid_id: e.name.clone(),
                    label: e.label.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
                    parent: e
                        .scope
                        .as_deref()
                        .and_then(|p| self.subgraph(p))
                        .map(|s| s.eid),
                    ends,
                    layout_key: self.edge_layout_key(i),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        for (i, s) in self
            .subgraphs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.semantic)
        {
            out.push((
                s.seq,
                ElementRef {
                    id: s.eid,
                    kind: ElementKind::new(self.container_kind(s)),
                    mermaid_id: Some(s.name.clone()),
                    label: s.title.text.clone(),
                    parent: s
                        .parent
                        .as_deref()
                        .and_then(|p| self.subgraph(p))
                        .map(|x| x.eid),
                    ends: None,
                    layout_key: s.name.clone(),
                    ordinal: i as u32,
                    is_container: true,
                },
            ));
        }
        out.sort_by_key(|(seq, r)| (*seq, kind_rank(r)));
        out
    }

    /// The `ElementKind` name of a container: the dialect's element kind for its keyword.
    pub fn container_kind(&self, s: &Subgraph) -> &'static str {
        self.dialect
            .container(s.keyword)
            .map_or("subgraph", |c| c.element_kind)
    }
}

fn kind_rank(r: &ElementRef) -> u8 {
    if r.is_container {
        2
    } else if r.ends.is_some() || r.kind.0 == "edge" {
        1
    } else {
        0
    }
}

/// Metadata keys that have a field of their own in some inspector, so they are never "extra".
const OWN_META_KEYS: &[&str] = &[
    "shape",
    "label",
    "icon",
    "img",
    "form",
    "pos",
    "h",
    "w",
    "constraint",
    "description",
    "instruction",
    "model",
    "params",
    "returns",
    "value",
    "example",
    "connectorRef",
    "protocol",
    "endpoint",
    "algorithm",
    "collapsed",
    "view",
    "row",
    "column",
    "step",
    "animate",
    "animation",
    "curve",
    "id",
    "type",
];

/// True when `key` of a node's `@{ }` block is one the editors give no field: the "extra
/// metadata" rows of the inspector.
pub(crate) fn is_extra_meta(d: &Dialect, key: &str) -> bool {
    !OWN_META_KEYS.contains(&key) && (d.open_meta() || !d.known_meta(MetaClass::Node, key))
}

fn meta_prop(meta: &IndexMap<String, MetaValue>, key: &str) -> Option<PropValue> {
    let v = meta.get(key)?;
    Some(match key {
        "h" | "w" | "step" | "row" | "column" => v
            .text
            .trim()
            .parse::<i64>()
            .map_or_else(|_| PropValue::Str(v.text.clone()), PropValue::Int),
        "animate" => match v.text.as_str() {
            "true" => PropValue::Bool(true),
            "false" => PropValue::Bool(false),
            other => PropValue::Str(other.to_string()),
        },
        _ => PropValue::Str(v.text.clone()),
    })
}

impl DiagramModel for GraphModel {
    fn kind_id(&self) -> DiagramTypeId {
        self.dialect.id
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
        if let Some(n) = self.node_by_eid(id) {
            return match key {
                "id" => Some(PropValue::Str(n.name.clone())),
                "label" => Some(PropValue::Str(n.display_text().to_string())),
                "markdown" => Some(PropValue::Bool(
                    n.label.as_ref().is_some_and(|l| l.markdown),
                )),
                "shape" => Some(PropValue::Str(
                    n.alias.clone().unwrap_or_else(|| n.shape.clone()),
                )),
                "classes" => Some(PropValue::Str(self.effective_classes(&n.name).join(" "))),
                "icon" | "form" | "pos" | "h" | "w" | "img" | "constraint" => {
                    meta_prop(&n.meta, key)
                }
                "extra_meta" => {
                    let rows: Vec<String> = n
                        .meta
                        .iter()
                        .filter(|(k, _)| is_extra_meta(self.dialect, k))
                        .map(|(k, v)| format!("{k}: {}", v.text))
                        .collect();
                    Some(if rows.is_empty() {
                        PropValue::None
                    } else {
                        PropValue::Str(rows.join("\n"))
                    })
                }
                _ => meta_prop(&n.meta, key),
            };
        }
        if let Some(e) = self.edge_by_eid(id) {
            return match key {
                "id" => e.name.clone().map(PropValue::Str),
                "label" => Some(PropValue::Str(
                    e.label.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
                )),
                "markdown" => Some(PropValue::Bool(
                    e.label.as_ref().is_some_and(|l| l.markdown),
                )),
                "line" => Some(PropValue::Str(e.line.as_str().into())),
                "start_marker" => Some(PropValue::Str(e.start.as_str().into())),
                "end_marker" => Some(PropValue::Str(e.end.as_str().into())),
                "min_len" => Some(PropValue::Int(i64::from(e.min_len))),
                "classes" => e
                    .name
                    .as_deref()
                    .map(|n| PropValue::Str(self.effective_classes(n).join(" "))),
                _ => meta_prop(&e.meta, key),
            };
        }
        if let Some(s) = self.subgraph_by_eid(id) {
            return match key {
                "id" => Some(PropValue::Str(s.name.clone())),
                "title" | "label" => Some(PropValue::Str(s.title.text.clone())),
                "markdown" => Some(PropValue::Bool(s.title.markdown)),
                "direction" => s.direction.map(|d| PropValue::Str(d.as_str().into())),
                "collapsed" => Some(PropValue::Bool(
                    s.meta.get("view").is_some_and(|v| v.text == "collapsed"),
                )),
                "classes" => Some(PropValue::Str(self.effective_classes(&s.name).join(" "))),
                _ => meta_prop(&s.meta, key),
            };
        }
        None
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => Some(PropValue::Str(
                self.direction.unwrap_or(Direction::TB).as_str().into(),
            )),
            "header" => Some(PropValue::Str(self.header.into())),
            "acc_title" => self
                .acc_title
                .as_ref()
                .map(|a| PropValue::Str(a.text.clone())),
            "acc_descr" => self
                .acc_descr
                .as_ref()
                .map(|a| PropValue::Str(a.text.clone())),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        validate(self)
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
        for n in self.nodes.values_mut() {
            if let Some(&new) = map.get(&n.eid) {
                n.eid = new;
            }
        }
        for e in &mut self.edges {
            if let Some(&new) = map.get(&e.eid) {
                e.eid = new;
            }
        }
        for s in &mut self.subgraphs {
            if let Some(&new) = map.get(&s.eid) {
                s.eid = new;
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

// ---- validation ----------------------------------------------------------------------------

fn diag(sev: Severity, span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(sev, span, code, msg)
}

/// Spans to rewrite to rename the id `name` to `to` everywhere it is mentioned.
fn rename_edits(f: &GraphModel, name: &str, to: &str) -> Vec<TextEdit> {
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut edits = Vec::new();
    for m in f.mentions.get(name).into_iter().flatten() {
        if m.role == MentionRole::ClassName {
            continue;
        }
        if seen.insert((m.span.start, m.span.end)) {
            edits.push(TextEdit {
                range: m.span.clone(),
                new_text: to.to_string(),
            });
        }
    }
    edits
}

/// Semantic diagnostics of the model (spec §12.1 Validation, §9.3).
fn validate(f: &GraphModel) -> Vec<Diagnostic> {
    let mut out = Vec::new();

    for n in f.nodes.values() {
        if n.name == "end" {
            let mut d = diag(
                Severity::Warning,
                n.spans.id.clone(),
                "end-keyword",
                "A node named `end` breaks the diagram: Mermaid reads it as the end of a subgraph. Use `End` or another id.",
            );
            let edits = rename_edits(f, "end", "End");
            if !edits.is_empty() && !f.nodes.contains_key("End") {
                d.fixes.push(QuickFix {
                    title: "Rename `end` to `End`".into(),
                    edits,
                });
            }
            out.push(d);
        }
        if let (Some(l), LabelSite::Classic(sp) | LabelSite::Data(sp)) = (&n.label, &n.spans.label)
        {
            if l.text == "end" && !l.quoted {
                let mut d = diag(
                    Severity::Warning,
                    sp.clone(),
                    "end-keyword",
                    "A label that is only `end` can break the diagram. Use `End` or quote the text.",
                );
                d.fixes.push(QuickFix {
                    title: "Capitalise to `End`".into(),
                    edits: vec![TextEdit {
                        range: sp.clone(),
                        new_text: "End".into(),
                    }],
                });
                out.push(d);
            }
        }
        let keyword_shape = n
            .keyword
            .and_then(|k| f.dialect.keyword_node(k))
            .is_some_and(|k| k.shape == n.shape);
        if shapes::lookup(&n.shape).is_none() && !keyword_shape {
            let span = match &n.spans.shape {
                ShapeSite::Data { value } => value.clone(),
                _ => n.spans.id.clone(),
            };
            let (msg, fix) = match shapes::suggest(&n.shape) {
                Some(s) => (
                    format!("Unknown shape `{}`. Did you mean `{s}`?", n.shape),
                    Some(s),
                ),
                None => (
                    format!(
                        "Unknown shape `{}`. See the shape list in the palette or the Mermaid docs.",
                        n.shape
                    ),
                    None,
                ),
            };
            let mut d = diag(Severity::Error, span.clone(), "unknown-shape", msg);
            if let (Some(s), ShapeSite::Data { .. }) = (fix, &n.spans.shape) {
                d.fixes.push(QuickFix {
                    title: format!("Change to `{s}`"),
                    edits: vec![TextEdit {
                        range: span,
                        new_text: s.to_string(),
                    }],
                });
            }
            out.push(d);
        }
        for d in n.spans.data.iter() {
            for e in &d.entries {
                if !f.dialect.known_meta(MetaClass::Node, &e.key) {
                    out.push(meta_warning(f.dialect, "node", &e.key, &e.key_span));
                }
            }
        }
    }

    for e in &f.edges {
        if let Some(sp) = &e.spans.ox_hazard {
            let mut d = diag(
                Severity::Warning,
                sp.clone(),
                "edge-marker-adjacent",
                "An id starting with `o` or `x` right after a line operator is read as a circle or cross end. Put a space after the operator.",
            );
            d.fixes.push(QuickFix {
                title: "Insert a space".into(),
                edits: vec![TextEdit {
                    range: sp.start..sp.start,
                    new_text: " ".into(),
                }],
            });
            out.push(d);
        }
        if e.start != Marker::None && e.start != e.end {
            out.push(diag(
                Severity::Error,
                e.spans.link.clone(),
                "edge-markers-differ",
                "Mermaid only supports a start marker equal to the end marker (`<-->`, `o--o`, `x--x`).",
            ));
        }
        for d in &e.spans.data {
            for en in &d.entries {
                if !f.dialect.known_meta(MetaClass::Edge, &en.key) {
                    out.push(meta_warning(f.dialect, "edge", &en.key, &en.key_span));
                }
            }
        }
    }

    for s in f.subgraphs.iter().filter(|s| s.semantic) {
        if s.name == "end" {
            out.push(diag(
                Severity::Warning,
                s.spans.id.clone().unwrap_or_else(|| s.spans.header.clone()),
                "end-keyword",
                "A subgraph named `end` breaks the diagram. Use `End` or another id.",
            ));
        }
        for d in &s.spans.data {
            for en in &d.entries {
                if !f.dialect.known_meta(MetaClass::Container, &en.key) {
                    out.push(meta_warning(f.dialect, s.keyword, &en.key, &en.key_span));
                }
            }
        }
    }

    let n_edges = f.edges.len();
    for ls in &f.link_styles {
        if let LinkTarget::Indices(ix) = &ls.target {
            if let Some(&bad) = ix.iter().find(|&&i| i >= n_edges) {
                out.push(diag(
                    Severity::Warning,
                    ls.span.clone(),
                    "linkstyle-index",
                    format!(
                        "linkStyle index {bad} is out of range: the diagram has {n_edges} edge(s), numbered from 0."
                    ),
                ));
            }
        }
    }

    // Unused classes and unknown targets.
    let mut used: HashSet<&str> = HashSet::new();
    for n in f.nodes.values() {
        used.extend(n.classes.iter().map(String::as_str));
    }
    for a in &f.class_assigns {
        used.insert(a.class.as_str());
    }
    for cd in &f.class_defs {
        for name in &cd.names {
            if name != "default" && !used.contains(name.as_str()) {
                out.push(diag(
                    Severity::Warning,
                    cd.span.clone(),
                    "unused-classdef",
                    format!("The class `{name}` is defined but never used."),
                ));
            }
        }
    }
    for a in &f.class_assigns {
        for t in &a.targets {
            let known = f.nodes.contains_key(t)
                || f.is_subgraph(t)
                || f.edges
                    .iter()
                    .any(|e| e.name.as_deref() == Some(t.as_str()));
            if !known {
                out.push(diag(
                    Severity::Warning,
                    a.span.clone(),
                    "unknown-id",
                    format!("`class` refers to `{t}`, which is not declared."),
                ));
            }
        }
    }
    for c in &f.clicks {
        if !f.nodes.contains_key(&c.target) && !f.is_subgraph(&c.target) {
            out.push(diag(
                Severity::Warning,
                c.span.clone(),
                "unknown-id",
                format!("`click` refers to `{}`, which is not declared.", c.target),
            ));
        }
    }
    if let Some(extra) = f.dialect.validate_extra {
        out.extend(extra(f));
    }
    out
}

/// The warning for a metadata key the dialect does not accept silently.
fn meta_warning(d: &Dialect, class: &str, key: &str, span: &Span) -> Diagnostic {
    let msg = if d.open_meta() {
        format!("Mermaid removes the metadata key `{key}`; it is kept as written.")
    } else {
        format!("Mermaid does not know the {class} metadata key `{key}`; it is kept as written.")
    };
    diag(Severity::Warning, span.clone(), "unknown-metadata-key", msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_from_source_forms() {
        let l = Label::from_source(" Hello ");
        assert_eq!(
            (l.text.as_str(), l.quoted, l.markdown),
            ("Hello", false, false)
        );
        let l = Label::from_source("\"A double quote:#quot;\"");
        assert_eq!(l.text, "A double quote:\"");
        assert!(l.quoted);
        let l = Label::from_source("\"`This **is** _Markdown_`\"");
        assert!(l.markdown);
        assert_eq!(l.text, "This **is** _Markdown_");
        let l = Label::from_source("say \"hi\" now");
        assert!(!l.quoted);
        assert_eq!(l.text, "say hi now");
    }

    #[test]
    fn a_blank_quoted_label_reads_as_empty() {
        let l = Label::from_source("\" \"");
        assert_eq!(l.text, "");
        assert!(l.quoted && !l.markdown);
        assert_eq!(l.raw, "\" \"");
        // Backtick text is markdown, not blank.
        assert_eq!(Label::from_source("\"` `\"").text, " ");
    }

    #[test]
    fn direction_forms() {
        assert_eq!(Direction::parse("TD"), Some(Direction::TD));
        assert_eq!(Direction::parse(">"), Some(Direction::LR));
        assert_eq!(Direction::parse("td"), None);
    }

    #[test]
    fn enums_roundtrip_strings() {
        for l in [
            LineStyle::Solid,
            LineStyle::Dotted,
            LineStyle::Thick,
            LineStyle::Invisible,
        ] {
            assert_eq!(LineStyle::parse(l.as_str()), Some(l));
        }
        for m in [Marker::None, Marker::Arrow, Marker::Circle, Marker::Cross] {
            assert_eq!(Marker::parse(m.as_str()), Some(m));
        }
    }

    #[test]
    fn node_kind_error_matches_common() {
        assert_eq!(nk::ERROR, alp_mermaid_common::cst::NodeKind::ERROR);
    }
}

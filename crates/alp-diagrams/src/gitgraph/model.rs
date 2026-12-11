//! The GitGraph model: the statement list exactly as written, plus the replay that gives it
//! meaning ([`super::replay`]). Code is the source of truth, so the model keeps statements, not a
//! commit graph; lanes, parents and positions are derived and recomputed after every change.
//!
//! Every statement remembers the span it was parsed from (`span`) and its place in the parsed
//! text (`origin`). A command changes the list; the planner ([`super::plan`]) compares the list
//! before and after through `origin` and rewrites only the lines that differ.

use super::replay::{self, Replay};
use alp_core::model::SpanMap;
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::Span;
use std::collections::HashMap;

/// CST node kinds of the GitGraph parser.
pub mod nk {
    use super::NodeKind;
    /// The `gitGraph` header.
    pub const HEADER: NodeKind = NodeKind(1);
    /// A statement.
    pub const STMT: NodeKind = NodeKind(2);
    /// A statement that could not be understood.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// Drawing direction (`gitGraph LR:`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Left to right (the default).
    Lr,
    /// Top to bottom.
    Tb,
    /// Bottom to top.
    Bt,
}

impl Dir {
    /// The word as written.
    pub fn word(self) -> &'static str {
        match self {
            Dir::Lr => "LR",
            Dir::Tb => "TB",
            Dir::Bt => "BT",
        }
    }

    /// Parse `LR`, `TB` or `BT`.
    pub fn from_word(w: &str) -> Option<Dir> {
        match w {
            "LR" => Some(Dir::Lr),
            "TB" => Some(Dir::Tb),
            "BT" => Some(Dir::Bt),
            _ => None,
        }
    }
}

/// The header line: `gitGraph`, `gitGraph:` or `gitGraph LR:`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// The header text.
    pub span: Span,
    /// The direction, when written.
    pub dir: Option<Dir>,
    /// Whether a colon is written (always true with a direction).
    pub colon: bool,
}

impl Header {
    /// The canonical header text.
    pub fn text(&self) -> String {
        match (self.dir, self.colon) {
            (Some(d), _) => format!("gitGraph {}:", d.word()),
            (None, true) => "gitGraph:".to_owned(),
            (None, false) => "gitGraph".to_owned(),
        }
    }
}

/// A statement keyword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kw {
    /// `commit`.
    Commit,
    /// `branch`.
    Branch,
    /// `checkout`.
    Checkout,
    /// `switch` (same as `checkout`).
    Switch,
    /// `merge`.
    Merge,
    /// `cherry-pick`.
    CherryPick,
}

impl Kw {
    /// The keyword as written.
    pub fn word(self) -> &'static str {
        match self {
            Kw::Commit => "commit",
            Kw::Branch => "branch",
            Kw::Checkout => "checkout",
            Kw::Switch => "switch",
            Kw::Merge => "merge",
            Kw::CherryPick => "cherry-pick",
        }
    }

    /// Parse a keyword.
    pub fn from_word(w: &str) -> Option<Kw> {
        Some(match w {
            "commit" => Kw::Commit,
            "branch" => Kw::Branch,
            "checkout" => Kw::Checkout,
            "switch" => Kw::Switch,
            "merge" => Kw::Merge,
            "cherry-pick" => Kw::CherryPick,
            _ => return None,
        })
    }

    /// True when the statement carries a branch name.
    pub fn has_name(self) -> bool {
        !matches!(self, Kw::Commit | Kw::CherryPick)
    }

    /// The attribute keys the statement accepts.
    pub fn attr_keys(self) -> &'static [&'static str] {
        match self {
            Kw::Commit => &["id", "msg", "type", "tag"],
            Kw::Branch => &["order"],
            Kw::Merge => &["id", "type", "tag"],
            Kw::CherryPick => &["id", "parent", "tag"],
            Kw::Checkout | Kw::Switch => &[],
        }
    }
}

/// The three commit types Mermaid knows.
pub const COMMIT_TYPES: [&str; 3] = ["NORMAL", "REVERSE", "HIGHLIGHT"];

/// A branch name, bare or quoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The name without quotes.
    pub text: String,
    /// The name as written, quotes included.
    pub span: Span,
}

/// `key: value` of a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    /// `id`, `msg`, `tag`, `type`, `order` or `parent`.
    pub key: &'static str,
    /// The value: a string without quotes, the type word, or the digits of `order`.
    pub value: String,
    /// The quote character of a string value; `None` for `type` and `order`.
    pub quote: Option<char>,
    /// From the key to the end of the value.
    pub span: Span,
    /// The value as written, quotes included.
    pub val_span: Span,
}

/// A statement made of a keyword, an optional name and attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    /// The keyword.
    pub kw: Kw,
    /// The branch name of `branch`, `checkout`, `switch` and `merge`.
    pub name: Option<Name>,
    /// The attributes in source order.
    pub attrs: Vec<Attr>,
}

impl Cmd {
    /// A new statement.
    pub fn new(kw: Kw) -> Cmd {
        Cmd {
            kw,
            name: None,
            attrs: Vec::new(),
        }
    }

    /// The effective value of a single-valued attribute: the last one written (Mermaid's rule).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .rev()
            .find(|a| a.key == key)
            .map(|a| a.value.as_str())
    }

    /// Every value of `key`, in order (`tag`).
    pub fn all(&self, key: &str) -> Vec<&str> {
        self.attrs
            .iter()
            .filter(|a| a.key == key)
            .map(|a| a.value.as_str())
            .collect()
    }

    /// Set the effective value of `key`, or remove it with `None`. A new attribute has no span.
    pub fn set(&mut self, key: &'static str, value: Option<&str>) {
        let last = self.attrs.iter().rposition(|a| a.key == key);
        match (value, last) {
            (Some(v), Some(i)) => {
                if self.attrs[i].value != v {
                    self.attrs[i].value = v.to_owned();
                    self.attrs[i].quote = self.attrs[i].quote.map(|q| fit_quote(v, q));
                }
            }
            (Some(v), None) => self.attrs.push(Attr::new(key, v)),
            (None, _) => self.attrs.retain(|a| a.key != key),
        }
    }

    /// Replace every `tag` by `tags`.
    pub fn set_tags(&mut self, tags: &[String]) {
        if self.all("tag") == tags.iter().map(String::as_str).collect::<Vec<_>>() {
            return;
        }
        self.attrs.retain(|a| a.key != "tag");
        for t in tags {
            self.attrs.push(Attr::new("tag", t));
        }
    }
}

/// The quote to use for `v`: `q` unless `v` contains it.
pub fn fit_quote(v: &str, q: char) -> char {
    if v.contains(q) {
        if q == '"' {
            '\''
        } else {
            '"'
        }
    } else {
        q
    }
}

impl Attr {
    /// A new attribute with no source span.
    pub fn new(key: &'static str, value: &str) -> Attr {
        let quote = match key {
            "type" | "order" => None,
            _ => Some(fit_quote(value, '"')),
        };
        Attr {
            key,
            value: value.to_owned(),
            quote,
            span: 0..0,
            val_span: 0..0,
        }
    }
}

/// What a statement is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// `commit`, `branch`, `checkout`, `switch`, `merge` or `cherry-pick`.
    Cmd(Cmd),
    /// A `%%` comment line, kept in place.
    Comment(String),
    /// `title`, `accTitle` and `accDescr`, kept as written (one or more lines).
    Meta(Vec<String>),
}

/// One statement of the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt {
    /// Internal id; only the statements that become elements keep it visible.
    pub eid: ElementId,
    /// Index of the statement in the parsed text (the planner's identity); `None` when created
    /// by a command.
    pub origin: Option<usize>,
    /// The statement.
    pub body: Body,
    /// A trailing `%% comment`, as written.
    pub trail: Option<String>,
    /// The statement's span in the parsed text (empty for a new one); the trailing comment is
    /// not part of it.
    pub span: Span,
}

impl Stmt {
    /// A new statement.
    pub fn new(eid: ElementId, body: Body) -> Stmt {
        Stmt {
            eid,
            origin: None,
            body,
            trail: None,
            span: 0..0,
        }
    }

    /// The command, when this is one.
    pub fn cmd(&self) -> Option<&Cmd> {
        match &self.body {
            Body::Cmd(c) => Some(c),
            _ => None,
        }
    }

    /// The command, mutably.
    pub fn cmd_mut(&mut self) -> Option<&mut Cmd> {
        match &mut self.body {
            Body::Cmd(c) => Some(c),
            _ => None,
        }
    }

    /// True for `commit`, `merge` and `cherry-pick` (the statements that make a commit).
    pub fn is_commit_like(&self) -> bool {
        matches!(
            self.cmd().map(|c| c.kw),
            Some(Kw::Commit | Kw::Merge | Kw::CherryPick)
        )
    }
}

/// The GitGraph model.
#[derive(Debug, Clone)]
pub struct GitGraph {
    /// The header.
    pub header: Header,
    /// The statements after the header, in source order.
    pub stmts: Vec<Stmt>,
    /// The name of the first branch (`mainBranchName`, default `main`).
    pub main_name: String,
    /// `mainBranchOrder` (default 0).
    pub main_order: i64,
    /// `parallelCommits`.
    pub parallel: bool,
    /// Internal id of the main lane.
    pub main_eid: ElementId,
    /// Statement spans for "Reveal in Code".
    pub span_map: SpanMap,
    /// The replay of `stmts`.
    pub rp: Replay,
    /// Statement index by internal id.
    pub index: HashMap<ElementId, usize>,
}

impl GitGraph {
    /// An empty diagram.
    pub fn new(main_name: &str, main_order: i64, parallel: bool) -> GitGraph {
        GitGraph {
            header: Header {
                span: 0..0,
                dir: None,
                colon: false,
            },
            stmts: Vec::new(),
            main_name: main_name.to_owned(),
            main_order,
            parallel,
            main_eid: ElementId(1),
            span_map: SpanMap::default(),
            rp: Replay::default(),
            index: HashMap::new(),
        }
    }

    /// The diagram type.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("gitgraph")
    }

    /// A fresh internal id (above every id in use).
    pub fn fresh_eid(&self) -> ElementId {
        let top = self
            .stmts
            .iter()
            .map(|s| s.eid.0)
            .chain([self.main_eid.0])
            .max()
            .unwrap_or(0);
        ElementId(top + 1)
    }

    /// Give every statement an id (in order, main lane first) and replay.
    pub fn assign_ids(&mut self) {
        self.main_eid = ElementId(1);
        for (i, s) in self.stmts.iter_mut().enumerate() {
            s.eid = ElementId(i as u64 + 2);
        }
        self.reindex();
    }

    /// Recompute the replay, the id index and the span map. Call after every change of `stmts`.
    pub fn reindex(&mut self) {
        self.rp = replay::run(&self.stmts, &self.main_name, self.main_order);
        self.index = self
            .stmts
            .iter()
            .enumerate()
            .map(|(i, s)| (s.eid, i))
            .collect();
        self.span_map = SpanMap::default();
        for (i, s) in self.stmts.iter().enumerate() {
            let element = s.is_commit_like() || self.rp.lane_of_stmt[i].is_some();
            if element && s.origin.is_some() {
                self.span_map.spans.insert(s.eid, s.span.clone());
            }
        }
    }

    /// The statement of an element.
    pub fn stmt_of(&self, id: ElementId) -> Option<(usize, &Stmt)> {
        let i = *self.index.get(&id)?;
        Some((i, &self.stmts[i]))
    }

    /// The effective direction.
    pub fn dir(&self) -> Dir {
        self.header.dir.unwrap_or(Dir::Lr)
    }
}

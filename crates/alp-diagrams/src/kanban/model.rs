//! The Kanban model: a board of columns, each with its cards, plus the source spans the edit
//! planner needs.

use super::syntax::{Delim, META_LABEL};
use alp_core::model::SpanMap;
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::Span;
use std::collections::{HashMap, HashSet};

/// CST node kinds.
pub mod nk {
    use super::NodeKind;
    /// The `kanban` header word.
    pub const HEADER: NodeKind = NodeKind(1);
    /// A column line.
    pub const COLUMN: NodeKind = NodeKind(2);
    /// A task line.
    pub const TASK: NodeKind = NodeKind(3);
    /// A line that did not parse.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// Where the pieces of one node statement are in the parsed text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spans {
    /// The leading whitespace of the line.
    pub indent: Span,
    /// From the start of the line to the end of the line that ends the statement, terminator
    /// included (a multi-line `@{ }` makes this several lines).
    pub full: Span,
    /// The statement: first character after the indent to the end of the id, the closing
    /// delimiter or the closing `}` of the metadata. A trailing comment is outside it.
    pub stmt: Span,
    /// The id text.
    pub id: Option<Span>,
    /// From the opening delimiter to the end of the closing one.
    pub shape: Option<Span>,
    /// The text between the delimiters, quotes included.
    pub title: Option<Span>,
    /// `@{ … }`, both braces included.
    pub meta: Option<Span>,
}

/// A column or a card.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Internal element id.
    pub eid: ElementId,
    /// The Mermaid id; `None` for the `[Title]` form.
    pub id: Option<String>,
    /// The title between the delimiters; `None` for the bare form, whose title is the id.
    pub title: Option<String>,
    /// The bracket style.
    pub delim: Delim,
    /// Metadata in source order.
    pub meta: Vec<(String, String)>,
    /// The metadata was read from flow style `@{ k: v, … }` (else block style, rewritten whole
    /// when it changes).
    pub flow_meta: bool,
    /// Source spans (empty for a node created by a command).
    pub spans: Spans,
}

impl Node {
    /// A new node with no source.
    pub fn new(eid: ElementId, id: Option<String>, title: String) -> Self {
        Node {
            eid,
            id,
            title: Some(title),
            delim: Delim::Square,
            meta: Vec::new(),
            flow_meta: true,
            spans: Spans::default(),
        }
    }

    /// The value of metadata `key`.
    pub fn meta_get(&self, key: &str) -> Option<&str> {
        self.meta
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Set (`Some`) or remove (`None`) metadata `key`, keeping the position of an existing key.
    pub fn meta_set(&mut self, key: &str, value: Option<&str>) {
        let at = self.meta.iter().position(|(k, _)| k == key);
        match (at, value) {
            (Some(i), Some(v)) => self.meta[i].1 = v.to_owned(),
            (Some(i), None) => {
                self.meta.remove(i);
            }
            (None, Some(v)) => self.meta.push((key.to_owned(), v.to_owned())),
            (None, None) => {}
        }
    }

    /// The title as Mermaid draws it: a metadata `label`, else the title, else the id.
    pub fn label(&self) -> String {
        self.meta_get(META_LABEL)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .or_else(|| self.title.clone())
            .or_else(|| self.id.clone())
            .unwrap_or_default()
    }
}

/// A column and its cards.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// The column line.
    pub node: Node,
    /// Cards in order.
    pub tasks: Vec<Node>,
}

/// Where an element is on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loc {
    /// Column index.
    Column(usize),
    /// Column index, card index.
    Task(usize, usize),
}

/// One Kanban diagram.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Board {
    /// The `kanban` word.
    pub header: Span,
    /// The header line with its terminator.
    pub header_full: Span,
    /// Columns in order.
    pub columns: Vec<Column>,
    /// `kanban.sectionWidth` from the config, when set.
    pub section_width: Option<f64>,
    /// Element to statement span.
    pub span_map: SpanMap,
}

impl Board {
    /// An empty board.
    pub fn new() -> Self {
        Board::default()
    }

    /// The registry id.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("kanban")
    }

    /// Every node in source order: each column, then its cards.
    pub fn nodes(&self) -> impl Iterator<Item = (Loc, &Node)> {
        self.columns.iter().enumerate().flat_map(|(ci, c)| {
            std::iter::once((Loc::Column(ci), &c.node)).chain(
                c.tasks
                    .iter()
                    .enumerate()
                    .map(move |(ti, t)| (Loc::Task(ci, ti), t)),
            )
        })
    }

    /// Where `eid` is.
    pub fn locate(&self, eid: ElementId) -> Option<Loc> {
        self.nodes().find(|(_, n)| n.eid == eid).map(|(l, _)| l)
    }

    /// The node at `loc`.
    pub fn at(&self, loc: Loc) -> Option<&Node> {
        match loc {
            Loc::Column(c) => self.columns.get(c).map(|c| &c.node),
            Loc::Task(c, t) => self.columns.get(c).and_then(|c| c.tasks.get(t)),
        }
    }

    /// The node at `loc`, mutable.
    pub fn at_mut(&mut self, loc: Loc) -> Option<&mut Node> {
        match loc {
            Loc::Column(c) => self.columns.get_mut(c).map(|c| &mut c.node),
            Loc::Task(c, t) => self.columns.get_mut(c).and_then(|c| c.tasks.get_mut(t)),
        }
    }

    /// The node with element id `eid`.
    pub fn node(&self, eid: ElementId) -> Option<&Node> {
        self.locate(eid).and_then(|l| self.at(l))
    }

    /// The column index of the column or card `eid`.
    pub fn column_of(&self, eid: ElementId) -> Option<usize> {
        match self.locate(eid)? {
            Loc::Column(c) | Loc::Task(c, _) => Some(c),
        }
    }

    /// The first element id above every existing one.
    pub fn next_eid(&self) -> ElementId {
        ElementId(self.nodes().map(|(_, n)| n.eid.0).max().unwrap_or(0) + 1)
    }

    /// Every Mermaid id in use.
    pub fn ids_in_use(&self) -> HashSet<&str> {
        self.nodes()
            .filter_map(|(_, n)| n.id.as_deref())
            .collect()
    }

    /// The source span of column `ci` with all its cards, comments and blank lines between them
    /// included.
    pub fn block_span(&self, ci: usize) -> Option<Span> {
        let c = self.columns.get(ci)?;
        let end = c
            .tasks
            .last()
            .map_or(c.node.spans.full.end, |t| t.spans.full.end);
        Some(c.node.spans.full.start..end)
    }

    /// Number elements 1, 2, … in source order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut n = 0;
        for c in &mut self.columns {
            n += 1;
            c.node.eid = ElementId(n);
            for t in &mut c.tasks {
                n += 1;
                t.eid = ElementId(n);
            }
        }
        self.rebuild_span_map();
    }

    /// Recompute the span map from the node spans.
    pub fn rebuild_span_map(&mut self) {
        let spans: HashMap<ElementId, Span> = self
            .nodes()
            .map(|(_, n)| (n.eid, n.spans.stmt.clone()))
            .collect();
        self.span_map = SpanMap { spans };
    }

    /// Layout keys (ADR-0003): the Mermaid id, or `kanban:<parent>#<k>` for an id-less element
    /// or a repeated id. Every key is unique.
    pub fn layout_keys(&self) -> HashMap<ElementId, String> {
        let mut used: HashSet<String> = HashSet::new();
        let mut out = HashMap::new();
        for (ci, c) in self.columns.iter().enumerate() {
            let col_key = pick_key(&mut used, c.node.id.as_deref(), || format!("kanban:#{ci}"));
            out.insert(c.node.eid, col_key.clone());
            for (ti, t) in c.tasks.iter().enumerate() {
                let key = pick_key(&mut used, t.id.as_deref(), || {
                    format!("kanban:{col_key}#{ti}")
                });
                out.insert(t.eid, key);
            }
        }
        out
    }
}

fn pick_key(used: &mut HashSet<String>, id: Option<&str>, fallback: impl Fn() -> String) -> String {
    let mut key = match id {
        Some(i) if !used.contains(i) => i.to_owned(),
        _ => fallback(),
    };
    let base = key.clone();
    let mut n = 1;
    while used.contains(&key) {
        n += 1;
        key = format!("{base}~{n}");
    }
    used.insert(key.clone());
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        let mk = |id: Option<&str>, t: &str| Node::new(ElementId(0), id.map(str::to_owned), t.into());
        let mut b = Board::new();
        b.columns.push(Column {
            node: mk(Some("a"), "A"),
            tasks: vec![mk(Some("t"), "T"), mk(None, "U")],
        });
        b.columns.push(Column {
            node: mk(Some("t"), "B"),
            tasks: vec![mk(Some("t"), "V")],
        });
        b.assign_ids();
        b
    }

    #[test]
    fn layout_keys_are_unique_even_with_repeated_and_missing_ids() {
        let b = board();
        let keys = b.layout_keys();
        let mut all: Vec<&String> = keys.values().collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 5);
        assert_eq!(keys[&ElementId(2)], "t");
        assert_eq!(keys[&ElementId(3)], "kanban:a#1");
    }

    #[test]
    fn locate_and_next_id() {
        let b = board();
        assert_eq!(b.locate(ElementId(4)), Some(Loc::Column(1)));
        assert_eq!(b.locate(ElementId(3)), Some(Loc::Task(0, 1)));
        assert_eq!(b.next_eid(), ElementId(6));
        assert_eq!(b.column_of(ElementId(5)), Some(1));
    }
}

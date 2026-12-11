//! The Sequence model: participants in an arena, and the statements as one flat list.
//!
//! Nesting is never stored as a tree. A fragment is an `Open` item, zero or more `Branch` items
//! and a `Close` item; a `box` is a `BoxOpen`, declarations and a `BoxClose`. Every walk over the
//! list is iterative, so a document nested a thousand deep costs nothing special.
//!
//! The layout order of participants is derived: first mention wins (a declaration, a message end,
//! a note, a `link`). [`Sequence::normalize`] recomputes it, together with box membership, after
//! every change to the item list.

use super::syntax::Arrow;
use alp_core::model::SpanMap;
use alp_core::ElementId;
use alp_mermaid_common::cst::NodeId;
use alp_mermaid_common::diag::Span;
use std::collections::HashMap;

/// One participant (or actor).
#[derive(Debug, Clone, PartialEq)]
pub struct Participant {
    /// Element id.
    pub eid: ElementId,
    /// The Mermaid id, as written (it may contain spaces).
    pub id: String,
    /// The display alias (`as Alice`, or the JSON `alias`).
    pub alias: Option<String>,
    /// Declared with the `actor` keyword.
    pub actor: bool,
    /// The `@{ "type": … }` type.
    pub ptype: Option<String>,
    /// Introduced by `create`.
    pub created: bool,
    /// The box that holds its declaration.
    pub box_idx: Option<usize>,
    /// Where the participant is first named.
    pub mention: Span,
}

impl Participant {
    /// What the header shows: the alias, else the id.
    pub fn label(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.id)
    }
}

/// A `box` group.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxDecl {
    /// Element id.
    pub eid: ElementId,
    /// The colour, as written.
    pub color: Option<String>,
    /// The label, as written.
    pub label: String,
    /// Span of the text after the `box` keyword (trimmed; empty at the keyword's end if none).
    pub text: Span,
}

/// How a message toggles activation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Nothing.
    None,
    /// `+`: activate the receiver.
    Plus,
    /// `-`: deactivate the sender.
    Minus,
}

impl Act {
    /// The character written after the arrow.
    pub fn text(self) -> &'static str {
        match self {
            Act::None => "",
            Act::Plus => "+",
            Act::Minus => "-",
        }
    }
}

/// Spans inside a declaration statement.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeclSpans {
    /// The `create` keyword, for a created participant.
    pub create: Option<Span>,
    /// The `participant` or `actor` keyword.
    pub kw: Span,
    /// The id.
    pub id: Span,
    /// The `@{ … }` block.
    pub meta: Option<Span>,
    /// The alias text.
    pub alias: Option<Span>,
}

/// A `participant` / `actor` line, also after `create`.
#[derive(Debug, Clone, PartialEq)]
pub struct Decl {
    /// The participant (arena index).
    pub p: usize,
    /// Where things are written.
    pub sp: DeclSpans,
}

/// Spans inside a message statement.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MsgSpans {
    /// The sender's id.
    pub from: Span,
    /// The `()` after the sender.
    pub from_c: Option<Span>,
    /// The arrow token.
    pub arrow: Span,
    /// The `+` or `-`.
    pub act: Option<Span>,
    /// The `()` before the receiver.
    pub to_c: Option<Span>,
    /// The receiver's id.
    pub to: Span,
    /// The colon.
    pub colon: usize,
    /// The text after the colon, trimmed (empty, at the colon's end, when there is none).
    pub text: Span,
}

/// A message.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// Sender.
    pub from: usize,
    /// Receiver.
    pub to: usize,
    /// The arrow.
    pub arrow: &'static Arrow,
    /// `+` or `-`.
    pub act: Act,
    /// Central connection at the sender.
    pub from_c: bool,
    /// Central connection at the receiver.
    pub to_c: bool,
    /// The text as written (without surrounding blanks).
    pub text: String,
    /// Where things are written.
    pub sp: MsgSpans,
}

/// Where a note sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// `left of`.
    Left,
    /// `right of`.
    Right,
    /// `over`.
    Over,
}

impl Place {
    /// The words written after `Note`.
    pub fn text(self) -> &'static str {
        match self {
            Place::Left => "left of",
            Place::Right => "right of",
            Place::Over => "over",
        }
    }
}

/// Spans inside a note statement.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NoteSpans {
    /// The placement words.
    pub place: Span,
    /// The first id.
    pub id1: Span,
    /// The second id.
    pub id2: Option<Span>,
    /// The colon.
    pub colon: usize,
    /// The text after the colon, trimmed.
    pub text: Span,
}

/// A note.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Placement.
    pub place: Place,
    /// The participant it is attached to.
    pub p1: usize,
    /// The second participant of `over A,B`.
    pub p2: Option<usize>,
    /// The text as written.
    pub text: String,
    /// Where things are written.
    pub sp: NoteSpans,
}

/// The opening line of a fragment (`loop x`, `rect rgb(…)`).
#[derive(Debug, Clone, PartialEq)]
pub struct Frag {
    /// The keyword, lower case.
    pub kind: &'static str,
    /// The label (for `rect`, the colour).
    pub label: String,
    /// The keyword.
    pub kw: Span,
    /// The label, trimmed (empty at the keyword's end if none).
    pub label_span: Span,
}

/// A further branch of a fragment (`else`, `and`, `option`).
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// The keyword, lower case.
    pub word: &'static str,
    /// The label.
    pub label: String,
    /// The keyword.
    pub kw: Span,
    /// The label, trimmed.
    pub label_span: Span,
}

/// A statement kept verbatim: `title`, `accTitle`, `accDescr`, `link`, `links`, `properties`,
/// `details`.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    /// The keyword, lower case.
    pub kw: &'static str,
    /// The statement's lines, trimmed.
    pub lines: Vec<String>,
    /// The participant a link names.
    pub mention: Option<usize>,
}

/// What a statement is.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    /// `participant` / `actor`.
    Decl(Decl),
    /// `create participant` / `create actor`.
    Create(Decl),
    /// `destroy X`.
    Destroy {
        /// The participant.
        p: usize,
        /// The id's span.
        id: Span,
    },
    /// `box … ` (index into [`Sequence::boxes`]).
    BoxOpen(usize),
    /// The `end` of a box.
    BoxClose,
    /// A message.
    Message(Message),
    /// A note.
    Note(Note),
    /// `activate X`.
    Activate {
        /// The participant.
        p: usize,
        /// The id's span.
        id: Span,
    },
    /// `deactivate X`.
    Deactivate {
        /// The participant.
        p: usize,
        /// The id's span.
        id: Span,
    },
    /// The first line of a fragment.
    Open(Frag),
    /// `else` / `and` / `option`.
    Branch(Branch),
    /// The `end` of a fragment.
    Close,
    /// `autonumber …` (the arguments as written).
    Autonumber(Vec<String>),
    /// A verbatim statement.
    Raw(Raw),
}

/// One statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What it is.
    pub kind: ItemKind,
    /// The CST node of the statement.
    pub node: Option<NodeId>,
    /// The statement's text (no leading blanks, no trailing comment). Empty when made by `apply`.
    pub span: Span,
    /// Element id; 0 for items that are not elements.
    pub eid: ElementId,
}

impl Item {
    /// A statement made by a command (no source text yet).
    pub fn new(kind: ItemKind) -> Self {
        Item {
            kind,
            node: None,
            span: 0..0,
            eid: ElementId(0),
        }
    }

    /// True for items that are canvas elements.
    pub fn is_element(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Message(_) | ItemKind::Note(_) | ItemKind::Open(_) | ItemKind::Branch(_)
        )
    }

    /// The participants named, in order.
    pub fn mentions(&self) -> Vec<usize> {
        match &self.kind {
            ItemKind::Decl(d) | ItemKind::Create(d) => vec![d.p],
            ItemKind::Message(m) => vec![m.from, m.to],
            ItemKind::Note(n) => std::iter::once(n.p1).chain(n.p2).collect(),
            ItemKind::Raw(r) => r.mention.into_iter().collect(),
            _ => Vec::new(),
        }
    }
}

/// The whole diagram.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sequence {
    /// The `sequenceDiagram` header.
    pub header: Span,
    /// Participants, in creation order (an arena: indices stay valid until a removal).
    pub participants: Vec<Participant>,
    /// Boxes.
    pub boxes: Vec<BoxDecl>,
    /// Statements.
    pub items: Vec<Item>,
    /// Arena indices in layout order.
    pub order: Vec<usize>,
    /// Last element id handed out.
    pub next_eid: u64,
    /// Element to statement spans.
    pub span_map: SpanMap,
}

impl Sequence {
    /// An empty diagram.
    pub fn new() -> Self {
        Self::default()
    }

    /// A fresh element id.
    pub fn fresh_eid(&mut self) -> ElementId {
        self.next_eid += 1;
        ElementId(self.next_eid)
    }

    /// The participant with this id.
    pub fn find(&self, id: &str) -> Option<usize> {
        self.participants.iter().position(|p| p.id == id)
    }

    /// Add a participant that is not yet known (callers check [`Sequence::find`] first).
    pub fn add_participant(&mut self, id: &str, mention: Span) -> usize {
        let eid = self.fresh_eid();
        self.participants.push(Participant {
            eid,
            id: id.to_owned(),
            alias: None,
            actor: false,
            ptype: None,
            created: false,
            box_idx: None,
            mention,
        });
        self.participants.len() - 1
    }

    /// The participant with element id `eid`.
    pub fn participant_by_eid(&self, eid: ElementId) -> Option<usize> {
        self.participants.iter().position(|p| p.eid == eid)
    }

    /// The item with element id `eid`.
    pub fn item_by_eid(&self, eid: ElementId) -> Option<usize> {
        if eid.0 == 0 {
            return None;
        }
        self.items.iter().position(|i| i.eid == eid)
    }

    /// The box with element id `eid`.
    pub fn box_by_eid(&self, eid: ElementId) -> Option<usize> {
        self.boxes.iter().position(|b| b.eid == eid)
    }

    /// Recompute the layout order, box membership and `created` flags from the item list.
    pub fn normalize(&mut self) {
        let n = self.participants.len();
        let mut seen = vec![false; n];
        let mut order = Vec::with_capacity(n);
        let mut cur_box: Option<usize> = None;
        for p in &mut self.participants {
            p.box_idx = None;
            p.created = false;
        }
        for it in &self.items {
            for p in it.mentions() {
                if p < n && !seen[p] {
                    seen[p] = true;
                    order.push(p);
                }
            }
            match &it.kind {
                ItemKind::BoxOpen(b) => cur_box = Some(*b),
                ItemKind::BoxClose => cur_box = None,
                ItemKind::Decl(d) => {
                    if let (Some(b), Some(p)) = (cur_box, self.participants.get_mut(d.p)) {
                        p.box_idx.get_or_insert(b);
                    }
                }
                ItemKind::Create(d) => {
                    if let Some(p) = self.participants.get_mut(d.p) {
                        p.created = true;
                    }
                }
                _ => {}
            }
        }
        order.extend((0..n).filter(|i| !seen[*i]));
        self.order = order;
    }

    /// Give every element a fresh id, in the order of [`Sequence::elements_order`].
    pub fn assign_ids(&mut self) {
        self.next_eid = 0;
        let mut next = 0u64;
        let mut take = || {
            next += 1;
            ElementId(next)
        };
        for it in &mut self.items {
            if it.is_element() {
                it.eid = take();
            }
        }
        for &p in &self.order {
            self.participants[p].eid = take();
        }
        for b in &mut self.boxes {
            b.eid = take();
        }
        self.next_eid = next;
        self.rebuild_span_map();
    }

    /// Recompute the element to span map.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for it in &self.items {
            if it.is_element() {
                m.insert(it.eid, it.span.clone());
            }
        }
        for p in &self.participants {
            m.insert(p.eid, p.mention.clone());
        }
        for it in &self.items {
            if let ItemKind::BoxOpen(b) = &it.kind {
                if let Some(bd) = self.boxes.get(*b) {
                    m.insert(bd.eid, it.span.clone());
                }
            }
        }
        self.span_map = SpanMap { spans: m };
    }

    /// For every item, the index of the innermost enclosing `Open` (or `BoxOpen`) item.
    pub fn scopes(&self) -> Vec<Option<usize>> {
        let mut out = Vec::with_capacity(self.items.len());
        let mut stack: Vec<usize> = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            match it.kind {
                ItemKind::Close | ItemKind::BoxClose => {
                    stack.pop();
                    out.push(stack.last().copied());
                }
                ItemKind::Open(_) | ItemKind::BoxOpen(_) => {
                    out.push(stack.last().copied());
                    stack.push(i);
                }
                _ => out.push(stack.last().copied()),
            }
        }
        out
    }

    /// The index of the `Close` that matches the `Open` or `BoxOpen` at `open`.
    pub fn close_of(&self, open: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (i, it) in self.items.iter().enumerate().skip(open) {
            match it.kind {
                ItemKind::Open(_) | ItemKind::BoxOpen(_) => depth += 1,
                ItemKind::Close | ItemKind::BoxClose => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// True when the item list is a well-formed nesting.
    pub fn balanced(&self) -> bool {
        let mut stack: Vec<bool> = Vec::new();
        for it in &self.items {
            match it.kind {
                ItemKind::Open(_) => stack.push(false),
                ItemKind::BoxOpen(_) => stack.push(true),
                ItemKind::Close => {
                    if stack.pop() != Some(false) {
                        return false;
                    }
                }
                ItemKind::BoxClose => {
                    if stack.pop() != Some(true) {
                        return false;
                    }
                }
                ItemKind::Branch(_) if stack.last() != Some(&false) => return false,
                _ => {}
            }
        }
        stack.is_empty()
    }
}

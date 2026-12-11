//! The ZenUML model: the statements as one flat list, and the participants derived from them.
//!
//! Nesting is never stored as a tree. A block (`{ ... }` of a message, `new` or fragment) is an
//! opening item, zero or more `Branch` items and a `Close` item, so every walk is iterative and
//! a document nested a thousand deep costs nothing special.
//!
//! Participants are derived: [`Zenuml::normalize`] recomputes them, in the order they are first
//! named, together with the two ends of every message. A statement without an explicit sender
//! is sent by the receiver of the enclosing block, or by the implicit starter at the top level.

use super::syntax::STARTER;
use alp_core::model::SpanMap;
use alp_core::ElementId;
use alp_mermaid_common::cst::NodeId;
use alp_mermaid_common::diag::Span;
use std::collections::{HashMap, HashSet};

/// A participant line in the head: `@Actor <<x>> Name 120 as Alias #fff`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Decl {
    /// The annotator without `@` (`Actor`, `Database`, any other kept).
    pub annot: Option<String>,
    /// The stereotype as written, `<<x>>`.
    pub stereo: Option<String>,
    /// The name as written (quotes kept).
    pub name: String,
    /// The width.
    pub width: Option<String>,
    /// The alias as written.
    pub alias: Option<String>,
    /// The colour as written, `#rrggbb`.
    pub color: Option<String>,
}

/// `Type x = ` in front of a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Assign {
    /// The type, if given.
    pub ty: Option<String>,
    /// The variable.
    pub var: String,
}

/// A synchronous message: `[T x =] [From->]To.method(args) [{]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Sync {
    /// The assignment.
    pub assign: Option<Assign>,
    /// The explicit sender.
    pub from: Option<String>,
    /// The receiver; `None` for a call on the sender itself (`method()`).
    pub to: Option<String>,
    /// The method (a chain `a(1).b` keeps everything before the last parentheses).
    pub method: String,
    /// The text inside the last parentheses; `None` when there are none.
    pub args: Option<String>,
    /// Opens a `{ ... }` block.
    pub block: bool,
}

/// An asynchronous message: `[@return] [From->]To: text`.
#[derive(Debug, Clone, PartialEq)]
pub struct Async {
    /// `@return` or `@reply`, as written.
    pub reply: Option<String>,
    /// The explicit sender.
    pub from: Option<String>,
    /// The receiver.
    pub to: String,
    /// The text after the colon.
    pub text: String,
}

/// A creation: `[T x =] new Name(args) [{]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Create {
    /// The assignment.
    pub assign: Option<Assign>,
    /// The created participant.
    pub name: String,
    /// The text inside the parentheses.
    pub args: Option<String>,
    /// Opens a block.
    pub block: bool,
}

/// `return expr`.
#[derive(Debug, Clone, PartialEq)]
pub struct Ret {
    /// The expression (may be empty).
    pub expr: String,
}

/// The opening line of a fragment: `while(cond) {`, `opt {`.
#[derive(Debug, Clone, PartialEq)]
pub struct Frag {
    /// The keyword as written.
    pub kw: String,
    /// The text inside the parentheses.
    pub cond: Option<String>,
}

/// What a further branch of a fragment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchWord {
    /// `} else {`.
    Else,
    /// `} else if(cond) {`.
    ElseIf,
    /// `} catch(args) {`.
    Catch,
    /// `} finally {`.
    Finally,
}

impl BranchWord {
    /// The words written after `}`.
    pub fn text(self) -> &'static str {
        match self {
            BranchWord::Else => "else",
            BranchWord::ElseIf => "else if",
            BranchWord::Catch => "catch",
            BranchWord::Finally => "finally",
        }
    }

    /// True when parentheses are required.
    pub fn needs_cond(self) -> bool {
        self == BranchWord::ElseIf
    }

    /// The word from an inspector or palette value.
    pub fn from_text(s: &str) -> Option<Self> {
        [Self::Else, Self::ElseIf, Self::Catch, Self::Finally]
            .into_iter()
            .find(|w| w.text() == s)
    }
}

/// `} else if(cond) {` and friends.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// Which branch.
    pub word: BranchWord,
    /// The text inside the parentheses.
    pub cond: Option<String>,
}

/// What a statement is.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    /// `title text`.
    Title(String),
    /// A participant line.
    Decl(Decl),
    /// A synchronous message.
    Sync(Sync),
    /// An asynchronous message.
    Async(Async),
    /// A creation.
    Create(Create),
    /// `return`.
    Return(Ret),
    /// A fragment's first line.
    Open(Frag),
    /// A further branch.
    Branch(Branch),
    /// `}`.
    Close,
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
            ItemKind::Sync(_)
                | ItemKind::Async(_)
                | ItemKind::Create(_)
                | ItemKind::Return(_)
                | ItemKind::Open(_)
                | ItemKind::Branch(_)
        )
    }

    /// True for a message (an edge).
    pub fn is_message(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Sync(_) | ItemKind::Async(_) | ItemKind::Create(_) | ItemKind::Return(_)
        )
    }

    /// True when the item opens a block that a `Close` ends.
    pub fn opens(&self) -> bool {
        match &self.kind {
            ItemKind::Sync(s) => s.block,
            ItemKind::Create(c) => c.block,
            ItemKind::Open(_) => true,
            _ => false,
        }
    }
}

/// One participant (derived).
#[derive(Debug, Clone, PartialEq)]
pub struct Participant {
    /// Element id.
    pub eid: ElementId,
    /// The name as written (quotes kept).
    pub name: String,
    /// The annotator of its declaration.
    pub annot: Option<String>,
    /// The alias of its declaration.
    pub alias: Option<String>,
    /// Has a declaration line.
    pub declared: bool,
    /// Where it is first named.
    pub mention: Span,
}

impl Participant {
    /// True for the implicit caller of top-level statements.
    pub fn is_starter(&self) -> bool {
        self.name == STARTER
    }

    /// What the header shows: the alias, else the name, without quotes.
    pub fn label(&self) -> &str {
        super::syntax::unquote(self.alias.as_deref().unwrap_or(&self.name))
    }
}

/// The two ends of a message: sender and receiver, by name.
pub type EffNames = Option<(String, String)>;

/// The whole diagram.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Zenuml {
    /// The `zenuml` header.
    pub header: Span,
    /// Participants in layout order (the starter, when used, first).
    pub participants: Vec<Participant>,
    /// Statements.
    pub items: Vec<Item>,
    /// Per item: sender and receiver as indices into `participants` (messages only).
    pub ends: Vec<Option<(usize, usize)>>,
    /// Last element id handed out.
    pub next_eid: u64,
    /// Element to statement spans.
    pub span_map: SpanMap,
}

impl Zenuml {
    /// An empty diagram.
    pub fn new() -> Self {
        Self::default()
    }

    /// The participant with this name.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.participants.iter().position(|p| p.name == name)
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

    /// Sender and receiver of every item, by name (`None` for items that are not messages). A
    /// statement without a sender is sent by the receiver of the enclosing block.
    pub fn eff_names(&self) -> Vec<EffNames> {
        // (receiver, caller) of the block being walked.
        let mut stack: Vec<(String, String)> = Vec::new();
        let top = |s: &Vec<(String, String)>| {
            s.last()
                .cloned()
                .unwrap_or_else(|| (STARTER.to_owned(), STARTER.to_owned()))
        };
        let mut out = Vec::with_capacity(self.items.len());
        for it in &self.items {
            let ctx = top(&stack);
            let mut eff: EffNames = None;
            let mut push: Option<(String, String)> = None;
            match &it.kind {
                ItemKind::Sync(s) => {
                    let from = s.from.clone().unwrap_or_else(|| ctx.0.clone());
                    let to = s.to.clone().unwrap_or_else(|| from.clone());
                    if s.block {
                        push = Some((to.clone(), from.clone()));
                    }
                    eff = Some((from, to));
                }
                ItemKind::Async(a) => {
                    eff = Some((a.from.clone().unwrap_or_else(|| ctx.0.clone()), a.to.clone()));
                }
                ItemKind::Create(c) => {
                    if c.block {
                        push = Some((c.name.clone(), ctx.0.clone()));
                    }
                    eff = Some((ctx.0.clone(), c.name.clone()));
                }
                ItemKind::Return(_) => eff = Some((ctx.0.clone(), ctx.1.clone())),
                ItemKind::Open(_) => push = Some(ctx.clone()),
                ItemKind::Close => {
                    stack.pop();
                }
                _ => {}
            }
            if let Some(p) = push {
                stack.push(p);
            }
            out.push(eff);
        }
        out
    }

    /// The (receiver, caller) names of the block that holds a statement inserted before the
    /// item at `gap`; the starter at the top level.
    pub fn context_at(&self, gap: usize) -> (String, String) {
        let mut stack: Vec<(String, String)> = Vec::new();
        let eff = self.eff_names();
        for (it, e) in self.items.iter().zip(&eff).take(gap) {
            let ctx = stack
                .last()
                .cloned()
                .unwrap_or_else(|| (STARTER.to_owned(), STARTER.to_owned()));
            match (&it.kind, e) {
                (ItemKind::Sync(s), Some((f, t))) if s.block => stack.push((t.clone(), f.clone())),
                (ItemKind::Create(c), _) if c.block => stack.push((c.name.clone(), ctx.0)),
                (ItemKind::Open(_), _) => stack.push(ctx),
                (ItemKind::Close, _) => {
                    stack.pop();
                }
                _ => {}
            }
        }
        stack
            .last()
            .cloned()
            .unwrap_or_else(|| (STARTER.to_owned(), STARTER.to_owned()))
    }

    /// Recompute the participants and the message ends from the item list.
    pub fn normalize(&mut self) {
        let eff = self.eff_names();
        let mut old: HashMap<String, Participant> = std::mem::take(&mut self.participants)
            .into_iter()
            .map(|p| (p.name.clone(), p))
            .collect();
        let mut order: Vec<(String, Span)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut starter: Option<Span> = None;
        {
            let mut note = |name: &str, span: &Span, order: &mut Vec<(String, Span)>| {
                if name == STARTER {
                    starter.get_or_insert_with(|| span.clone());
                } else if seen.insert(name.to_owned()) {
                    order.push((name.to_owned(), span.clone()));
                }
            };
            for (it, e) in self.items.iter().zip(&eff) {
                if let ItemKind::Decl(d) = &it.kind {
                    note(&d.name, &it.span, &mut order);
                }
                if let Some((f, t)) = e {
                    note(f, &it.span, &mut order);
                    note(t, &it.span, &mut order);
                }
            }
        }
        if let Some(span) = starter {
            order.insert(0, (STARTER.to_owned(), span));
        }
        let mut decls: HashMap<&str, &Decl> = HashMap::new();
        for it in &self.items {
            if let ItemKind::Decl(d) = &it.kind {
                decls.entry(d.name.as_str()).or_insert(d);
            }
        }
        let mut fresh = self.next_eid;
        let mut out = Vec::with_capacity(order.len());
        for (name, span) in order {
            let eid = old.remove(&name).map_or_else(
                || {
                    fresh += 1;
                    ElementId(fresh)
                },
                |p| p.eid,
            );
            let d = decls.get(name.as_str());
            out.push(Participant {
                eid,
                annot: d.and_then(|d| d.annot.clone()),
                alias: d.and_then(|d| d.alias.clone()),
                declared: d.is_some(),
                name,
                mention: span,
            });
        }
        self.next_eid = fresh;
        self.participants = out;
        let index: HashMap<&str, usize> = self
            .participants
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.as_str(), i))
            .collect();
        self.ends = eff
            .iter()
            .map(|e| {
                let (f, t) = e.as_ref()?;
                Some((*index.get(f.as_str())?, *index.get(t.as_str())?))
            })
            .collect();
    }

    /// Give every element a fresh id: statements in order, then participants.
    pub fn assign_ids(&mut self) {
        let mut next = 0u64;
        for it in &mut self.items {
            if it.is_element() {
                next += 1;
                it.eid = ElementId(next);
            }
        }
        for p in &mut self.participants {
            next += 1;
            p.eid = ElementId(next);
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
        self.span_map = SpanMap { spans: m };
    }

    /// For every item, the index of the innermost enclosing opening item.
    pub fn scopes(&self) -> Vec<Option<usize>> {
        let mut out = Vec::with_capacity(self.items.len());
        let mut stack: Vec<usize> = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            if matches!(it.kind, ItemKind::Close) {
                stack.pop();
                out.push(stack.last().copied());
                continue;
            }
            out.push(stack.last().copied());
            if it.opens() {
                stack.push(i);
            }
        }
        out
    }

    /// For every item, the innermost enclosing fragment (message blocks are skipped).
    pub fn fragment_scopes(&self) -> Vec<Option<usize>> {
        let mut out = Vec::with_capacity(self.items.len());
        let mut stack: Vec<(usize, bool)> = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            if matches!(it.kind, ItemKind::Close) {
                stack.pop();
            }
            out.push(stack.iter().rev().find(|(_, f)| *f).map(|(i, _)| *i));
            if it.opens() {
                stack.push((i, matches!(it.kind, ItemKind::Open(_))));
            }
        }
        out
    }

    /// The index of the `Close` that matches the opening item at `open`.
    pub fn close_of(&self, open: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (i, it) in self.items.iter().enumerate().skip(open) {
            if it.opens() {
                depth += 1;
            } else if matches!(it.kind, ItemKind::Close) {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        None
    }

    /// The last item of the statement at `i` together with everything it contains.
    pub fn block_last(&self, i: usize) -> usize {
        if self.items.get(i).is_some_and(Item::opens) {
            self.close_of(i).unwrap_or(i)
        } else {
            i
        }
    }

    /// True when the item list is a well-formed nesting.
    pub fn balanced(&self) -> bool {
        let mut depth = 0usize;
        for it in &self.items {
            if it.opens() {
                depth += 1;
            } else if matches!(it.kind, ItemKind::Close) {
                match depth.checked_sub(1) {
                    Some(d) => depth = d,
                    None => return false,
                }
            }
        }
        depth == 0
    }

    /// Index after the leading run of declarations and titles: where statements start.
    pub fn head_end(&self) -> usize {
        self.items
            .iter()
            .position(|it| !matches!(it.kind, ItemKind::Decl(_) | ItemKind::Title(_)))
            .unwrap_or(self.items.len())
    }
}

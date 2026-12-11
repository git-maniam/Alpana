//! The state diagram model: a statement tree (what the text says) plus tables derived from it
//! (what the diagram is).
//!
//! The authoritative content is the list of statements of each scope, in source order. A scope
//! is the top level or the body of one composite state (one scope per concurrency region).
//! Everything else (states, their homes, the elements) is rebuilt from the statements by
//! [`StateDiagram::rebuild`] after every change, in `derive.rs`.
//!
//! Keeping the statements, not a digest of them, is what makes the canonical text keep the
//! statement order, which in Mermaid is semantic (a state belongs to the last composite that
//! mentions it), and what lets the planner diff two statement trees into minimal text edits.

use super::derive::Derived;
use alp_core::{
    DiagramModel, DiagramTypeId, ElementId, ElementKind, ElementRef, ModelCommand, ModelError,
    PropValue, SerializeStyle, SpanMap,
};
use alp_mermaid_common::cst::NodeId;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// Index of a scope in [`StateDiagram::scopes`]. Scope 0 is the top level.
pub type ScopeId = usize;
/// The top-level scope.
pub const ROOT: ScopeId = 0;
/// The name `[*]` stands for: start when it is a source, end when it is a target.
pub const STAR: &str = "[*]";

/// Which header keyword the document uses, kept as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Header {
    /// `stateDiagram-v2`.
    V2,
    /// `stateDiagram`.
    V1,
}

impl Header {
    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            Header::V2 => "stateDiagram-v2",
            Header::V1 => "stateDiagram",
        }
    }
}

/// Layout direction (`direction LR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Top to bottom.
    TB,
    /// Bottom to top.
    BT,
    /// Right to left.
    RL,
    /// Left to right.
    LR,
}

impl Dir {
    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            Dir::TB => "TB",
            Dir::BT => "BT",
            Dir::RL => "RL",
            Dir::LR => "LR",
        }
    }

    /// Parse the keyword, case-insensitively.
    pub fn parse(s: &str) -> Option<Dir> {
        match s.to_ascii_uppercase().as_str() {
            "TB" => Some(Dir::TB),
            "BT" => Some(Dir::BT),
            "RL" => Some(Dir::RL),
            "LR" => Some(Dir::LR),
            _ => None,
        }
    }
}

/// The `<<choice>>`, `<<fork>>` and `<<join>>` stereotypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stereo {
    /// A decision diamond.
    Choice,
    /// A fork bar.
    Fork,
    /// A join bar.
    Join,
}

impl Stereo {
    /// The word between `<<` and `>>`, and the value of the `kind` property.
    pub fn as_str(self) -> &'static str {
        match self {
            Stereo::Choice => "choice",
            Stereo::Fork => "fork",
            Stereo::Join => "join",
        }
    }

    /// Parse the word.
    pub fn parse(s: &str) -> Option<Stereo> {
        match s.to_ascii_lowercase().as_str() {
            "choice" => Some(Stereo::Choice),
            "fork" => Some(Stereo::Fork),
            "join" => Some(Stereo::Join),
            _ => None,
        }
    }
}

/// Which side of its state a note sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// `note left of`.
    Left,
    /// `note right of`.
    Right,
}

impl Side {
    /// The word.
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// Where a statement came from in the source text. Only meaningful on a freshly parsed model;
/// the planner reads it from the model the CST was built from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Src {
    /// The CST node of the statement (the whole block for a composite).
    pub node: Option<NodeId>,
    /// The statement text, without leading blanks, trailing comment or line break.
    pub span: Span,
    /// The text of the description, label or note text on a single line (without the colon).
    pub label: Option<Span>,
    /// ` : text` with the blanks before the colon, so removing a label removes all of it.
    pub label_ext: Option<Span>,
}

/// How a state statement was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// `Id` or `Id:::cls`.
    Bare,
    /// `Id : description`.
    Colon,
    /// `state "description" as Id`, optionally with a body.
    Alias,
    /// `state Id`, optionally with a body.
    Keyword,
    /// `state Id <<fork>>`.
    Stereo,
}

/// The body of a composite state: one scope, or one per concurrency region.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// The scopes in order. More than one means regions separated by `--`.
    pub scopes: Vec<ScopeId>,
    /// The `state ... ` part before the opening brace (parse time).
    pub header: Span,
    /// Offset of `{` (parse time).
    pub open: usize,
    /// Offset of `}` (parse time).
    pub close: usize,
}

/// A statement that declares or mentions one state.
#[derive(Debug, Clone, PartialEq)]
pub struct StateStmt {
    /// The state id.
    pub id: String,
    /// How it was written.
    pub form: Form,
    /// The description (`Colon`, `Alias`).
    pub desc: Option<String>,
    /// The stereotype (`Stereo`).
    pub stereo: Option<Stereo>,
    /// Classes applied with `:::` (`Bare`).
    pub marks: Vec<String>,
    /// The body, making this state a composite.
    pub body: Option<Body>,
}

/// One end of a transition.
#[derive(Debug, Clone, PartialEq)]
pub struct End {
    /// A state id, or [`STAR`].
    pub name: String,
    /// Classes applied with `:::`.
    pub marks: Vec<String>,
}

impl End {
    /// A plain state.
    pub fn state(name: &str) -> End {
        End {
            name: name.to_string(),
            marks: Vec::new(),
        }
    }

    /// `[*]`.
    pub fn star() -> End {
        End::state(STAR)
    }

    /// True for `[*]`.
    pub fn is_star(&self) -> bool {
        self.name == STAR
    }
}

/// `a --> b : label`.
#[derive(Debug, Clone, PartialEq)]
pub struct TransStmt {
    /// Element id (0 until assigned).
    pub eid: ElementId,
    /// Source end.
    pub from: End,
    /// Target end.
    pub to: End,
    /// The label.
    pub label: Option<String>,
}

/// `note right of X : text`.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteStmt {
    /// Element id (0 until assigned).
    pub eid: ElementId,
    /// The annotated state.
    pub target: String,
    /// Left or right.
    pub side: Side,
    /// The text; lines are separated by `\n`.
    pub text: String,
}

/// What a statement says.
#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `direction LR`.
    Direction(Dir),
    /// A state declaration or mention, possibly a composite.
    State(StateStmt),
    /// A transition.
    Trans(TransStmt),
    /// A note.
    Note(NoteStmt),
    /// `classDef a,b css`.
    ClassDef {
        /// Class names.
        names: Vec<String>,
        /// The CSS.
        css: String,
    },
    /// `class a,b cls`.
    Class {
        /// State ids.
        targets: Vec<String>,
        /// The class.
        class: String,
    },
    /// `style id css`.
    Style {
        /// State id.
        target: String,
        /// The CSS.
        css: String,
    },
    /// `accTitle: text`.
    AccTitle(String),
    /// `accDescr: text` or the block form (the text then contains a `\n`).
    AccDescr(String),
    /// A well-formed statement that is not modelled (`click`, `hide empty description`, `scale`,
    /// floating notes), kept verbatim.
    Passthrough(String),
}

/// One statement.
#[derive(Debug, Clone)]
pub struct Stmt {
    /// Identity across edits of the model (the planner matches old and new statements by it).
    pub uid: u64,
    /// Source position (parse time).
    pub src: Src,
    /// The content.
    pub kind: StmtKind,
}

/// The statements of the top level or of one region of a composite.
#[derive(Debug, Clone)]
pub struct Scope {
    /// Statements in source order.
    pub stmts: Vec<Stmt>,
    /// The element id of the region (assigned when the composite has several regions).
    pub eid: ElementId,
    /// The element id of this scope's `[*]` start, when used.
    pub start_eid: ElementId,
    /// The element id of this scope's `[*]` end, when used.
    pub end_eid: ElementId,
    /// The `--` line that opens this region (regions after the first; parse time).
    pub divider: Src,
}

impl Default for Scope {
    fn default() -> Self {
        Scope { stmts: Vec::new(), eid: ElementId(0), start_eid: ElementId(0), end_eid: ElementId(0), divider: Src::default() }
    }
}

/// A state diagram.
#[derive(Debug, Clone)]
pub struct StateDiagram {
    /// The header keyword as written.
    pub header: Header,
    /// Scope arena; index 0 is the top level. Scopes that are no longer referenced stay until the
    /// model is dropped.
    pub scopes: Vec<Scope>,
    /// Element ids of the states, kept across rebuilds.
    pub state_eids: HashMap<String, ElementId>,
    /// Next element id.
    pub next_eid: u64,
    /// Next statement uid.
    pub next_uid: u64,
    /// The header statement (parse time).
    pub header_src: Src,
    /// Tables derived from the statements.
    pub d: Derived,
    /// Element to statement spans.
    pub span_map: SpanMap,
}

impl StateDiagram {
    /// An empty diagram.
    pub fn new(header: Header) -> Self {
        let mut m = StateDiagram {
            header,
            scopes: vec![Scope::default()],
            state_eids: HashMap::new(),
            next_eid: 1,
            next_uid: 1,
            header_src: Src::default(),
            d: Derived::default(),
            span_map: SpanMap::default(),
        };
        m.rebuild();
        m
    }

    /// A fresh element id.
    pub fn fresh_eid(&mut self) -> ElementId {
        let id = ElementId(self.next_eid);
        self.next_eid += 1;
        id
    }

    /// A fresh statement uid.
    pub fn fresh_uid(&mut self) -> u64 {
        let id = self.next_uid;
        self.next_uid += 1;
        id
    }

    /// A new statement with a fresh uid and no source position.
    pub fn new_stmt(&mut self, kind: StmtKind) -> Stmt {
        Stmt {
            uid: self.fresh_uid(),
            src: Src::default(),
            kind,
        }
    }

    /// A new empty scope.
    pub fn new_scope(&mut self) -> ScopeId {
        self.scopes.push(Scope::default());
        self.scopes.len() - 1
    }

    /// The statement at a location.
    pub fn stmt(&self, loc: (ScopeId, usize)) -> Option<&Stmt> {
        self.scopes.get(loc.0)?.stmts.get(loc.1)
    }

    /// The direction in force in `scope`: its last `direction` statement.
    pub fn direction_of(&self, scope: ScopeId) -> Option<Dir> {
        self.scopes
            .get(scope)?
            .stmts
            .iter()
            .rev()
            .find_map(|s| match s.kind {
                StmtKind::Direction(d) => Some(d),
                _ => None,
            })
    }

    /// The scope a container element stands for: the top level for `None`, the body of a
    /// composite (its last region when it has several), or a region.
    pub fn scope_of_container(&self, id: Option<ElementId>) -> Option<ScopeId> {
        let Some(id) = id else { return Some(ROOT) };
        match self.d.elem_of(id)? {
            super::derive::Elem::Region(s) => Some(*s),
            super::derive::Elem::State(name) => {
                let comp = self.d.states.get(name)?.composite?;
                let body = match &self.stmt(comp)?.kind {
                    StmtKind::State(s) => s.body.as_ref()?,
                    _ => return None,
                };
                body.scopes.last().copied()
            }
            _ => None,
        }
    }
}

fn dprop(s: &str) -> Option<PropValue> {
    Some(PropValue::Str(s.to_string()))
}

impl DiagramModel for StateDiagram {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("state")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        self.d.refs.clone()
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        use super::derive::Elem;
        match self.d.elem_of(id)? {
            Elem::State(name) => {
                let info = self.d.states.get(name)?;
                match key {
                    "id" => dprop(name),
                    "label" => (!info.descs.is_empty()).then(|| PropValue::Str(info.descs.join("\n"))),
                    "kind" => {
                        if info.composite.is_some() {
                            None
                        } else {
                            dprop(info.stereo.map_or("normal", Stereo::as_str))
                        }
                    }
                    "classes" => dprop(&info.classes.join(" ")),
                    "direction" => {
                        let (s, i) = info.composite?;
                        let StmtKind::State(st) = &self.stmt((s, i))?.kind else {
                            return None;
                        };
                        let scope = *st.body.as_ref()?.scopes.first()?;
                        self.direction_of(scope).map(|d| PropValue::Str(d.as_str().into()))
                    }
                    _ => None,
                }
            }
            Elem::Note(s, i) => {
                let StmtKind::Note(n) = &self.stmt((*s, *i))?.kind else {
                    return None;
                };
                match key {
                    "label" => dprop(&n.text),
                    "side" => dprop(n.side.as_str()),
                    "target" => dprop(&n.target),
                    _ => None,
                }
            }
            Elem::Trans(s, i) => {
                let StmtKind::Trans(t) = &self.stmt((*s, *i))?.kind else {
                    return None;
                };
                match key {
                    "label" => dprop(t.label.as_deref().unwrap_or("")),
                    _ => None,
                }
            }
            Elem::Region(_) | Elem::Start(_) | Elem::End(_) => None,
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => dprop(self.direction_of(ROOT).unwrap_or(Dir::TB).as_str()),
            "header" => dprop(self.header.as_str()),
            "acc_title" => self.scopes[ROOT].stmts.iter().find_map(|s| match &s.kind {
                StmtKind::AccTitle(t) => Some(PropValue::Str(t.clone())),
                _ => None,
            }),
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
        let refs = self.d.refs.clone();
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in &refs {
            map.insert(r.id, choose(r));
        }
        let tr = |id: ElementId| map.get(&id).copied().unwrap_or(id);
        for e in self.state_eids.values_mut() {
            *e = tr(*e);
        }
        for sc in &mut self.scopes {
            sc.eid = tr(sc.eid);
            sc.start_eid = tr(sc.start_eid);
            sc.end_eid = tr(sc.end_eid);
            for st in &mut sc.stmts {
                match &mut st.kind {
                    StmtKind::Trans(t) => t.eid = tr(t.eid),
                    StmtKind::Note(n) => n.eid = tr(n.eid),
                    _ => {}
                }
            }
        }
        let max = map.values().map(|e| e.0).max().unwrap_or(0);
        self.next_eid = self.next_eid.max(max + 1);
        self.rebuild();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Kind string of an element, as used in [`ElementKind`].
pub fn ek(s: &str) -> ElementKind {
    ElementKind::new(s)
}

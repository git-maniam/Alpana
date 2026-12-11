//! The element types of a Use Case diagram: what the parser leaves after merging repeated
//! declarations, plus the source spans the edit planner needs.
//!
//! Identity: actors and use cases are [`Entity`] values keyed by their Mermaid id (one namespace
//! with boundaries, JSON tables and edge ids). An id that is first met in a relationship and
//! declared later is one entity with several occurrences. Element order is the order of first
//! appearance in the text (the `ord` fields); elements added by commands get larger values, so
//! they come last, which is also where the planner writes them.

use alp_core::ElementId;
use alp_mermaid_common::diag::Span;

/// Layout direction. `TD` is kept as written; Mermaid treats it as `TB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Top to bottom, written `TD`.
    TD,
    /// Top to bottom.
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

impl Dir {
    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            Dir::TD => "TD",
            Dir::TB => "TB",
            Dir::BT => "BT",
            Dir::LR => "LR",
            Dir::RL => "RL",
        }
    }

    /// Parse the keyword.
    pub fn parse(s: &str) -> Option<Dir> {
        Some(match s {
            "TD" => Dir::TD,
            "TB" => Dir::TB,
            "BT" => Dir::BT,
            "LR" => Dir::LR,
            "RL" => Dir::RL,
            _ => return None,
        })
    }
}

/// A label as written: the text between the quotes (entity codes untouched) and whether it was a
/// markdown string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// Raw text.
    pub text: String,
    /// Markdown string.
    pub markdown: bool,
}

impl Label {
    /// A plain label.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            markdown: false,
        }
    }
}

/// Actor or use case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EKind {
    /// A stick figure.
    Actor,
    /// An ellipse or rectangle.
    UseCase,
}

/// Actor look (`@{ type: ... }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorType {
    /// Filled stick figure.
    Normal,
    /// Outlined stick figure.
    Hollow,
    /// The "awesome" icon figure.
    Awesome,
}

impl ActorType {
    /// The metadata value.
    pub fn as_str(self) -> &'static str {
        match self {
            ActorType::Normal => "normal",
            ActorType::Hollow => "hollow",
            ActorType::Awesome => "awesome",
        }
    }

    /// Parse the metadata value.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "normal" => ActorType::Normal,
            "hollow" => ActorType::Hollow,
            "awesome" => ActorType::Awesome,
            _ => return None,
        })
    }
}

/// Use case outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `Id("label")`.
    Ellipse,
    /// `Id[label]`.
    Rect,
}

/// System boundary look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BType {
    /// A plain rectangle.
    Rect,
    /// A package with a tab.
    Package,
}

impl BType {
    /// The metadata value.
    pub fn as_str(self) -> &'static str {
        match self {
            BType::Rect => "rect",
            BType::Package => "package",
        }
    }

    /// Parse the metadata value.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "rect" => Some(BType::Rect),
            "package" => Some(BType::Package),
            _ => None,
        }
    }
}

/// Kind of relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelKind {
    /// `-->`, `--`, `--o`, ...
    Association,
    /// `..> : include`.
    Include,
    /// `..> : extend`.
    Extend,
    /// `--|>`.
    Generalization,
}

impl RelKind {
    /// Inspector and palette value.
    pub fn as_str(self) -> &'static str {
        match self {
            RelKind::Association => "association",
            RelKind::Include => "include",
            RelKind::Extend => "extend",
            RelKind::Generalization => "generalization",
        }
    }

    /// Parse the inspector value.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "association" => RelKind::Association,
            "include" => RelKind::Include,
            "extend" => RelKind::Extend,
            "generalization" => RelKind::Generalization,
            _ => return None,
        })
    }
}

/// Marker combination of an association (Mermaid's `ARROW_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    /// `-->`.
    Forward,
    /// `<--`.
    Back,
    /// `--`.
    Line,
    /// `--o`.
    CircleEnd,
    /// `--x`.
    CrossEnd,
    /// `o--`.
    CircleStart,
    /// `x--`.
    CrossStart,
}

impl Arrow {
    /// Inspector and palette value.
    pub fn as_str(self) -> &'static str {
        match self {
            Arrow::Forward => "forward",
            Arrow::Back => "back",
            Arrow::Line => "line",
            Arrow::CircleEnd => "circle",
            Arrow::CrossEnd => "cross",
            Arrow::CircleStart => "circle_start",
            Arrow::CrossStart => "cross_start",
        }
    }

    /// Parse the inspector value.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "forward" => Arrow::Forward,
            "back" => Arrow::Back,
            "line" => Arrow::Line,
            "circle" => Arrow::CircleEnd,
            "cross" => Arrow::CrossEnd,
            "circle_start" => Arrow::CircleStart,
            "cross_start" => Arrow::CrossStart,
            _ => return None,
        })
    }

    /// Whether the line length (`---->`) can be chosen.
    pub fn has_length(self) -> bool {
        matches!(self, Arrow::Forward | Arrow::Back | Arrow::Line)
    }
}

/// Edge animation (`e1@{ animate: true }`, `e1@{ animation: fast }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anim {
    /// Not animated.
    None,
    /// `animate: true`.
    On,
    /// `animation: fast`.
    Fast,
    /// `animation: slow`.
    Slow,
}

impl Anim {
    /// Inspector value (`""` for none).
    pub fn as_str(self) -> &'static str {
        match self {
            Anim::None => "",
            Anim::On => "on",
            Anim::Fast => "fast",
            Anim::Slow => "slow",
        }
    }

    /// Parse the inspector value.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "" | "none" => Anim::None,
            "on" => Anim::On,
            "fast" => Anim::Fast,
            "slow" => Anim::Slow,
            _ => return None,
        })
    }
}

/// One place where an entity name is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occ {
    /// The identifier, or the quoted string a generated id comes from.
    pub id_span: Span,
    /// The whole name group: id, label, metadata, stereotype and `:::` marks.
    pub whole: Span,
    /// The statement the group is in.
    pub stmt: Span,
    /// The group declares the entity (it has a label group, metadata or stereotype, or stands
    /// alone on a line or in an `actor` statement); a plain reference in a relationship does not.
    pub declares: bool,
    /// The statement holds nothing but this group (plus the `actor` keyword).
    pub solo: bool,
    /// The id is written as a string (`"Reset password"`).
    pub string_form: bool,
}

/// An actor or a use case.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Mermaid id.
    pub id: String,
    /// Actor or use case.
    pub kind: EKind,
    /// Display label (the id when none was written).
    pub label: Label,
    /// The id was derived from the label (`"Reset password"` gives `Reset_password`).
    pub generated: bool,
    /// Actor look.
    pub actor_type: ActorType,
    /// Actor icon (`@{ icon: "fa:user" }`).
    pub icon: Option<String>,
    /// `@{ business: true }`.
    pub business: bool,
    /// Use case outline.
    pub shape: Shape,
    /// `<<Stereotype>>`.
    pub stereotype: Option<String>,
    /// Inline `:::` classes.
    pub marks: Vec<String>,
    /// Enclosing boundary id.
    pub parent: Option<String>,
    /// Every place the name is written.
    pub occs: Vec<Occ>,
    /// Element id.
    pub eid: ElementId,
    /// Position in the element order.
    pub ord: u64,
}

impl Entity {
    /// A fresh entity with defaults; `eid` and `ord` are set by the caller.
    pub fn new(id: &str, kind: EKind) -> Self {
        Entity {
            id: id.to_string(),
            kind,
            label: Label::plain(id),
            generated: false,
            actor_type: ActorType::Normal,
            icon: None,
            business: false,
            shape: Shape::Ellipse,
            stereotype: None,
            marks: Vec::new(),
            parent: None,
            occs: Vec::new(),
            eid: ElementId(0),
            ord: 0,
        }
    }

    /// The only occurrence that declares this entity, when there is exactly one.
    pub fn sole_decl(&self) -> Option<&Occ> {
        let mut it = self.occs.iter().filter(|o| o.declares);
        let first = it.next()?;
        it.next().is_none().then_some(first)
    }
}

/// A `systemBoundary ... end` block.
#[derive(Debug, Clone, PartialEq)]
pub struct Boundary {
    /// Mermaid id.
    pub id: String,
    /// Title.
    pub label: Label,
    /// The id was derived from the title.
    pub generated: bool,
    /// Outline.
    pub btype: BType,
    /// Inline `:::` classes.
    pub marks: Vec<String>,
    /// The header: `systemBoundary` up to the end of the marks.
    pub header: Span,
    /// The name group of the header (id or string, label, metadata, marks).
    pub name: Span,
    /// The id or string in the header.
    pub id_span: Span,
    /// The whole block, header start to the end of `end`.
    pub block: Span,
    /// Element id.
    pub eid: ElementId,
    /// Position in the element order.
    pub ord: u64,
}

/// `note for Target "text"`.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Target actor or use case.
    pub target: String,
    /// Text.
    pub label: Label,
    /// The statement.
    pub stmt: Span,
    /// The target identifier.
    pub target_span: Span,
    /// The label as written, quotes included.
    pub label_span: Span,
    /// Element id.
    pub eid: ElementId,
    /// Position in the element order.
    pub ord: u64,
}

/// `json Id@{ ... }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Json {
    /// Mermaid id.
    pub id: String,
    /// The JSON object, verbatim.
    pub raw: String,
    /// Inline `:::` classes.
    pub marks: Vec<String>,
    /// The statement.
    pub stmt: Span,
    /// The identifier.
    pub id_span: Span,
    /// The object literal.
    pub raw_span: Span,
    /// Element id.
    pub eid: ElementId,
    /// Position in the element order.
    pub ord: u64,
}

/// A relationship between two entities (or an entity and a JSON table).
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    /// Explicit edge id.
    pub id: Option<String>,
    /// Source id.
    pub from: String,
    /// Target id.
    pub to: String,
    /// Kind.
    pub kind: RelKind,
    /// Markers (associations only).
    pub arrow: Arrow,
    /// Association label.
    pub label: Option<Label>,
    /// Minimum length: the number of dashes minus one.
    pub minlen: u32,
    /// Animation (needs an explicit id).
    pub anim: Anim,
    /// The statement.
    pub stmt: Span,
    /// From the end of the source group to the start of the target group.
    pub op: Span,
    /// The source name group.
    pub from_span: Span,
    /// The target name group.
    pub to_span: Span,
    /// The source group declares an entity.
    pub from_decl: bool,
    /// The target group declares an entity.
    pub to_decl: bool,
    /// The edge id in `e1@`.
    pub id_span: Option<Span>,
    /// Element id.
    pub eid: ElementId,
    /// Position in the element order.
    pub ord: u64,
}

/// `classDef a,b css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    /// Class names.
    pub names: Vec<String>,
    /// The declarations as written (`\,` escapes kept).
    pub css: String,
    /// The statement.
    pub stmt: Span,
}

/// `class a,b c1,c2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassAssign {
    /// Targets.
    pub targets: Vec<String>,
    /// Classes.
    pub classes: Vec<String>,
    /// The statement.
    pub stmt: Span,
}

/// `style id css`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleStmt {
    /// Target id.
    pub target: String,
    /// The declarations as written.
    pub css: String,
    /// The statement.
    pub stmt: Span,
}

/// `accTitle: ...` or `accDescr ...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acc {
    /// The trimmed text.
    pub text: String,
    /// `accDescr { ... }` block form.
    pub block: bool,
    /// The statement.
    pub stmt: Span,
}

/// A `Id@{ ... }` statement that was folded into its target. Kept so the planner can leave
/// elements alone whose text is spread over several statements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaAssign {
    /// Target id.
    pub target: String,
    /// The statement.
    pub stmt: Span,
}

/// Where an id is written, for renames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdRef {
    /// The id.
    pub id: String,
    /// The identifier or string token.
    pub span: Span,
}

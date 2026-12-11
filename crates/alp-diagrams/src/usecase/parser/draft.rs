//! What statement parsing produces before the semantic pass (`finalize.rs`) merges it into a
//! [`Usecase`](super::super::doc::Usecase): one draft per statement, spans absolute.

use super::super::model::{Arrow, Dir, EKind, Label, RelKind};
use alp_mermaid_common::diag::Span;

/// A `key: value` pair inside `@{ ... }`.
#[derive(Debug, Clone)]
pub struct MetaProp {
    /// Key.
    pub key: String,
    /// Value.
    pub val: MetaVal,
    /// Where it is.
    pub span: Span,
}

/// A metadata value.
#[derive(Debug, Clone, PartialEq)]
pub enum MetaVal {
    /// Identifier or string.
    Str(String),
    /// `true` or `false`.
    Bool(bool),
}

/// One `@{ ... }` block.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    /// The properties in order.
    pub props: Vec<MetaProp>,
}

/// An entity name as written: id or string, optional label group, metadata, stereotype, marks.
#[derive(Debug, Clone)]
pub struct Name {
    /// The id (derived from the string for string forms).
    pub id: String,
    /// The identifier or string token.
    pub id_span: Span,
    /// Written as a string.
    pub string_form: bool,
    /// Label (the id when none was written).
    pub label: Label,
    /// A `(label)` or `[label]` group was written.
    pub has_group: bool,
    /// The group was `[label]`.
    pub rect: bool,
    /// `@{ ... }`.
    pub meta: Option<Meta>,
    /// `<<stereotype>>`.
    pub stereo: Option<String>,
    /// `:::` classes.
    pub marks: Vec<String>,
    /// The whole group.
    pub whole: Span,
}

impl Name {
    /// The name carries something that declares an entity.
    pub fn explicit(&self) -> bool {
        self.has_group || self.meta.is_some() || self.stereo.is_some()
    }
}

/// An entity declaration.
#[derive(Debug, Clone)]
pub struct DeclDraft {
    /// Actor (from `actor`) or use case.
    pub kind: EKind,
    /// The name.
    pub name: Name,
    /// Enclosing boundary.
    pub parent: Option<String>,
    /// The statement.
    pub stmt: Span,
    /// The statement holds only this name.
    pub solo: bool,
}

/// The right side of a relationship statement.
#[derive(Debug, Clone)]
pub struct Tail {
    /// `e1@` id and its span.
    pub edge_id: Option<(String, Span)>,
    /// Kind.
    pub kind: RelKind,
    /// Markers.
    pub arrow: Arrow,
    /// Label.
    pub label: Option<Label>,
    /// Minimum length.
    pub minlen: u32,
    /// From the end of the source group to the start of the target group.
    pub op: Span,
    /// The target.
    pub target: Name,
}

/// A relationship statement.
#[derive(Debug, Clone)]
pub struct RelDraft {
    /// Source name.
    pub src: Name,
    /// The source is a declaration (`actor` statement or explicit group).
    pub src_decl: bool,
    /// The tail.
    pub tail: Tail,
    /// The statement.
    pub stmt: Span,
}

/// A boundary header.
#[derive(Debug, Clone)]
pub struct BoundaryDraft {
    /// Id.
    pub id: String,
    /// Title.
    pub label: Label,
    /// Id derived from a string.
    pub generated: bool,
    /// The identifier or string.
    pub id_span: Span,
    /// The name group (id, label).
    pub name: Span,
    /// `@{ ... }`.
    pub meta: Option<Meta>,
    /// `:::` classes.
    pub marks: Vec<String>,
    /// The header.
    pub header: Span,
    /// The block, filled in at `end`.
    pub block: Span,
}

/// A note.
#[derive(Debug, Clone)]
pub struct NoteDraft {
    /// Target id.
    pub target: String,
    /// Target token.
    pub target_span: Span,
    /// Text.
    pub label: Label,
    /// The label as written.
    pub label_span: Span,
    /// The statement.
    pub stmt: Span,
}

/// A JSON table.
#[derive(Debug, Clone)]
pub struct JsonDraft {
    /// Id.
    pub id: String,
    /// Id token.
    pub id_span: Span,
    /// The object, verbatim.
    pub raw: String,
    /// The object literal.
    pub raw_span: Span,
    /// `:::` classes.
    pub marks: Vec<String>,
    /// The statement.
    pub stmt: Span,
}

/// `Id@{ ... }`.
#[derive(Debug, Clone)]
pub struct AssignDraft {
    /// Target id.
    pub target: String,
    /// Target token.
    pub target_span: Span,
    /// The block.
    pub meta: Meta,
    /// The statement.
    pub stmt: Span,
}

/// Everything the statements said.
#[derive(Debug, Default)]
pub struct Drafts {
    /// `direction`.
    pub direction: Option<(Dir, Span)>,
    /// `accTitle`.
    pub acc_title: Option<(String, Span)>,
    /// `accDescr` with the block flag.
    pub acc_descr: Option<(String, bool, Span)>,
    /// Entity declarations.
    pub decls: Vec<DeclDraft>,
    /// Relationships.
    pub rels: Vec<RelDraft>,
    /// Boundaries.
    pub boundaries: Vec<BoundaryDraft>,
    /// Notes.
    pub notes: Vec<NoteDraft>,
    /// JSON tables.
    pub jsons: Vec<JsonDraft>,
    /// Metadata assignments.
    pub assigns: Vec<AssignDraft>,
    /// `classDef`.
    pub class_defs: Vec<super::super::model::ClassDef>,
    /// `class`.
    pub class_assigns: Vec<super::super::model::ClassAssign>,
    /// `style`.
    pub styles: Vec<super::super::model::StyleStmt>,
}

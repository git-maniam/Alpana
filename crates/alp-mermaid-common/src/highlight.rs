//! Syntax-highlight token classes (spec §9.2), shared by lexers and the code editor.

use crate::diag::Span;

/// What a highlighted range is. The UI maps each class to a colour; lexers never pick colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenClass {
    /// Anything without a more specific class.
    Plain,
    /// The diagram header keyword (`flowchart`, `sequenceDiagram`, …).
    Header,
    /// Frontmatter text between the `---` fences (YAML).
    Frontmatter,
    /// `%%{ … }%%` directive.
    Directive,
    /// `%%` comment.
    Comment,
    /// Statement keyword (`subgraph`, `participant`, `section`, `class`, `style`, …).
    Keyword,
    /// Element identifier.
    Identifier,
    /// Quoted label or string.
    String,
    /// Markdown string (`"` + backtick …).
    MarkdownString,
    /// Arrow or other operator.
    Operator,
    /// Numeric literal.
    Number,
    /// Date literal.
    Date,
    /// Colour literal such as `#ff3300` (the editor may draw a swatch).
    Color,
    /// `@{ … }` metadata block.
    Metadata,
    /// Something the lexer knows is wrong.
    Error,
}

/// A classified byte range of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    /// Byte range into the source (or into the line, for per-line lexers; see the lexer's docs).
    pub span: Span,
    /// Its class.
    pub class: TokenClass,
}

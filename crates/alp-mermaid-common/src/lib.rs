//! Mermaid syntax shared by all diagram types (spec §6): CST, preamble, config, lexing.

pub mod acc;
pub mod config;
pub mod cst;
pub mod defaults;
pub mod diag;
pub mod entities;
pub mod highlight;
pub mod ident;
pub mod indent;
pub mod lex;
pub mod meta;
pub mod preamble;
pub mod scan;
pub mod styling;
pub mod text;

pub use defaults::KindDefaults;
pub use diag::{apply_edits, Diagnostic, QuickFix, Severity, Span, TextEdit};
pub use highlight::{HighlightSpan, TokenClass};

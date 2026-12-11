//! The ZenUML parser: text to [`Zenuml`] plus a lossless CST.
//!
//! The statement loop is iterative and every step consumes at least one byte, so hostile input
//! costs linear time. Statements are flat CST nodes (nesting lives in the item list). A statement
//! that does not parse becomes one `ERROR` node covering the rest of its line, kept verbatim, with
//! a diagnostic. The statement grammar is in [`super::stmt`].

use super::model::{Item, ItemKind, Zenuml};
use super::syntax::{ident_len, line_end};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeId, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

/// CST node kinds.
pub(super) mod nk {
    use super::NodeKind;
    /// The `zenuml` header.
    pub const HEADER: NodeKind = NodeKind(1);
    /// One statement.
    pub const STMT: NodeKind = NodeKind(2);
    /// A statement that did not parse.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// What an open block was opened by, for the checks on `else`, `catch` and `finally`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    /// A message or `new` block: no branches.
    Plain,
    /// `if`: `else if` and `else` may follow.
    If,
    /// `try`: `catch` and `finally` may follow.
    Try,
    /// Any other fragment: no branches.
    Other,
}

/// An open block.
pub(super) struct Frame {
    /// Where the opening statement starts.
    pub at: Span,
    /// What opened it.
    pub family: Family,
    /// The branch written last (`None` right after the opening line).
    pub last: Option<super::model::BranchWord>,
}

/// Parser state.
pub(super) struct P<'a> {
    pub src: &'a str,
    pub b: CstBuilder,
    pub m: Zenuml,
    pub diags: Vec<Diagnostic>,
    pub passthrough: Vec<Span>,
    pub stack: Vec<Frame>,
    pub header_seen: bool,
    /// Still among the participant lines at the top.
    pub in_head: bool,
}

/// Entry point used by the `DiagramKind` implementation.
pub(super) fn parse(input: &ParseInput<'_>) -> ParseOutcome {
    let src = input.src;
    if src.len() > MAX_INPUT {
        return ParseOutcome::Parsed(ParseOutput {
            model: None,
            cst: None,
            diagnostics: vec![Diagnostic::new(
                Severity::Error,
                0..0,
                "input-too-large",
                format!("The diagram is larger than the {} MB limit.", MAX_INPUT >> 20),
            )],
            passthrough: Vec::new(),
        });
    }
    let mut body = input.body_start.min(src.len());
    while !src.is_char_boundary(body) {
        body -= 1;
    }
    let mut p = P {
        src,
        b: CstBuilder::new(src),
        m: Zenuml::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        stack: Vec::new(),
        header_seen: false,
        in_head: true,
    };
    p.gap_to(body);
    p.run(body);
    p.finish();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.m.normalize();
    p.m.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

impl<'a> P<'a> {
    /// Tokenise `[b.pos(), to)` as the space between statements: blanks, line breaks and
    /// comments (`//` and `%%`).
    pub(super) fn gap_to(&mut self, to: usize) {
        let to = to.min(self.src.len());
        while self.b.pos() < to {
            let p = self.b.pos();
            let rest = &self.src[p..to];
            let Some(c) = rest.chars().next() else { break };
            let (kind, len) = if rest.starts_with("\r\n") {
                (TokKind::Newline, 2)
            } else if c == '\n' {
                (TokKind::Newline, 1)
            } else if matches!(c, ' ' | '\t' | '\r') {
                let n = rest
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t' | b'\r'))
                    .count();
                let n = if rest[..n].ends_with('\r') && rest[n..].starts_with('\n') {
                    n - 1
                } else {
                    n
                };
                (TokKind::Whitespace, n.max(1))
            } else if rest.starts_with("//") || rest.starts_with("%%") {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else {
                (TokKind::Other, c.len_utf8())
            };
            self.b.token(kind, len);
        }
    }

    /// The start of the next statement at or after `from`: past blanks, line breaks and comment
    /// lines.
    fn skip_gap(&self, from: usize) -> usize {
        let b = self.src.as_bytes();
        let mut i = from;
        while i < b.len() {
            match b[i] {
                b' ' | b'\t' | b'\r' | b'\n' => i += 1,
                b'/' | b'%' if b.get(i + 1) == Some(&b[i]) => i = line_end(self.src, i),
                _ => break,
            }
        }
        i
    }

    fn run(&mut self, from: usize) {
        let mut pos = from;
        while pos < self.src.len() {
            let next = self.skip_gap(pos);
            self.gap_to(next);
            if next >= self.src.len() {
                break;
            }
            let end = self.statement(next).max(next + 1);
            pos = end.min(self.src.len());
            while !self.src.is_char_boundary(pos) {
                pos += 1;
            }
        }
    }

    /// Tokenise `[from, to)` as the inside of a statement: words and blanks (and line breaks of
    /// a statement that spans lines). Nothing here is a comment.
    pub(super) fn stmt_tokens(&mut self, to: usize) {
        let to = to.min(self.src.len());
        while self.b.pos() < to {
            let p = self.b.pos();
            let rest = &self.src[p..to];
            let Some(c) = rest.chars().next() else { break };
            let (kind, len) = if rest.starts_with("\r\n") {
                (TokKind::Newline, 2)
            } else if c == '\n' {
                (TokKind::Newline, 1)
            } else if matches!(c, ' ' | '\t' | '\r') {
                let n = rest
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t' | b'\r'))
                    .count();
                (TokKind::Whitespace, n.max(1))
            } else {
                let n: usize = rest
                    .chars()
                    .take_while(|c| !c.is_whitespace())
                    .map(char::len_utf8)
                    .sum();
                (TokKind::Word, n.max(1))
            };
            self.b.token(kind, len);
        }
    }

    /// A CST node of `kind` over `start..end`; the tokens before `start` are already emitted.
    pub(super) fn node(&mut self, kind: NodeKind, start: usize, end: usize) -> NodeId {
        self.gap_to(start);
        let id = self.b.start_node(kind);
        self.stmt_tokens(end);
        self.b.finish_node();
        id
    }

    /// Add a statement to the model and the CST. Returns the position after it.
    pub(super) fn push_item(&mut self, kind: ItemKind, start: usize, end: usize) -> usize {
        let node = self.node(nk::STMT, start, end);
        if !matches!(kind, ItemKind::Decl(_) | ItemKind::Title(_)) {
            self.in_head = false;
        }
        self.m.items.push(Item {
            kind,
            node: Some(node),
            span: start..end,
            eid: alp_core::ElementId(0),
        });
        end
    }

    /// Keep `start..end` verbatim as an `ERROR` node after reporting `d`. Returns the position
    /// after it.
    pub(super) fn error_stmt(&mut self, start: usize, end: usize, d: Diagnostic) -> usize {
        self.diags.push(d);
        let mut end = end.max(start + 1).min(self.src.len());
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        self.node(nk::ERROR, start, end);
        self.passthrough.push(start..end);
        end
    }

    /// An error with `code` over `span`.
    pub(super) fn err(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
        Diagnostic::new(Severity::Error, span, code, msg)
    }

    fn header(&mut self, start: usize) -> usize {
        self.header_seen = true;
        let eol = line_end(self.src, start);
        let word = "zenuml";
        let rest = &self.src[start..];
        if rest.starts_with(word) && ident_len(&rest[word.len()..]) == 0 {
            let end = start + word.len();
            self.node(nk::HEADER, start, end);
            self.m.header = start..end;
            return end;
        }
        let end = start + self.src[start..eol].trim_end().len();
        let d = Self::err(
            start..end.max(start + 1),
            "missing-header",
            "Expected `zenuml` to start the diagram.",
        );
        self.error_stmt(start, end, d)
    }

    pub(super) fn statement(&mut self, start: usize) -> usize {
        if !self.header_seen {
            return self.header(start);
        }
        self.stmt(start)
    }

    /// Close the parse: report what is still open.
    fn finish(&mut self) {
        let open: Vec<Span> = self.stack.iter().map(|f| f.at.clone()).collect();
        for at in open {
            self.diags.push(Self::err(
                at,
                "unterminated-block",
                "This block is never closed: add `}`.",
            ));
        }
        if !self.header_seen {
            self.diags.push(Self::err(
                0..0,
                "missing-header",
                "Expected `zenuml` to start the diagram.",
            ));
        }
    }
}

/// Parse a canonical body and return the message of its first error, if any. Commands use it
/// to refuse a change whose text ZenUML would not accept.
pub(super) fn first_error(text: &str) -> Option<String> {
    errors_of(text).into_iter().next()
}

/// The messages of every error in `text` (a body that starts with the header).
pub(super) fn errors_of(text: &str) -> Vec<String> {
    use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
    let pre = alp_mermaid_common::preamble::parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match parse(&input) {
        ParseOutcome::Parsed(out) => out
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .collect(),
        ParseOutcome::NotYetImplemented => Vec::new(),
    }
}

//! The Sequence parser: text to [`Sequence`] plus a lossless CST.
//!
//! The statement loop is iterative and every step consumes at least one byte, so hostile input
//! costs linear time. Statements are flat CST nodes (nesting lives in the item list). A statement
//! that does not parse becomes one `ERROR` node covering the rest of its line, kept verbatim, with
//! a diagnostic. The statement grammar is in [`super::stmt`].

use super::model::{Item, ItemKind, Sequence};
use super::syntax::{entity_len, is_word_char, statement_end};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

/// CST node kinds.
pub(super) mod nk {
    use super::NodeKind;
    /// The `sequenceDiagram` header.
    pub const HEADER: NodeKind = NodeKind(1);
    /// One statement.
    pub const STMT: NodeKind = NodeKind(2);
    /// A statement that did not parse.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// An open `box` or fragment.
pub(super) enum Frame {
    /// A fragment: its keyword and where the keyword is.
    Frag {
        /// The fragment keyword.
        kind: &'static str,
        /// Where it is written.
        kw: Span,
    },
    /// A box.
    Box {
        /// Where `box` is written.
        kw: Span,
    },
}

/// Parser state.
pub(super) struct P<'a> {
    pub src: &'a str,
    pub b: CstBuilder,
    pub m: Sequence,
    pub diags: Vec<Diagnostic>,
    pub passthrough: Vec<Span>,
    pub stack: Vec<Frame>,
    pub header_seen: bool,
    /// Open activations per participant (arena index).
    pub acts: Vec<i32>,
    /// A `create` waiting for its message.
    pub pending_create: Option<(usize, Span)>,
    /// A `destroy` waiting for its message.
    pub pending_destroy: Option<(usize, Span)>,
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
        m: Sequence::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        stack: Vec::new(),
        header_seen: false,
        acts: Vec::new(),
        pending_create: None,
        pending_destroy: None,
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
    /// Tokenise `[b.pos(), to)` as the space between statements: blanks, line breaks, `;`
    /// separators and comments.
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
            } else if rest.starts_with("%%") || (c == '#' && entity_len(rest) == 0) {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else {
                (TokKind::Other, c.len_utf8())
            };
            self.b.token(kind, len);
        }
    }

    /// The start of the next statement at or after `from`: past blanks, line breaks, `;`
    /// separators and comment lines.
    fn skip_gap(&self, from: usize) -> usize {
        let b = self.src.as_bytes();
        let mut i = from;
        while i < b.len() {
            match b[i] {
                b' ' | b'\t' | b'\r' | b'\n' | b';' => i += 1,
                b'%' if b.get(i + 1) == Some(&b'%') => i = self.eol(i),
                b'#' if entity_len(&self.src[i..]) == 0 => i = self.eol(i),
                _ => break,
            }
        }
        i
    }

    /// The end of the line that contains `pos` (before `\r\n` or `\n`).
    pub(super) fn eol(&self, pos: usize) -> usize {
        let r = &self.src[pos.min(self.src.len())..];
        match r.find('\n') {
            Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => pos + i - 1,
            Some(i) => pos + i,
            None => self.src.len(),
        }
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

    /// Tokenise `[from, to)` as the inside of a statement: words and blanks (and line breaks of a
    /// multi-line statement). Nothing here is a comment.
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
    pub(super) fn node(&mut self, kind: NodeKind, start: usize, end: usize) -> alp_mermaid_common::cst::NodeId {
        self.gap_to(start);
        let id = self.b.start_node(kind);
        self.stmt_tokens(end);
        self.b.finish_node();
        id
    }

    /// Add a statement to the model and the CST. Returns the position after it.
    pub(super) fn push_item(&mut self, kind: ItemKind, start: usize, end: usize) -> usize {
        let node = self.node(nk::STMT, start, end);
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

    /// A warning with `code` over `span`.
    pub(super) fn warn(&mut self, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags
            .push(Diagnostic::new(Severity::Warning, span, code, msg));
    }

    /// `end` with the trailing blanks removed.
    pub(super) fn trim_end(&self, start: usize, end: usize) -> usize {
        let t = self.src[start..end].trim_end().len();
        start + t
    }

    fn header(&mut self, start: usize) -> usize {
        self.header_seen = true;
        let line_end = statement_end(self.src, start);
        let word = "sequenceDiagram";
        let rest = &self.src[start..];
        if rest.starts_with(word) && !rest[word.len()..].starts_with(is_word_char) {
            let end = start + word.len();
            self.node(nk::HEADER, start, end);
            self.m.header = start..end;
            return end;
        }
        let end = self.trim_end(start, line_end);
        let d = Self::err(
            start..end.max(start + 1),
            "missing-header",
            "Expected `sequenceDiagram` to start the diagram.",
        );
        self.error_stmt(start, end, d)
    }

    pub(super) fn statement(&mut self, start: usize) -> usize {
        if !self.header_seen {
            return self.header(start);
        }
        self.stmt(start)
    }

    /// Close the parse: report what is still open or waiting.
    fn finish(&mut self) {
        let open: Vec<Span> = self
            .stack
            .iter()
            .map(|f| match f {
                Frame::Frag { kw, .. } | Frame::Box { kw, .. } => kw.clone(),
            })
            .collect();
        for kw in open {
            self.diags.push(Self::err(
                kw,
                "unterminated-fragment",
                "This block is never closed: add `end`.",
            ));
        }
        if !self.header_seen {
            self.diags.push(Self::err(
                0..0,
                "missing-header",
                "Expected `sequenceDiagram` to start the diagram.",
            ));
        }
        if let Some((_, span)) = self.pending_create.take() {
            self.diags.push(Self::err(
                span,
                "bad-create",
                "A `create` needs a message that is sent to the new participant right after it.",
            ));
        }
        if let Some((_, span)) = self.pending_destroy.take() {
            self.diags.push(Self::err(
                span,
                "bad-destroy",
                "A `destroy` needs a message to or from the participant right after it.",
            ));
        }
    }
}

/// Parse a canonical body and return the message of its first error, if any. Commands use it
/// to refuse a change whose text Mermaid would not accept.
pub(super) fn first_error(text: &str) -> Option<String> {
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
            .find(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone()),
        ParseOutcome::NotYetImplemented => None,
    }
}

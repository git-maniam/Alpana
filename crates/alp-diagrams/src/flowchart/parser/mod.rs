//! The flowchart parser: text to [`Flowchart`] plus a lossless CST.
//!
//! The statement loop here is iterative (subgraph nesting is a scope stack, not recursion), every
//! scanning step either consumes at least one byte or ends the loop, and a failed statement
//! becomes one `ERROR` node covering the rest of its line, so hostile input costs linear time.
//!
//! Span conventions are documented in `model.rs`. Statements are scanned first (no side effects)
//! and only applied to the model and CST when they scanned cleanly.

mod edge;
mod styling;
mod subgraph;
mod vertex;

use super::lexer::{keyword_at, line_end, skip_ws};
use super::model::{nk, Direction, Flowchart, HeaderKeyword, Mention, MentionRole};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, TokKind};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::Diagnostic;

/// Largest accepted source (bytes).
pub const MAX_INPUT: usize = 10 * 1024 * 1024;
/// Deepest accepted subgraph nesting.
pub const MAX_DEPTH: usize = 1000;

/// Model fields whose statement span is only known when the statement ends.
#[derive(Default)]
pub(super) struct Pend {
    pub nodes: Vec<String>,
    pub edges: Vec<usize>,
    pub mentions: Vec<(String, usize)>,
    pub node_data: Vec<(String, usize)>,
    pub edge_data: Vec<(usize, usize)>,
}

pub(super) struct Parser<'a> {
    pub src: &'a str,
    pub b: CstBuilder,
    pub f: Flowchart,
    pub diags: Vec<Diagnostic>,
    pub passthrough: Vec<Span>,
    /// Open subgraphs, as indices into `f.subgraphs`.
    pub scope: Vec<usize>,
    /// Subgraph headers beyond [`MAX_DEPTH`] whose `end` is still to come.
    pub overflow: usize,
    pub generated: u32,
    pub pend: Pend,
    /// Offset of the last `"` in the source (guards unterminated-string rescans).
    pub last_quote: Option<usize>,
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
                format!(
                    "The diagram is larger than the {} MB limit.",
                    MAX_INPUT >> 20
                ),
            )],
            passthrough: Vec::new(),
        });
    }
    let mut body = input.body_start.min(src.len());
    while !src.is_char_boundary(body) {
        body -= 1;
    }
    let mut p = Parser {
        src,
        b: CstBuilder::new(src),
        f: Flowchart::new(HeaderKeyword::Flowchart, None),
        diags: Vec::new(),
        passthrough: Vec::new(),
        scope: Vec::new(),
        overflow: 0,
        generated: 0,
        pend: Pend::default(),
        last_quote: src.rfind('"'),
    };
    p.preamble(body);
    p.header();
    p.run();
    p.finish();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.f.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.f)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

impl<'a> Parser<'a> {
    pub fn pos(&self) -> usize {
        self.b.pos()
    }

    pub fn byte(&self, at: usize) -> Option<u8> {
        self.src.as_bytes().get(at).copied()
    }

    /// A token from the current position to `end`.
    pub fn tok(&mut self, kind: TokKind, end: usize) {
        let p = self.pos();
        if end > p {
            self.b.token(kind, end - p);
        }
    }

    /// Whitespace from the current position to `end`.
    pub fn ws_to(&mut self, end: usize) {
        self.tok(TokKind::Whitespace, end);
    }

    pub fn diag(&mut self, sev: Severity, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(sev, span, code, msg));
    }

    pub fn error(&mut self, at: usize, code: &'static str, msg: impl Into<String>) {
        let span = self.span_at(at);
        self.diag(Severity::Error, span, code, msg);
    }

    /// A one-character span at `at` (empty at the end of the text).
    pub fn span_at(&self, at: usize) -> Span {
        let at = at.min(self.src.len());
        let n = self.src[at..].chars().next().map_or(0, char::len_utf8);
        at..at + n
    }

    pub fn scope_name(&self) -> Option<String> {
        self.scope.last().map(|&i| self.f.subgraphs[i].name.clone())
    }

    pub fn add_mention(&mut self, name: &str, span: Span, stmt: Option<Span>, role: MentionRole) {
        let list = self.f.mentions.entry(name.to_string()).or_default();
        if stmt.is_none() {
            self.pend.mentions.push((name.to_string(), list.len()));
        }
        list.push(Mention {
            span,
            stmt: stmt.unwrap_or(0..0),
            role,
        });
    }

    /// Fill in the statement span of everything recorded while the statement was scanned.
    pub fn patch(&mut self, stmt: &Span) {
        for (n, i) in std::mem::take(&mut self.pend.mentions) {
            if let Some(m) = self.f.mentions.get_mut(&n).and_then(|l| l.get_mut(i)) {
                m.stmt = stmt.clone();
            }
        }
        for n in std::mem::take(&mut self.pend.nodes) {
            if let Some(node) = self.f.nodes.get_mut(&n) {
                node.spans.stmt = stmt.clone();
            }
        }
        for (n, i) in std::mem::take(&mut self.pend.node_data) {
            if let Some(d) = self
                .f
                .nodes
                .get_mut(&n)
                .and_then(|x| x.spans.data.get_mut(i))
            {
                d.stmt = stmt.clone();
            }
        }
        for i in std::mem::take(&mut self.pend.edges) {
            self.f.edges[i].spans.stmt = stmt.clone();
        }
        for (e, i) in std::mem::take(&mut self.pend.edge_data) {
            if let Some(d) = self.f.edges[e].spans.data.get_mut(i) {
                d.stmt = stmt.clone();
            }
        }
    }

    /// Preamble text (frontmatter, directives, comments) as trivia-like tokens outside any node.
    fn preamble(&mut self, body: usize) {
        while self.pos() < body {
            let p = self.pos();
            let s = self.src;
            let end = line_end(s, p).min(body);
            let q = skip_ws(s, p).min(end);
            if q > p {
                self.ws_to(q);
            } else if s[p..].starts_with('\n') {
                self.b.token(TokKind::Newline, 1);
            } else if s[p..].starts_with("\r\n") {
                self.b.token(TokKind::Newline, 2);
            } else if s[p..].starts_with("%%") {
                self.tok(TokKind::Comment, end.max(p + 1));
            } else {
                self.tok(TokKind::Other, end.max(p + 1));
            }
        }
    }

    /// `flowchart TD`, `graph LR;` and friends.
    fn header(&mut self) {
        let s = self.src;
        let p = skip_ws(s, self.pos());
        let (kw, hk) = [
            ("flowchart-elk", HeaderKeyword::FlowchartElk),
            ("flowchart", HeaderKeyword::Flowchart),
            ("graph", HeaderKeyword::Graph),
        ]
        .into_iter()
        .find(|(k, _)| s[p..].starts_with(k) && keyword_at(s, p, k))
        .map_or((None, HeaderKeyword::Flowchart), |(k, h)| (Some(k), h));
        let Some(kw) = kw else {
            if p < s.len() {
                self.error(
                    p,
                    "missing-header",
                    "Expected `flowchart` or `graph` to start the diagram.",
                );
            }
            return;
        };
        self.f.header = hk;
        self.ws_to(p);
        self.b.start_node(nk::HEADER);
        self.tok(TokKind::Word, p + kw.len());
        self.f.header_span = p..p + kw.len();
        if hk == HeaderKeyword::FlowchartElk {
            self.diag(
                Severity::Warning,
                p..p + kw.len(),
                "flowchart-elk-deprecated",
                "`flowchart-elk` is deprecated; use `flowchart` with the ELK layout in the config.",
            );
        }
        let end = line_end(s, p);
        let q = skip_ws(s, p + kw.len());
        let mut e = q;
        while e < end
            && !matches!(self.byte(e), Some(b' ' | b'\t' | b';'))
            && !s[e..].starts_with("%%")
        {
            e += 1;
        }
        if e > q {
            match Direction::parse(&s[q..e]) {
                Some(d) => {
                    self.f.direction = Some(d);
                    self.f.direction_span = Some(q..e);
                    self.ws_to(q);
                    self.tok(TokKind::Word, e);
                }
                None => {
                    self.error(
                        q,
                        "bad-direction",
                        "Expected a direction after the header: TB, TD, BT, RL or LR.",
                    );
                    self.ws_to(q);
                    self.tok(TokKind::Other, e);
                }
            }
        }
        self.end_stmt(e);
    }

    /// Optional `;` after a statement, then close the open node. Returns true when a `;` was
    /// consumed.
    pub fn end_stmt(&mut self, end: usize) -> bool {
        let q = skip_ws(self.src, end.max(self.pos()));
        let semi = self.byte(q) == Some(b';');
        if semi {
            self.ws_to(q);
            self.tok(TokKind::Punct, q + 1);
        }
        self.b.finish_node();
        semi
    }

    /// `from..to` (the rest of a statement) kept verbatim as an `ERROR` node, with a diagnostic.
    pub fn error_stmt(
        &mut self,
        from: usize,
        to: usize,
        at: usize,
        code: &'static str,
        msg: impl Into<String>,
    ) {
        let s = self.src;
        let mut to = to
            .max(from + s[from..].chars().next().map_or(0, char::len_utf8))
            .min(s.len());
        while to > from + 1 && s.as_bytes()[to - 1].is_ascii_whitespace() {
            to -= 1;
        }
        self.error(at.max(from), code, msg);
        self.keep_verbatim(from, to);
    }

    /// Record a statement that is kept verbatim (no diagnostic).
    pub fn keep_verbatim(&mut self, from: usize, to: usize) {
        self.ws_to(from);
        self.b.start_node(nk::ERROR);
        self.tok(TokKind::Other, to);
        self.b.finish_node();
        self.f.passthrough.push(super::model::Passthrough {
            span: from..to,
            text: self.src[from..to].to_string(),
        });
        self.passthrough.push(from..to);
    }

    /// The statement loop.
    fn run(&mut self) {
        let s = self.src;
        let mut need_sep = false;
        while self.pos() < s.len() {
            let p = self.pos();
            let q = skip_ws(s, p);
            if q > p {
                self.ws_to(q);
                continue;
            }
            if s[p..].starts_with('\n') {
                self.b.token(TokKind::Newline, 1);
                need_sep = false;
            } else if s[p..].starts_with("\r\n") {
                self.b.token(TokKind::Newline, 2);
                need_sep = false;
            } else if s[p..].starts_with(';') {
                self.b.token(TokKind::Punct, 1);
                need_sep = false;
            } else if s[p..].starts_with("%%") {
                self.tok(TokKind::Comment, line_end(s, p));
            } else if need_sep {
                let e = line_end(s, p);
                self.error_stmt(
                    p,
                    e,
                    p,
                    "unexpected-text",
                    "Unexpected text: statements are separated by a line break or `;`.",
                );
                need_sep = false;
            } else {
                let semi = self.statement(p);
                need_sep = !semi;
            }
        }
    }

    /// Dispatch one statement starting at `p`. Returns true when it ended with `;`.
    fn statement(&mut self, p: usize) -> bool {
        let s = self.src;
        let k = |w: &str| {
            keyword_at(s, p, w) || (s[p..].starts_with(w) && s[p + w.len()..].starts_with("%%"))
        };
        if k("subgraph") {
            self.subgraph_stmt(p)
        } else if k("end") {
            self.end_kw(p)
        } else if k("direction") {
            self.direction_stmt(p)
        } else if k("classDef") {
            self.classdef_stmt(p)
        } else if k("class") {
            self.class_stmt(p)
        } else if k("style") {
            self.style_stmt(p)
        } else if k("linkStyle") {
            self.linkstyle_stmt(p)
        } else if k("click") {
            self.click_stmt(p)
        } else if self.is_acc(p) {
            self.acc_stmt(p)
        } else {
            self.vertex_stmt(p)
        }
    }

    /// End of input: unterminated subgraphs, then the post-pass.
    fn finish(&mut self) {
        let open = std::mem::take(&mut self.scope);
        for i in open {
            let sp = self.f.subgraphs[i].spans.header.clone();
            self.diag(
                Severity::Error,
                sp,
                "unterminated-subgraph",
                "This `subgraph` has no matching `end`.",
            );
            let end = self
                .src
                .trim_end()
                .len()
                .max(self.f.subgraphs[i].spans.header.end);
            self.f.subgraphs[i].spans.block = self.f.subgraphs[i].spans.block.start..end;
        }
        self.reclassify();
    }
}

#[cfg(test)]
mod tests;

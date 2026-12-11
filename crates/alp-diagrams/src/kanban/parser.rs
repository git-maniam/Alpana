//! The Kanban parser: text to [`Board`] plus a lossless CST.
//!
//! The outline of indentation widths (shared with Timeline and Journey) gives the lines. As in
//! Mermaid, the width of the first node is the column width: a node with exactly that width
//! starts a column, any other node is a card of the last column. A node narrower than the
//! columns is accepted only as the very last node; a node after it is an error. Each line is one
//! statement (a `@{ }` block may span several lines). A line that does not lex becomes one
//! `ERROR` node covering the rest of the line, with a diagnostic.

use super::model::{nk, Board, Column, Node, Spans};
use super::stmt::{line_end, line_full_end, parse_node};
use super::syntax::Delim;
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::indent::outline;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    board: Board,
    diags: Vec<Diagnostic>,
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
        board: Board::new(),
        diags: Vec::new(),
    };
    p.board.section_width = input
        .config
        .get_scoped(&["sectionWidth"])
        .and_then(serde_json::Value::as_f64)
        .filter(|w| w.is_finite())
        .map(|w| w.clamp(80.0, 1000.0));
    p.run(body);
    p.emit_to(src.len());
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    let mut board = p.board;
    board.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(board)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: Vec::new(),
    })
}

impl<'a> P<'a> {
    /// Tokenise `[b.pos(), to)`: blanks, line breaks, comments, words and punctuation.
    fn emit_to(&mut self, to: usize) {
        let to = to.min(self.src.len());
        while self.b.pos() < to {
            let p = self.b.pos();
            let rest = &self.src[p..to];
            let Some(c) = rest.chars().next() else { break };
            let (kind, len) = if rest.starts_with("\r\n") {
                (TokKind::Newline, 2)
            } else if c == '\n' {
                (TokKind::Newline, 1)
            } else if c == ' ' || c == '\t' || c == '\r' {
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
            } else if rest.starts_with("%%") {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else if c.is_alphanumeric() || c == '_' {
                let n: usize = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .map(char::len_utf8)
                    .sum();
                (TokKind::Word, n)
            } else {
                (TokKind::Punct, c.len_utf8())
            };
            self.b.token(kind, len);
        }
    }

    fn leaf(&mut self, kind: alp_mermaid_common::cst::NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn error(&mut self, span: Span, code: &'static str, msg: String) {
        self.diags.push(Diagnostic::new(Severity::Error, span, code, msg));
    }

    fn run(&mut self, body: usize) {
        let src = self.src;
        let rest = src.get(body..).unwrap_or("");
        let line_start = src[..body].rfind('\n').map_or(0, |i| i + 1);
        if !rest.starts_with("kanban") {
            let end = line_end(src, body).max(body + 1).min(src.len());
            self.error(
                body..end,
                "missing-header",
                "Expected `kanban` to start the diagram.".to_owned(),
            );
            self.leaf(nk::ERROR, body, line_end(src, body));
            return;
        }
        self.board.header = body..body + 6;
        let header_stop = line_end(src, body);
        self.board.header_full = line_start..line_full_end(src, body);
        self.leaf(nk::HEADER, body, body + 6);
        let tail = src.get(body + 6..header_stop).unwrap_or("").trim();
        if !tail.is_empty() && !tail.starts_with("%%") {
            self.error(
                body + 6..header_stop,
                "header-extra",
                "Put the first column on its own line after `kanban`.".to_owned(),
            );
        }
        let from = self.board.header_full.end;
        let ol = outline(src, from..src.len());
        let mut skip_until = 0;
        let mut col_width: Option<usize> = None;
        let mut pending_low: Option<Span> = None;
        for line in &ol.lines {
            if line.line.start < skip_until {
                continue;
            }
            let start = line.content.start;
            let stop = line_end(src, start);
            let parsed = match parse_node(src, start) {
                Ok(p) => p,
                Err(e) => {
                    self.error(e.span.clone(), e.code, e.message);
                    skip_until = line_full_end(src, start);
                    let mut end = stop;
                    while end > start + 1 && src.as_bytes()[end - 1].is_ascii_whitespace() {
                        end -= 1;
                    }
                    self.leaf(nk::ERROR, start, end);
                    continue;
                }
            };
            let full_end = line_full_end(src, parsed.end);
            skip_until = full_end;
            if let Some(low) = pending_low.take() {
                self.error(
                    low,
                    "items-without-section",
                    "A node indented less than the columns must come last.".to_owned(),
                );
            }
            if line.mixed {
                self.diags.push(Diagnostic::new(
                    Severity::Warning,
                    line.line.start..start,
                    "mixed-indent",
                    "This indentation mixes tabs and spaces; each counts as one column.",
                ));
            }
            let cw = *col_width.get_or_insert(line.width);
            let is_column = line.width == cw;
            if line.width < cw {
                pending_low = Some(start..parsed.end);
            }
            let (id, id_span) = match parsed.id {
                Some((t, s)) => (Some(t), Some(s)),
                None => (None, None),
            };
            let (meta, meta_span, flow) = match parsed.meta {
                Some((m, s, f)) => (m, Some(s), f),
                None => (Vec::new(), None, true),
            };
            let node = Node {
                eid: ElementId(0),
                id,
                title: parsed.title.as_ref().map(|(t, _)| t.clone()),
                delim: if parsed.shape.is_some() { parsed.delim } else { Delim::Square },
                meta,
                flow_meta: flow,
                spans: Spans {
                    indent: line.line.start..start,
                    full: line.line.start..full_end,
                    stmt: start..parsed.end,
                    id: id_span,
                    shape: parsed.shape,
                    title: parsed.title.map(|(_, s)| s),
                    meta: meta_span,
                },
            };
            let mut end = line_end(src, parsed.end);
            while end > parsed.end && src.as_bytes()[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            if is_column {
                self.leaf(nk::COLUMN, start, end);
                self.board.columns.push(Column { node, tasks: Vec::new() });
            } else {
                self.leaf(nk::TASK, start, end);
                if let Some(c) = self.board.columns.last_mut() {
                    c.tasks.push(node);
                }
            }
        }
    }
}

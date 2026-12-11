//! The GitGraph parser: text to [`GitGraph`] plus a lossless CST.
//!
//! GitGraph is line oriented, so the parser walks the lines once, iteratively, and every step
//! consumes at least one byte. A line that is not a statement becomes a verbatim statement with
//! an error, so nothing is lost and a hostile file costs linear time. The replay then adds
//! Mermaid's own errors (unknown branch, merge into itself, …) as diagnostics.

use super::model::{nk, Body, Dir, GitGraph, Header, Stmt};
use super::syntax::parse_cmd;
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    m: GitGraph,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
    header_seen: bool,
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
    let cfg = input.config;
    let main_name = cfg
        .get(&["mainBranchName"])
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .unwrap_or("main");
    let main_order = cfg
        .get(&["mainBranchOrder"])
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let parallel = cfg
        .get(&["parallelCommits"])
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let mut body = input.body_start.min(src.len());
    while !src.is_char_boundary(body) {
        body -= 1;
    }
    let mut p = P {
        src,
        b: CstBuilder::new(src),
        m: GitGraph::new(main_name, main_order, parallel),
        diags: Vec::new(),
        passthrough: Vec::new(),
        header_seen: false,
    };
    p.emit_to(body);
    p.run(body);
    p.emit_to(src.len());
    let cst = p.b.finish();
    p.m.assign_ids();
    let mut diags = p.diags;
    for d in &p.m.rp.diags {
        let span = p.m.stmts.get(d.stmt).map_or(0..0, |s| s.span.clone());
        diags.push(Diagnostic::new(d.severity, span, d.code, d.message.clone()));
    }
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

/// The content end of the line that starts at or contains `pos` (before `\r\n` or `\n`) and the
/// start of the next line.
fn line_bounds(src: &str, pos: usize) -> (usize, usize) {
    let r = &src[pos..];
    match r.find('\n') {
        Some(i) => {
            let end = if i > 0 && r.as_bytes()[i - 1] == b'\r' {
                pos + i - 1
            } else {
                pos + i
            };
            (end, pos + i + 1)
        }
        None => (src.len(), src.len()),
    }
}

fn word_len(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_alphanumeric).count()
}

impl P<'_> {
    /// Tokenise `[b.pos(), to)` generically: blanks, line breaks, comments, strings, words and
    /// punctuation.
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
            } else if c == '"' || c == '\'' {
                match rest[1..].find(c) {
                    Some(i) if !rest[..i + 2].contains('\n') => (TokKind::Str, i + 2),
                    _ => (TokKind::Punct, 1),
                }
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

    fn leaf(&mut self, kind: NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn push(&mut self, body: Body, span: Span, trail: Option<Span>, error: bool) {
        let kind = if error { nk::ERROR } else { nk::STMT };
        self.leaf(kind, span.start, span.end);
        if error {
            self.passthrough.push(span.clone());
        }
        let mut st = Stmt::new(alp_core::ElementId(0), body);
        st.origin = Some(self.m.stmts.len());
        st.span = span;
        st.trail = trail.map(|t| self.src[t].to_owned());
        self.m.stmts.push(st);
    }

    /// Keep `start..end` verbatim after reporting `d`.
    fn error_stmt(&mut self, start: usize, end: usize, d: Diagnostic) {
        self.diags.push(d);
        let text = self.src[start..end].trim_end().to_owned();
        let end = start + text.len();
        self.push(Body::Meta(vec![text]), start..end, None, true);
    }

    fn run(&mut self, from: usize) {
        let mut pos = from;
        while pos < self.src.len() {
            let (end, next) = line_bounds(self.src, pos);
            let mut at = pos;
            at += self.src[at..end]
                .bytes()
                .take_while(|b| matches!(b, b' ' | b'\t'))
                .count();
            if at < end && !self.header_seen {
                match self.header(at, end) {
                    Ok(after) => at = after,
                    Err(d) => {
                        self.header_seen = true;
                        self.error_stmt(at, end, d);
                        pos = next;
                        continue;
                    }
                }
                at += self.src[at..end]
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
            }
            pos = if at >= end {
                next
            } else {
                self.statement(at, end, next)
            };
        }
    }

    /// Parse the header at `at`; returns where the rest of the line starts.
    fn header(&mut self, at: usize, end: usize) -> Result<usize, Diagnostic> {
        if self.src[at..].starts_with("%%") {
            return Ok(end);
        }
        let line = &self.src[at..end];
        let w = word_len(line);
        if &line[..w] != "gitGraph" {
            return Err(Diagnostic::new(
                Severity::Error,
                at..at + w.max(1),
                "missing-header",
                "Expected `gitGraph` to start the diagram.",
            ));
        }
        self.header_seen = true;
        let mut h = at + w;
        let mut dir = None;
        let mut colon = false;
        let blanks = |s: &str| s.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count();
        let mut probe = h + blanks(&self.src[h..end]);
        let dw = word_len(&self.src[probe..end]);
        if let Some(d) = Dir::from_word(&self.src[probe..probe + dw]) {
            dir = Some(d);
            probe += dw;
            probe += blanks(&self.src[probe..end]);
            if self.src[probe..end].starts_with(':') {
                colon = true;
                h = probe + 1;
            } else {
                return Err(Diagnostic::new(
                    Severity::Error,
                    at..probe.max(at + 1),
                    "bad-header",
                    "A direction needs a colon: `gitGraph LR:`.",
                ));
            }
        } else if self.src[h..end].starts_with(':') {
            colon = true;
            h += 1;
        } else if !self.src[probe..end].is_empty() && !self.src[probe..end].starts_with("%%") {
            return Err(Diagnostic::new(
                Severity::Error,
                probe..end,
                "bad-header",
                "Put a line break after `gitGraph`, or write `gitGraph LR:` with a direction.",
            ));
        }
        self.m.header = Header {
            span: at..h,
            dir,
            colon,
        };
        self.leaf(nk::HEADER, at, h);
        Ok(h)
    }

    /// Parse the statement at `at` (first non-blank character of a line or of the rest of the
    /// header line); returns the start of the next line to read.
    fn statement(&mut self, at: usize, end: usize, next: usize) -> usize {
        if self.src[at..end].starts_with("%%") {
            let text = self.src[at..end].trim_end().to_owned();
            let e = at + text.len();
            self.push(Body::Comment(text), at..e, None, false);
            return next;
        }
        match parse_cmd(self.src, at, end) {
            Some(Ok(p)) => {
                self.push(Body::Cmd(p.cmd), at..p.end, p.trail, false);
                return next;
            }
            Some(Err(d)) => {
                self.error_stmt(at, end, d);
                return next;
            }
            None => {}
        }
        let line = &self.src[at..end];
        let w = word_len(line);
        let word = &line[..w];
        let rest = &line[w..];
        let is_meta = match word {
            "title" => rest.is_empty() || rest.starts_with([' ', '\t']),
            "accTitle" | "accDescr" => {
                let t = rest.trim_start_matches([' ', '\t']);
                t.starts_with(':') || (word == "accDescr" && t.starts_with('{'))
            }
            _ => false,
        };
        if !is_meta {
            let d = Diagnostic::new(
                Severity::Error,
                at..at + w.max(1),
                "unknown-statement",
                "Expected commit, branch, checkout, switch, merge or cherry-pick.",
            );
            self.error_stmt(at, end, d);
            return next;
        }
        let block = word == "accDescr" && rest.trim_start_matches([' ', '\t']).starts_with('{');
        if !block || rest.contains('}') {
            let text = line.trim_end().to_owned();
            let e = at + text.len();
            self.push(Body::Meta(vec![text]), at..e, None, false);
            return next;
        }
        // `accDescr { … }` runs to the line that holds the closing brace.
        let mut lines = vec![line.trim_end().to_owned()];
        let mut stop = end;
        let mut pos = next;
        while pos < self.src.len() {
            let (e, n) = line_bounds(self.src, pos);
            let l = self.src[pos..e].trim();
            lines.push(l.to_owned());
            stop = e;
            pos = n;
            if l.contains('}') {
                break;
            }
        }
        let e = stop.max(at);
        let tail = self.src[at..e].trim_end().len();
        self.push(Body::Meta(lines), at..at + tail, None, false);
        pos.max(next)
    }
}

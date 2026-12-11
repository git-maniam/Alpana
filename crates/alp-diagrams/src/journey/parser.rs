//! The User Journey parser: text to [`Journey`] plus a lossless CST.
//!
//! Each non-blank, non-comment line is one statement (an `accDescr { … }` block may span
//! several). As in Mermaid, a task belongs to the most recent `section` whatever its
//! indentation; tasks before the first section form the lead group. A line that does not lex
//! becomes one `ERROR` node with a diagnostic and is kept verbatim.

use super::model::{nk, Journey, Section, Spans, Task, Title};
use super::syntax::{after_keyword, classify, split_actors, Class};
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::indent::outline;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    j: Journey,
    diags: Vec<Diagnostic>,
}

/// The end of the line that holds `pos`, before `\r\n` or `\n`.
fn line_end(src: &str, pos: usize) -> usize {
    let r = src.get(pos..).unwrap_or("");
    match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => pos + i - 1,
        Some(i) => pos + i,
        None => src.len(),
    }
}

/// The end of the line that holds `pos`, with its terminator.
fn line_full_end(src: &str, pos: usize) -> usize {
    match src.get(pos..).and_then(|r| r.find('\n')) {
        Some(i) => pos + i + 1,
        None => src.len(),
    }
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
        j: Journey::new(),
        diags: Vec::new(),
    };
    p.run(body);
    p.emit_to(src.len());
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    let mut j = p.j;
    j.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(j)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: Vec::new(),
    })
}

/// The pieces of a task statement, all as byte offsets into the source.
struct TaskParts {
    name: Span,
    score: Span,
    actors: Option<Span>,
    actor_spans: Vec<Span>,
    ignored: Option<Span>,
    empty_actor: bool,
}

/// Split a task statement `code` (which starts at `start`) at its colons. `Err` carries the
/// diagnostic code and message.
fn task_parts(code: &str, start: usize) -> Result<TaskParts, (&'static str, &'static str)> {
    let Some(colon) = code.find(':') else {
        return Err(("missing-colon", "A task is written `Name: score: Actor, Actor`."));
    };
    let name = code[..colon].trim_end();
    if name.is_empty() {
        return Err(("empty-name", "A task needs a name before the first `:`."));
    }
    let data_at = colon + 1;
    let data = &code[data_at..];
    if data.is_empty() {
        return Err(("missing-score", "A task needs a score after the name: `Name: 5`."));
    }
    let trimmed = |text: &str, at: usize| -> Span {
        let lead = text.len() - text.trim_start().len();
        let t = text.trim();
        if t.is_empty() {
            start + at..start + at
        } else {
            start + at + lead..start + at + lead + t.len()
        }
    };
    let c1 = data.find(':');
    let score = trimmed(&data[..c1.unwrap_or(data.len())], data_at);
    let mut parts = TaskParts {
        name: start..start + name.len(),
        score,
        actors: None,
        actor_spans: Vec::new(),
        ignored: None,
        empty_actor: false,
    };
    let Some(c1) = c1 else { return Ok(parts) };
    let rest_at = data_at + c1 + 1;
    let rest = &code[rest_at..];
    let c2 = rest.find(':');
    let list = &rest[..c2.unwrap_or(rest.len())];
    parts.actors = Some(trimmed(list, rest_at));
    let mut off = 0;
    for piece in list.split(',') {
        let span = trimmed(piece, rest_at + off);
        if !span.is_empty() {
            parts.actor_spans.push(span);
        }
        off += piece.len() + 1;
    }
    parts.empty_actor =
        !list.trim().is_empty() && list.split(',').any(|p| p.trim().is_empty());
    if let Some(c2) = c2 {
        parts.ignored = Some(start + rest_at + c2..start + code.len());
    }
    Ok(parts)
}

impl P<'_> {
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
            } else if rest.starts_with("%%") || c == '#' {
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

    fn leaf(&mut self, kind: NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn diag(&mut self, sev: Severity, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(sev, span, code, msg.into()));
    }

    /// Report an error on `span` and keep `start..end` as an `ERROR` node.
    fn fail(&mut self, span: Span, code: &'static str, msg: &str, start: usize, end: usize) {
        self.diag(Severity::Error, span, code, msg);
        self.leaf(nk::ERROR, start, end);
    }

    fn run(&mut self, body: usize) {
        let src = self.src;
        let rest = src.get(body..).unwrap_or("");
        let line_start = src[..body].rfind('\n').map_or(0, |i| i + 1);
        let word_ok = rest.strip_prefix("journey").is_some_and(|r| {
            !r.chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
        });
        if !word_ok {
            let end = line_end(src, body).max(body + 1).min(src.len());
            self.diag(
                Severity::Error,
                body..end,
                "missing-header",
                "Expected `journey` to start the diagram.",
            );
            self.leaf(nk::ERROR, body, line_end(src, body));
            return;
        }
        self.j.header = body..body + 7;
        let header_stop = line_end(src, body);
        self.j.header_full = line_start..line_full_end(src, body);
        self.leaf(nk::HEADER, body, body + 7);
        let tail = src.get(body + 7..header_stop).unwrap_or("").trim();
        if !tail.is_empty() && !tail.starts_with("%%") && !tail.starts_with('#') {
            self.diag(
                Severity::Error,
                body + 7..header_stop,
                "header-extra",
                "Put the first statement on its own line after `journey`.",
            );
        }
        let from = self.j.header_full.end;
        let ol = outline(src, from..src.len());
        let mut skip_until = 0;
        for line in &ol.lines {
            if line.line.start < skip_until {
                continue;
            }
            skip_until = line.full.end;
            let start = line.content.start;
            let text = &src[start..line.content.end];
            if text.starts_with('#') {
                continue;
            }
            match classify(text) {
                Class::AccLine => self.acc_line(start, line.content.end),
                Class::AccBlock => skip_until = self.acc_block(start, line.content.end),
                class => {
                    let code = match text.find('#') {
                        Some(i) => text[..i].trim_end(),
                        None => text,
                    };
                    self.statement(class, code, start, line.content.end, line.line.start..line.full.end);
                }
            }
        }
    }

    fn acc_line(&mut self, start: usize, end: usize) {
        self.j.acc.push(self.src[start..end].to_owned());
        self.leaf(nk::ACC, start, end);
    }

    /// An `accDescr { … }` block; returns where the scan resumes.
    fn acc_block(&mut self, start: usize, end: usize) -> usize {
        let src = self.src;
        let brace = start + src[start..end].find('{').unwrap_or(0);
        let Some(close) = src[brace..].find('}') else {
            self.fail(
                start..end,
                "unterminated-acc",
                "This `accDescr {` block has no closing `}`.",
                start,
                end,
            );
            return end;
        };
        let stop = brace + close + 1;
        let eol = line_end(src, stop);
        if !src[stop..eol].trim().is_empty() {
            self.fail(
                stop..eol,
                "unexpected-text",
                "Nothing may follow the `}` that closes an `accDescr` block.",
                start,
                stop,
            );
            return line_full_end(src, stop);
        }
        self.j.acc.push(src[start..stop].replace("\r\n", "\n"));
        self.leaf(nk::ACC, start, stop);
        line_full_end(src, stop)
    }

    fn statement(&mut self, class: Class, code: &str, start: usize, end: usize, line: Span) {
        if let Some(i) = code.find(';') {
            let at = start + i;
            self.fail(
                at..at + 1,
                "unexpected-text",
                "A `;` is not allowed here; put each statement on its own line.",
                start,
                end,
            );
            return;
        }
        let stop = start + code.len();
        let indent = line.start..start;
        match class {
            Class::Title | Class::Section => self.heading(class, code, start, end, line),
            Class::Task => {
                let parts = match task_parts(code, start) {
                    Ok(p) => p,
                    Err((c, m)) => {
                        self.fail(start..end.max(start + 1), c, m, start, end);
                        return;
                    }
                };
                if let Some(ig) = &parts.ignored {
                    self.diag(
                        Severity::Warning,
                        ig.clone(),
                        "ignored-text",
                        "Mermaid ignores everything after the second `:`.",
                    );
                }
                if parts.empty_actor {
                    self.diag(
                        Severity::Warning,
                        parts.actors.clone().unwrap_or(start..stop),
                        "empty-actor",
                        "An empty actor name is dropped.",
                    );
                }
                let actors = parts
                    .actors
                    .as_ref()
                    .map(|s| split_actors(&self.src[s.clone()]))
                    .unwrap_or_default();
                let task = Task {
                    eid: ElementId(0),
                    name: self.src[parts.name.clone()].to_owned(),
                    score: self.src[parts.score.clone()].to_owned(),
                    actors,
                    spans: Spans {
                        indent,
                        full: line,
                        stmt: start..stop,
                        name: parts.name,
                        score: Some(parts.score),
                        actors: parts.actors,
                        actor_spans: parts.actor_spans,
                    },
                };
                self.leaf(nk::TASK, start, stop);
                match self.j.sections.last_mut() {
                    Some(s) => s.tasks.push(task),
                    None => self.j.lead.push(task),
                }
            }
            Class::AccLine | Class::AccBlock => {}
        }
    }

    /// `title …` and `section …`.
    fn heading(&mut self, class: Class, code: &str, start: usize, end: usize, line: Span) {
        let is_title = class == Class::Title;
        let keyword = if is_title { "title" } else { "section" };
        let (text, off) = after_keyword(code, keyword);
        let text_span = start + off..start + off + text.len();
        let stop = start + code.len();
        let (code_id, what) = if is_title {
            ("empty-title", "A title needs text after `title`.")
        } else {
            ("empty-name", "A section needs a name after `section`.")
        };
        if text.is_empty() {
            self.fail(start..stop.max(start + 1), code_id, what, start, end);
            return;
        }
        if !is_title && text.contains(':') {
            self.fail(
                text_span,
                "bad-name",
                "A section name cannot contain `:`.",
                start,
                end,
            );
            return;
        }
        let spans = Spans {
            indent: line.start..start,
            full: line,
            stmt: start..stop,
            name: text_span.clone(),
            ..Spans::default()
        };
        if is_title {
            if let Some(old) = self.j.title.take() {
                self.diag(
                    Severity::Warning,
                    old.spans.stmt,
                    "duplicate-title",
                    "Mermaid uses the last `title`; this one is ignored.",
                );
            }
            self.j.title = Some(Title {
                text: text.to_owned(),
                spans,
            });
            self.leaf(nk::TITLE, start, stop);
        } else {
            self.j.sections.push(Section {
                eid: ElementId(0),
                name: text.to_owned(),
                spans,
                tasks: Vec::new(),
            });
            self.leaf(nk::SECTION, start, stop);
        }
    }
}

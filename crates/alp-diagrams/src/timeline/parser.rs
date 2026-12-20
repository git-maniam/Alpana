//! The Timeline parser: text to [`Timeline`] plus a lossless CST.
//!
//! Mermaid lexes each line on its own and ignores indentation, so the outline of the shared
//! `indent` module is used for its line list only (blank and `%%` lines are skipped). Each line
//! is one statement: `title`, `section`, `accTitle` / `accDescr`, a period with its events, or a
//! continuation (`: event`). A line that does not lex becomes one `ERROR` node covering the line,
//! with a diagnostic.

use super::model::{
    nk, Acc, Event, EventSpans, Period, PeriodSpans, Section, SectionSpans, Timeline, Title,
};
use super::syntax::{
    accessibility, is_comment, is_header_word, keyword_stmt, scan_events, Dir, RawEvent,
};
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::indent::{outline, OutlineLine};
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

/// The end of the line that holds `pos`, without its terminator.
pub(super) fn line_end(src: &str, pos: usize) -> usize {
    let r = src.get(pos..).unwrap_or("");
    match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => pos + i - 1,
        Some(i) => pos + i,
        None => src.len(),
    }
}

/// The end of the line that holds `pos`, with its terminator.
pub(super) fn line_full_end(src: &str, pos: usize) -> usize {
    match src.get(pos..).and_then(|r| r.find('\n')) {
        Some(i) => pos + i + 1,
        None => src.len(),
    }
}

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    t: Timeline,
    diags: Vec<Diagnostic>,
    /// The section that new periods join.
    cur_section: Option<usize>,
    /// The last period, for continuation lines.
    last: Option<(Option<usize>, usize)>,
    /// The last statement was that period or one of its continuation lines.
    last_open: bool,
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
    let mut p = P {
        src,
        b: CstBuilder::new(src),
        t: Timeline::new(),
        diags: Vec::new(),
        cur_section: None,
        last: None,
        last_open: false,
    };
    p.t.disable_multicolor = input
        .config
        .get_scoped(&["disableMulticolor"])
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    p.run(body);
    p.emit_to(src.len());
    p.finish_blocks();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    let mut t = p.t;
    t.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(t)),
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
            } else if is_comment(rest) {
                (
                    TokKind::Comment,
                    rest.find(['\r', '\n']).unwrap_or(rest.len()),
                )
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

    fn error(&mut self, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags
            .push(Diagnostic::new(Severity::Error, span, code, msg));
    }

    /// An `ERROR` node over `start..end` and the diagnostic.
    fn bad(&mut self, start: usize, end: usize, at: Span, code: &'static str, msg: &str) {
        self.error(at, code, msg);
        self.leaf(nk::ERROR, start, end);
        self.last_open = false;
    }

    fn run(&mut self, body: usize) {
        let src = self.src;
        let body = body + src[body..].len() - src[body..].trim_start_matches([' ', '\t']).len();
        let rest = src.get(body..).unwrap_or("");
        let line_start = src[..body].rfind('\n').map_or(0, |i| i + 1);
        if !rest.starts_with("timeline") {
            let end = line_end(src, body).max(body + 1).min(src.len());
            self.error(
                body..end,
                "missing-header",
                "Expected `timeline` to start the diagram.",
            );
            self.leaf(nk::ERROR, body, line_end(src, body));
            return;
        }
        self.t.header = body..body + 8;
        let header_stop = line_end(src, body);
        self.t.header_full = line_start..line_full_end(src, body);
        self.t.last_end = self.t.header_full.end;
        self.leaf(nk::HEADER, body, body + 8);
        let tail = &src[body + 8..header_stop];
        let after_ws = tail.trim_start_matches([' ', '\t']);
        let skipped = tail.len() - after_ws.len();
        let word_end = after_ws
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(after_ws.len());
        let word = &after_ws[..word_end];
        let mut consumed = tail.len() - after_ws.len();
        if skipped > 0 && (word.eq_ignore_ascii_case("LR") || word.eq_ignore_ascii_case("TD")) {
            let at = body + 8 + skipped;
            self.t.direction = Some(if word.eq_ignore_ascii_case("LR") {
                Dir::Lr
            } else {
                Dir::Td
            });
            self.t.dir_span = Some(at..at + word.len());
            consumed += word.len();
        }
        // Mermaid accepts a statement on the header line (`timeline title History`), but a
        // direction-like word that is not LR or TD (`timeline TB`) is an error.
        let extra = tail[consumed..].trim();
        let mut from = self.t.header_full.end;
        if !extra.is_empty() && !extra.starts_with("%%") {
            let first = extra.split_whitespace().next().unwrap_or("");
            if matches!(first, "title" | "section" | "accTitle" | "accDescr") || first.starts_with("acc") {
                self.t.header_inline = true;
                from = body + 8 + consumed;
            } else {
                self.error(
                    body + 8 + consumed..header_stop,
                    "header-extra",
                    "Put statements on their own lines after `timeline` (only `LR` or `TD` may follow it).",
                );
            }
        }
        let ol = outline(src, from..src.len());
        let mut skip_until = 0;
        for line in &ol.lines {
            if line.line.start < skip_until {
                continue;
            }
            skip_until = self.statement(line);
        }
    }

    /// Parse the statement on `line`; returns where the next statement may start.
    fn statement(&mut self, line: &OutlineLine) -> usize {
        let src = self.src;
        let start = line.content.start;
        let stop = line.content.end;
        let full_end = line.full.end;
        let content = &src[start..stop];
        if is_comment(content) {
            return full_end;
        }
        let indent = line.line.start..start;
        if is_header_word(content) {
            self.bad(
                start,
                stop,
                start..stop,
                "reserved-word",
                "`timeline` starts the diagram; a time period cannot begin with it.",
            );
            return full_end;
        }
        if let Some(off) = keyword_stmt(content, "title") {
            let text = content[off.min(content.len())..].trim();
            if text.is_empty() {
                self.bad(
                    start,
                    stop,
                    start..stop,
                    "empty-title",
                    "A title needs text.",
                );
                return full_end;
            }
            let ts = stop - content[off..].trim_start().len();
            let te = ts + text.len();
            self.leaf(nk::TITLE, start, stop);
            self.t.title = Some(Title {
                text: text.to_owned(),
                line: line.line.start..full_end,
                text_span: ts..te,
            });
            self.t.last_end = full_end;
            self.last_open = false;
            return full_end;
        }
        if let Some(block) = accessibility(content) {
            return self.acc(start, stop, full_end, block);
        }
        if let Some(off) = keyword_stmt(content, "section") {
            let name = content[off.min(content.len())..].trim();
            if name.is_empty() || name.contains(':') {
                let msg = if name.is_empty() {
                    "A section needs a name."
                } else {
                    "A section name cannot contain `:`."
                };
                self.bad(start, stop, start..stop, "bad-section", msg);
                return full_end;
            }
            let ns = stop - content[off..].trim_start().len();
            self.leaf(nk::SECTION, start, stop);
            self.t.sections.push(Section {
                eid: ElementId(0),
                name: name.to_owned(),
                periods: Vec::new(),
                spans: SectionSpans {
                    indent,
                    line: line.line.start..full_end,
                    text: ns..ns + name.len(),
                    block: line.line.start..full_end,
                },
            });
            self.cur_section = Some(self.t.sections.len() - 1);
            self.t.last_end = full_end;
            self.last_open = false;
            return full_end;
        }
        self.period_or_cont(line, content)
    }

    fn acc(&mut self, start: usize, stop: usize, full_end: usize, block: bool) -> usize {
        let src = self.src;
        let mut end = stop;
        let mut next = full_end;
        if block {
            let brace = src[start..].find('}').map(|i| start + i);
            match brace {
                Some(i) => {
                    end = line_end(src, i);
                    next = line_full_end(src, i);
                }
                None => {
                    self.bad(
                        start,
                        src.len(),
                        start..stop,
                        "unclosed-acc",
                        "This `accDescr {` block has no closing `}`.",
                    );
                    return src.len();
                }
            }
        }
        self.leaf(nk::ACC, start, end);
        let text = src[start..end].replace("\r\n", "\n");
        self.t.acc.push(Acc {
            text: text.trim_end().to_owned(),
        });
        self.t.last_end = next;
        self.last_open = false;
        next
    }

    /// A period line (`period : event : event`) or a continuation line (`: event`).
    fn period_or_cont(&mut self, line: &OutlineLine, content: &str) -> usize {
        let (start, stop, full_end) = (line.content.start, line.content.end, line.full.end);
        let is_cont = content.starts_with(':');
        let text_end = if is_cont {
            0
        } else {
            content.find(['#', ':']).unwrap_or(content.len())
        };
        let ptext = content[..text_end].trim_end();
        let rest = &content[text_end..];
        let (events, hash) = if rest.starts_with(':') {
            match scan_events(content, text_end) {
                Ok(e) => (e, false),
                Err(e) => {
                    self.bad(
                        start,
                        stop,
                        start + e.at..(start + e.at + 1).min(stop),
                        e.code,
                        e.message,
                    );
                    return full_end;
                }
            }
        } else {
            (Vec::new(), rest.starts_with('#'))
        };
        if is_cont {
            let Some((g, pi)) = self.last else {
                self.bad(
                    start,
                    stop,
                    start..stop,
                    "orphan-event",
                    "An event line needs a time period before it.",
                );
                return full_end;
            };
            self.leaf(nk::CONT, start, stop);
            let open = self.last_open;
            let evs = self.events(&events, start, line.line.start..full_end, start, true);
            if let Some(p) = self.t.periods_mut(g).and_then(|v| v.get_mut(pi)) {
                p.events.extend(evs);
                p.spans.block.end = full_end;
                p.spans.scattered |= !open;
            }
            self.t.last_end = full_end;
            self.last_open = true;
            return full_end;
        }
        let text_start = start;
        self.leaf(nk::PERIOD, start, stop);
        let line_span = line.line.start..full_end;
        let evs = self.events(&events, start, line_span.clone(), start + ptext.len(), false);
        let period = Period {
            eid: ElementId(0),
            text: ptext.to_owned(),
            events: evs,
            spans: PeriodSpans {
                indent: line.line.start..start,
                line: line_span.clone(),
                text: text_start..text_start + ptext.len(),
                block: line_span,
                scattered: false,
                hash_comment: hash,
            },
        };
        let g = self.cur_section;
        if let Some(v) = self.t.periods_mut(g) {
            v.push(period);
            self.last = Some((g, v.len() - 1));
        }
        self.t.last_end = full_end;
        self.last_open = true;
        full_end
    }

    /// The events of one line. `base` is the offset of the line content; `first_prev` is where
    /// what precedes the first event ends.
    fn events(
        &self,
        raw: &[RawEvent],
        base: usize,
        line: Span,
        first_prev: usize,
        cont: bool,
    ) -> Vec<Event> {
        let mut out = Vec::new();
        for (i, r) in raw.iter().enumerate() {
            let prev_end = match i {
                0 => first_prev,
                _ => base + raw[i - 1].text.end,
            };
            out.push(Event {
                eid: ElementId(0),
                text: self.src[base + r.text.start..base + r.text.end].to_owned(),
                spans: EventSpans {
                    colon: base + r.colon,
                    text: base + r.text.start..base + r.text.end,
                    line: line.clone(),
                    prev_end,
                    next_colon: raw.get(i + 1).map(|n| base + n.colon),
                    sole: cont && raw.len() == 1,
                },
            });
        }
        out
    }

    /// Fill in the block span of every section: its line to the end of its last period.
    fn finish_blocks(&mut self) {
        for s in &mut self.t.sections {
            let end = s
                .periods
                .iter()
                .map(|p| p.spans.block.end)
                .max()
                .unwrap_or(0)
                .max(s.spans.line.end);
            s.spans.block = s.spans.line.start..end;
        }
    }
}

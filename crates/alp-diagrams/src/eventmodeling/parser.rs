//! The Event Modeling parser: text to [`EventModeling`] plus a lossless CST.
//!
//! The grammar is Mermaid 12.3's (Langium): whitespace and comments are not significant, so a
//! statement may span lines and several may share one. The parser therefore reads tokens with a
//! cursor, not lines. The two exceptions are the ones in the lexer: inline data (`{ … }`, `"…"`
//! or `'…'`) is greedy up to the last closing delimiter *on its line*, and a `data` block ends
//! at the first line that starts with `}`.
//!
//! The statement loop is iterative and every step consumes at least one byte, so hostile input
//! costs linear time (a block that never closes is searched for once). A statement that does not
//! parse becomes one `ERROR` node covering the rest of its line, kept verbatim, with a diagnostic.
//! Statement parsers for `data`, `note`, `entity` and `gwt` are in [`super::blocks`], the
//! cross-statement checks in [`super::check`].

use super::model::{
    nk, DataRef, EventModeling, Frame, FrameSpans, Inline, Other, Passthrough, RefSite,
};
use super::syntax::{is_entity, is_frame_number, is_name, FrameType, DATA_TYPES, MAX_VALUE};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

/// Parser state. The statement parsers of [`super::blocks`] share it.
pub(super) struct P<'a> {
    pub(super) src: &'a str,
    pub(super) b: CstBuilder,
    pub(super) m: EventModeling,
    pub(super) diags: Vec<Diagnostic>,
    pub(super) passthrough: Vec<Span>,
    /// The cursor.
    pub(super) pos: usize,
    header_seen: bool,
    /// A `data` or `note` block opened at or after this offset has no closing line.
    pub(super) no_close_after: usize,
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
        m: EventModeling::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        pos: body,
        header_seen: false,
        no_close_after: usize::MAX,
    };
    p.run();
    p.emit_to(src.len());
    let mut diags = std::mem::take(&mut p.diags);
    let cst = p.b.finish();
    p.m.assign_ids();
    super::check::check(&p.m, &mut diags);
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

/// The end of the line that contains `pos` (before `\r\n` or `\n`).
pub(super) fn line_end(src: &str, pos: usize) -> usize {
    let r = src.get(pos.min(src.len())..).unwrap_or("");
    let n = match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => i - 1,
        Some(i) => i,
        None => r.len(),
    };
    pos.min(src.len()) + n
}

fn bad(span: Span, code: &'static str, msg: &str) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

impl<'a> P<'a> {
    // ---- CST -----------------------------------------------------------------------------

    /// Tokenise `[b.pos(), to)` generically: blanks, line breaks, comments, strings, words and
    /// punctuation.
    pub(super) fn emit_to(&mut self, to: usize) {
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
            } else if rest.starts_with("%%") || rest.starts_with("//") {
                (
                    TokKind::Comment,
                    rest.find(['\r', '\n']).unwrap_or(rest.len()),
                )
            } else if c == '"' {
                match rest[1..].find('"') {
                    Some(i) => (TokKind::Str, i + 2),
                    None => (TokKind::Punct, 1),
                }
            } else if c.is_ascii_digit() {
                (
                    TokKind::Number,
                    rest.bytes().take_while(u8::is_ascii_digit).count(),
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

    /// A leaf CST node of `kind` covering `start..end`.
    pub(super) fn leaf(&mut self, kind: alp_mermaid_common::cst::NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    // ---- the cursor ----------------------------------------------------------------------

    pub(super) fn rest(&self) -> &'a str {
        self.src.get(self.pos..).unwrap_or("")
    }

    /// Skip whitespace and comments (`%%`, `//`, `/* … */`, and a `%%{ … }%%` directive).
    pub(super) fn skip_trivia(&mut self) {
        loop {
            let r = self.rest();
            let Some(&c) = r.as_bytes().first() else {
                return;
            };
            if matches!(c, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += r.bytes().take_while(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')).count();
            } else if r.starts_with("%%{") {
                match r.find("}%%") {
                    Some(i) => self.pos += i + 3,
                    None => self.pos += r.find(['\r', '\n']).unwrap_or(r.len()),
                }
            } else if r.starts_with("%%") || r.starts_with("//") {
                self.pos += r.find(['\r', '\n']).unwrap_or(r.len());
            } else if let Some(inner) = r.strip_prefix("/*") {
                match inner.find("*/") {
                    Some(i) => self.pos += i + 4,
                    None => {
                        let at = self.pos;
                        self.diags.push(bad(
                            at..at + 2,
                            "unterminated-comment",
                            "This `/*` comment has no closing `*/`.",
                        ));
                        self.pos = self.src.len();
                    }
                }
            } else {
                return;
            }
        }
    }

    /// Skip spaces and tabs only.
    pub(super) fn skip_blanks(&mut self) {
        self.pos += self
            .rest()
            .bytes()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
    }

    /// The maximal `[_a-zA-Z0-9]*` run at the cursor, consumed.
    pub(super) fn take_word(&mut self) -> Span {
        let n = self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        self.pos += n;
        self.pos - n..self.pos
    }

    /// The maximal run of ASCII digits at the cursor, consumed.
    pub(super) fn take_digits(&mut self) -> Span {
        let n = self.rest().bytes().take_while(u8::is_ascii_digit).count();
        self.pos += n;
        self.pos - n..self.pos
    }

    pub(super) fn text(&self, span: &Span) -> &'a str {
        self.src.get(span.clone()).unwrap_or("")
    }

    /// A diagnostic span for an element that may be missing: `at`, or one character at `at`.
    pub(super) fn at(&self, span: Span) -> Span {
        if span.is_empty() {
            let end = (span.start + 1).min(self.src.len());
            let mut end = end.max(span.start);
            while !self.src.is_char_boundary(end) {
                end += 1;
            }
            span.start..end
        } else {
            span
        }
    }

    /// Report `d` and keep `start` to the end of the cursor's line verbatim as an `ERROR` node.
    pub(super) fn fail(&mut self, start: usize, d: Diagnostic) {
        self.diags.push(d);
        let mut end = line_end(self.src, self.pos.max(start));
        if end <= start {
            end = (start + 1).min(self.src.len());
            while !self.src.is_char_boundary(end) {
                end += 1;
            }
        }
        while end > start + 1 && self.src.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        self.verbatim(Other::Error, start, end, None);
        self.pos = end;
    }

    /// An `ERROR` or statement node and a passthrough entry for `start..end`.
    pub(super) fn verbatim(
        &mut self,
        kind: Other,
        start: usize,
        end: usize,
        frame_ref: Option<(String, Span)>,
    ) {
        let node = if kind == Other::Error { nk::ERROR } else { nk::OTHER };
        self.leaf(node, start, end);
        self.passthrough.push(start..end);
        let lines = self.src[start..end]
            .lines()
            .map(|l| l.trim_end().to_owned())
            .collect();
        self.m.other.push(Passthrough {
            kind,
            lines,
            span: start..end,
            frame_ref,
        });
    }

    // ---- the statement loop --------------------------------------------------------------

    fn run(&mut self) {
        loop {
            self.skip_trivia();
            if self.pos >= self.src.len() {
                break;
            }
            let before = self.pos;
            let start = self.pos;
            let word = {
                let n = self
                    .rest()
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                &self.rest()[..n]
            };
            if !self.header_seen {
                self.header(start, word);
            } else {
                match word {
                    "tf" | "timeframe" | "rf" | "resetframe" => self.frame(start),
                    "data" => self.data_stmt(start),
                    "note" => self.note_stmt(start),
                    "entity" => self.entity_stmt(start),
                    "gwt" => self.gwt_stmt(start),
                    "title" | "accTitle" | "accDescr" => {
                        self.pos += word.len();
                        let d = bad(
                            start..start + word.len(),
                            "unsupported-title",
                            "Mermaid 12.3 rejects `title`, `accTitle` and `accDescr` inside an `eventmodeling` body; put the title in the frontmatter.",
                        );
                        self.fail(start, d);
                    }
                    _ => {
                        let at = self.at(start..start + word.len());
                        let d = bad(
                            at,
                            "bad-statement",
                            "Expected `tf`, `timeframe`, `rf`, `resetframe`, `data`, `note`, `entity` or `gwt`.",
                        );
                        self.fail(start, d);
                    }
                }
            }
            if self.pos <= before {
                // Defensive: every statement consumes at least one byte.
                self.pos = (before + 1).min(self.src.len());
                while !self.src.is_char_boundary(self.pos) {
                    self.pos += 1;
                }
            }
        }
    }

    fn header(&mut self, start: usize, word: &str) {
        self.header_seen = true;
        if word == "eventmodeling" {
            self.pos += word.len();
            self.m.header_span = start..self.pos;
            self.leaf(nk::HEADER, start, self.pos);
        } else {
            let d = bad(
                self.at(start..start + word.len()),
                "missing-header",
                "Expected `eventmodeling` to start the diagram.",
            );
            self.fail(start, d);
        }
    }

    // ---- frames --------------------------------------------------------------------------

    /// An entity identifier: names joined by dots, no keyword among them.
    fn entity(&mut self) -> Option<(String, Span)> {
        let start = self.pos;
        let first = self.take_word();
        if first.is_empty() {
            return None;
        }
        let mut end = first.end;
        loop {
            let save = self.pos;
            self.skip_blanks();
            if !self.rest().starts_with('.') {
                self.pos = save;
                break;
            }
            self.pos += 1;
            self.skip_blanks();
            let part = self.take_word();
            if part.is_empty() {
                return None;
            }
            end = part.end;
        }
        let raw = &self.src[start..end];
        let name: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        is_entity(&name).then_some((name, start..end))
    }

    /// `[[name]]` at the cursor, if there is one.
    fn data_ref(&mut self, start: usize) -> Result<Option<DataRef>, ()> {
        let save = self.pos;
        self.skip_trivia();
        if !self.rest().starts_with("[[") {
            self.pos = save;
            return Ok(None);
        }
        let open = self.pos;
        self.pos += 2;
        self.skip_trivia();
        let name = self.take_word();
        if !is_name(self.text(&name)) {
            let d = bad(
                self.at(name.start..name.end),
                "bad-data-ref",
                "A `[[ref]]` names a data block: letters, digits and `_`, not a keyword.",
            );
            self.fail(start, d);
            return Err(());
        }
        self.skip_trivia();
        if !self.rest().starts_with("]]") {
            let d = bad(self.at(self.pos..self.pos), "bad-data-ref", "Expected `]]`.");
            self.fail(start, d);
            return Err(());
        }
        self.pos += 2;
        Ok(Some(DataRef {
            name: self.text(&name).to_owned(),
            span: open..self.pos,
            name_span: name,
        }))
    }

    /// A backtick type, `` `json` ``: its span with the backticks and the word.
    pub(super) fn backtick_type(&mut self, start: usize) -> Result<Option<(Span, String)>, ()> {
        if !self.rest().starts_with('`') {
            return Ok(None);
        }
        let open = self.pos;
        self.pos += 1;
        let w = self.take_word();
        let word = self.text(&w);
        if !DATA_TYPES.contains(&word) || !self.rest().starts_with('`') {
            let d = bad(
                self.at(open..open + 1),
                "bad-data-type",
                "A data type is one of json, jsobj, figma, salt, uri, md, html, text, in backticks.",
            );
            self.fail(start, d);
            return Err(());
        }
        self.pos += 1;
        Ok(Some((open..self.pos, word.to_owned())))
    }

    /// True when a `{` at `pos` opens a block: blanks, then a line break.
    pub(super) fn opens_block(&self, pos: usize) -> bool {
        let r = self.src.get(pos + 1..).unwrap_or("");
        let n = r.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count();
        r[n..].starts_with('\n') || r[n..].starts_with("\r\n")
    }

    /// Inline data at the cursor, if there is some.
    fn inline(&mut self, start: usize) -> Result<Option<Inline>, ()> {
        let save = self.pos;
        self.skip_trivia();
        let first = self.pos;
        let typed = self.backtick_type(start)?;
        if typed.is_some() {
            self.skip_trivia();
        }
        let vstart = self.pos;
        let c = self.rest().as_bytes().first().copied();
        if !matches!(c, Some(b'{' | b'"' | b'\'')) {
            if typed.is_some() {
                let d = bad(self.at(vstart..vstart), "bad-inline", "Expected the data after its type.");
                self.fail(start, d);
                return Err(());
            }
            self.pos = save;
            return Ok(None);
        }
        let c = c.unwrap_or(b'{');
        let eol = line_end(self.src, vstart);
        let close = if c == b'{' { '}' } else { c as char };
        let line = &self.src[vstart + 1..eol];
        let found = if c == b'{' && self.opens_block(vstart) {
            None
        } else {
            line.rfind(close)
        };
        let Some(i) = found.filter(|i| *i < MAX_VALUE) else {
            let msg = if c == b'{' && self.opens_block(vstart) {
                "Inline data stays on the frame's line; a block of several lines is a `data` statement."
            } else {
                "This inline data has no closing delimiter on its line."
            };
            let d = bad(self.at(vstart..vstart + 1), "bad-inline", msg);
            self.fail(start, d);
            return Err(());
        };
        let vend = vstart + 1 + i + 1;
        self.pos = vend;
        Ok(Some(Inline {
            ty: typed.as_ref().map(|t| t.1.clone()),
            value: self.src[vstart..vend].to_owned(),
            span: first..vend,
            ty_span: typed.map(|t| t.0),
            value_span: vstart..vend,
        }))
    }

    /// `->> nn` at the cursor, if there is one.
    fn arrow(&mut self, start: usize) -> Result<Option<RefSite>, ()> {
        let save = self.pos;
        self.skip_trivia();
        if !self.rest().starts_with("->>") {
            self.pos = save;
            return Ok(None);
        }
        let a = self.pos;
        self.pos += 3;
        self.skip_trivia();
        let n = self.take_digits();
        if !is_frame_number(self.text(&n)) {
            let d = bad(
                self.at(n.start..n.end),
                "bad-reference",
                "`->>` is followed by the number of a frame: one to three digits.",
            );
            self.fail(start, d);
            return Err(());
        }
        Ok(Some(RefSite {
            eid: self.m.fresh_eid(),
            number: self.text(&n).to_owned(),
            span: a..n.end,
            num_span: n,
        }))
    }

    fn frame(&mut self, start: usize) {
        let kw = self.take_word();
        self.skip_trivia();
        let number = self.take_digits();
        if !is_frame_number(self.text(&number)) {
            let d = bad(
                self.at(number.start..number.end),
                "bad-frame-number",
                "A frame number is one to three digits (`tf 01 ui CartUI`).",
            );
            return self.fail(start, d);
        }
        self.skip_trivia();
        let tw = self.take_word();
        let Some(ty) = FrameType::parse(self.text(&tw)) else {
            let d = bad(
                self.at(tw.start..tw.end),
                "bad-frame-type",
                "A frame type is ui, pcr (processor), cmd (command), rmo (readmodel) or evt (event).",
            );
            return self.fail(start, d);
        };
        self.skip_trivia();
        let Some((entity, espan)) = self.entity() else {
            let at = self.pos;
            let d = bad(
                self.at(at..at),
                "bad-entity",
                "An entity is a name of letters, digits and `_` (not a keyword), optionally `Namespace.Name`.",
            );
            return self.fail(start, d);
        };
        let mut end = espan.end;
        let mut refs = Vec::new();
        loop {
            match self.arrow(start) {
                Ok(Some(r)) => {
                    end = r.span.end;
                    refs.push(r);
                }
                Ok(None) => break,
                Err(()) => return,
            }
        }
        let data_ref = match self.data_ref(start) {
            Ok(r) => r,
            Err(()) => return,
        };
        if let Some(r) = &data_ref {
            end = r.span.end;
        }
        let inline = match self.inline(start) {
            Ok(i) => i,
            Err(()) => return,
        };
        if let Some(i) = &inline {
            end = i.span.end;
        }
        self.pos = end;
        let kw_text = self.text(&kw).to_owned();
        if self.m.frames.is_empty() {
            self.m.relaxed = kw_text == "timeframe" || kw_text == "resetframe";
        }
        let eid = self.m.fresh_eid();
        self.m.frames.push(Frame {
            eid,
            kw: kw_text,
            number: self.text(&number).to_owned(),
            ty,
            ty_word: self.text(&tw).to_owned(),
            entity,
            refs,
            data_ref,
            inline,
            spans: FrameSpans {
                stmt: start..end,
                kw,
                number,
                ty: tw,
                entity: espan,
            },
        });
        self.leaf(nk::FRAME, start, end);
    }
}

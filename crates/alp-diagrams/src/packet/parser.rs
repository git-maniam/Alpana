//! The Packet parser: text to [`Packet`] plus a lossless CST.
//!
//! The grammar is line oriented (every statement is one line, except an `accDescr { }` block),
//! so the loop walks lines once and every step consumes at least one byte: hostile input costs
//! linear time and there is no recursion. A line that does not scan becomes one `ERROR` node
//! kept verbatim, with a diagnostic. Bits are checked the way the pinned `mmdc` checks them
//! (`not-contiguous`, `bad-range`, `zero-bits`); other syntax errors are `bad-statement`.
//!
//! Mermaid's lexer allows blanks between all tokens of a field (`8 - 15 : "x"`), a `%%` comment
//! after any statement, `title` anywhere (the last one counts), and either quote character.

use super::model::{
    nk, Field, FieldSpans, Notation, Packet, Title, DEFAULT_BITS_PER_ROW, MAX_BITS,
    MAX_BITS_PER_ROW,
};
use super::serialize::decode_label;
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind as CstKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    m: Packet,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
    header_seen: bool,
    /// The bit after the last field read so far.
    next_bit: u64,
    /// A search for `}` failed, so no later `accDescr {` can close.
    no_close: bool,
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
        m: Packet::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        header_seen: false,
        next_bit: 0,
        no_close: false,
    };
    read_config(&mut p.m, input);
    p.emit_to(body);
    p.run(body);
    p.emit_to(src.len());
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.m.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

/// `bitsPerRow`, `showBits` and `bitOrder` from the effective config.
fn read_config(m: &mut Packet, input: &ParseInput<'_>) {
    let cfg = input.config;
    m.bits_per_row = cfg
        .get(&["bitsPerRow"])
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        })
        .filter(|n| n.is_finite() && *n >= 1.0 && *n <= f64::from(MAX_BITS_PER_ROW))
        .map_or(DEFAULT_BITS_PER_ROW, |n| n as u32);
    m.show_bits = cfg.bool_key("showBits").unwrap_or(true);
    m.descending = cfg
        .get(&["bitOrder"])
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == "descending");
}

/// Start, end (before `\r\n` or `\n`) and full end (after the break) of the line at `pos`.
fn line_bounds(src: &str, pos: usize) -> (usize, usize, usize) {
    let rest = &src[pos..];
    match rest.find('\n') {
        Some(i) => {
            let end = if i > 0 && rest.as_bytes()[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            (pos, pos + end, pos + i + 1)
        }
        None => (pos, src.len(), src.len()),
    }
}

fn bad(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

impl P<'_> {
    // ---- CST ---------------------------------------------------------------------------

    /// Tokenise `[b.pos(), to)` generically: blanks, line breaks, comments, strings, numbers,
    /// words and punctuation.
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
                match string_len(rest) {
                    Some(n) => (TokKind::Str, n),
                    None => (TokKind::Punct, 1),
                }
            } else if c.is_ascii_digit() {
                let n = rest.bytes().take_while(u8::is_ascii_digit).count();
                (TokKind::Number, n)
            } else if c.is_alphabetic() || c == '_' {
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
    fn leaf(&mut self, kind: CstKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    /// Keep `start..end` verbatim as an `ERROR` node, after reporting `d`.
    fn error_stmt(&mut self, start: usize, end: usize, d: Diagnostic) {
        self.diags.push(d);
        let mut end = end.max(start + 1).min(self.src.len());
        while end > start + 1 && self.src.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        self.leaf(nk::ERROR, start, end);
        self.passthrough.push(start..end);
    }

    // ---- the statement loop --------------------------------------------------------------

    fn run(&mut self, from: usize) {
        let mut pos = from;
        while pos < self.src.len() {
            let (ls, le, fe) = line_bounds(self.src, pos);
            let line = &self.src[ls..le];
            let st = ls + (line.len() - line.trim_start_matches([' ', '\t', '\r']).len());
            let rest = &self.src[st..le];
            if rest.is_empty() || rest.starts_with("%%") {
                pos = fe;
                continue;
            }
            pos = if self.header_seen {
                self.statement(ls, st, le, fe)
            } else {
                self.header(ls, st, le, fe)
            };
            if pos <= ls {
                pos = fe.max(ls + 1);
            }
        }
    }

    /// Record the end of the last statement line.
    fn note_line(&mut self, le: usize, fe: usize) {
        self.m.last_line_end = le;
        self.m.last_full_end = fe;
    }

    fn header(&mut self, ls: usize, st: usize, le: usize, fe: usize) -> usize {
        self.header_seen = true;
        let rest = &self.src[st..le];
        let word_len = ["packet-beta", "packet"]
            .into_iter()
            .find(|w| rest.starts_with(w))
            .map_or(0, str::len);
        let after = rest.get(word_len..).unwrap_or("");
        let ends = after.is_empty() || after.starts_with([' ', '\t', '\r', '%']);
        if word_len == 0 || !ends {
            let d = bad(
                st..(st + 1).min(self.src.len()),
                "missing-header",
                "Expected `packet` or `packet-beta` to start the diagram.",
            );
            self.error_stmt(st, le, d);
            return fe;
        }
        let span = st..st + word_len;
        self.m.header = self.src[span.clone()].to_owned();
        self.m.header_span = span.clone();
        self.m.header_line_end = le;
        self.m.header_full_end = fe;
        self.note_line(le, fe);
        self.leaf(nk::HEADER, span.start, span.end);
        // `packet title X` is allowed.
        let tail_start = span.end;
        let tail = &self.src[tail_start..le];
        let t = tail.trim_start_matches([' ', '\t', '\r']);
        let t_at = tail_start + (tail.len() - t.len());
        if t.is_empty() || t.starts_with("%%") {
            return fe;
        }
        if is_title(t) {
            self.title(ls, t_at, le, fe, true);
        } else {
            let d = bad(t_at..le, "bad-statement", "Only `title` may follow the header on its line.");
            self.error_stmt(t_at, le, d);
        }
        fe
    }

    fn statement(&mut self, ls: usize, st: usize, le: usize, fe: usize) -> usize {
        let rest = &self.src[st..le];
        if is_title(rest) {
            self.note_line(le, fe);
            return self.title(ls, st, le, fe, false);
        }
        for kw in ["accTitle", "accDescr"] {
            if rest.starts_with(kw) {
                return self.acc(st, kw.len(), le, fe);
            }
        }
        if rest.starts_with(|c: char| c.is_ascii_digit() || c == '+') {
            self.note_line(le, fe);
            self.field(ls, st, le, fe);
            return fe;
        }
        let d = bad(
            st..(st + rest.chars().next().map_or(1, char::len_utf8)),
            "bad-statement",
            "Expected a field such as `0-7: \"Name\"` or `+8: \"Name\"`, or `title`.",
        );
        self.error_stmt(st, le, d);
        fe
    }

    // ---- title and accessibility ----------------------------------------------------------

    fn title(&mut self, ls: usize, st: usize, le: usize, fe: usize, inline: bool) -> usize {
        let line = &self.src[st..le];
        let body = &line[5..];
        let cut = body.find("%%").unwrap_or(body.len());
        let region = &body[..cut];
        let text = region.trim();
        let lead = region.len() - region.trim_start().len();
        let text_start = st + 5 + lead;
        let text_span = if text.is_empty() {
            st + 5..st + 5
        } else {
            text_start..text_start + text.len()
        };
        let stmt = st..text_span.end;
        self.leaf(nk::TITLE, stmt.start, stmt.end);
        self.m.title = Some(Title {
            text: text.to_owned(),
            stmt,
            text_span,
            inline,
            line_start: ls,
            full_end: fe,
        });
        fe
    }

    fn acc(&mut self, st: usize, kw_len: usize, le: usize, fe: usize) -> usize {
        let after = &self.src[st + kw_len..le];
        let t = after.trim_start_matches([' ', '\t']);
        let ok_colon = t.starts_with(':');
        let is_block = &self.src[st..st + kw_len] == "accDescr" && t.starts_with('{');
        if !ok_colon && !is_block {
            let d = bad(
                st..st + kw_len,
                "bad-statement",
                "Expected `:` after the accessibility keyword.",
            );
            self.error_stmt(st, le, d);
            return fe;
        }
        let mut end = le;
        let mut next = fe;
        if is_block {
            let open = st + kw_len + (after.len() - t.len());
            let found = if self.no_close {
                None
            } else {
                self.src[open..].find('}').map(|i| open + i)
            };
            let Some(close) = found else {
                self.no_close = true;
                let d = bad(st..le, "bad-statement", "This `accDescr` block has no closing `}`.");
                self.error_stmt(st, le, d);
                return fe;
            };
            let (_, cle, cfe) = line_bounds(self.src, self.src[..close].rfind('\n').map_or(0, |i| i + 1));
            end = (close + 1).min(cle);
            next = cfe;
            self.note_line(cle, cfe);
        } else {
            self.note_line(le, fe);
        }
        let text = self.src[st..end].trim_end().to_owned();
        self.leaf(nk::ACC, st, st + text.len());
        self.m.acc.push(text);
        next
    }

    // ---- fields ---------------------------------------------------------------------------

    fn field(&mut self, ls: usize, st: usize, le: usize, fe: usize) {
        let line = &self.src[..le];
        match scan_field(line, st) {
            Err((span, code, msg)) => {
                let d = bad(span, code, msg);
                self.error_stmt(st, le, d);
            }
            Ok(f) => self.add_field(ls, le, fe, f),
        }
    }

    fn add_field(&mut self, ls: usize, le: usize, fe: usize, f: Scanned) {
        let lbl_inner = &self.src[f.label.start + 1..f.label.end - 1];
        let label = decode_label(lbl_inner);
        let (mut start, mut width) = (self.next_bit, 1u64);
        match f.bits {
            Bits::Single(n) => start = n,
            Bits::Range(a, b) => {
                start = a;
                if b < a {
                    let d = bad(
                        f.spec.clone(),
                        "bad-range",
                        format!("Packet block {a} - {b} is invalid. End must not be before start."),
                    );
                    self.diags.push(d);
                } else {
                    width = b - a + 1;
                }
            }
            Bits::Plus(n) => {
                width = n;
                if n == 0 {
                    let d = bad(
                        f.spec.clone(),
                        "zero-bits",
                        "A field cannot have zero bits.",
                    );
                    self.diags.push(d);
                    width = 1;
                }
            }
        }
        let reversed = matches!(f.bits, Bits::Range(a, b) if b < a);
        if !matches!(f.bits, Bits::Plus(_)) && !reversed && start != self.next_bit {
            let end = start + width - 1;
            let d = bad(
                f.spec.clone(),
                "not-contiguous",
                format!(
                    "Packet block {start} - {end} is not contiguous. It should start from {}.",
                    self.next_bit
                ),
            );
            self.diags.push(d);
        }
        if start + width > u64::from(MAX_BITS) {
            let d = bad(
                f.spec.clone(),
                "bit-too-large",
                "A packet has at most 65,536 bits.",
            );
            self.diags.push(d);
            width = 1;
            start = start.min(u64::from(MAX_BITS) - 1);
        }
        self.next_bit = start + width;
        let notation = match f.bits {
            Bits::Single(_) => Notation::Single,
            Bits::Range(..) => Notation::Range,
            Bits::Plus(_) => Notation::Plus,
        };
        let stmt = f.spec.start..f.label.end;
        self.leaf(nk::FIELD, stmt.start, stmt.end);
        self.m.fields.push(Field {
            eid: alp_core::ElementId(0),
            label,
            notation,
            start: start as u32,
            width: width as u32,
            spans: FieldSpans {
                line_start: ls,
                line_end: le,
                full_end: fe,
                stmt,
                spec: f.spec,
                label: f.label,
            },
        });
    }
}

/// True when `t` starts with the `title` statement.
fn is_title(t: &str) -> bool {
    t.strip_prefix("title")
        .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t', '\r', '%']))
}

/// The length of the string literal at the start of `s` (quotes included), if it closes on the
/// same line.
fn string_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let q = *b.first()?;
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            c if c == q => return Some(i + 1),
            b'\n' | b'\r' => return None,
            _ => {}
        }
        i += 1;
    }
    None
}

/// The bits of a field as written.
#[derive(Debug, Clone, Copy)]
enum Bits {
    Single(u64),
    Range(u64, u64),
    Plus(u64),
}

/// A scanned field line.
struct Scanned {
    bits: Bits,
    spec: Span,
    label: Span,
}

type ScanError = (Span, &'static str, String);

fn skip_blanks(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r') {
        i += 1;
    }
    i
}

/// An integer: `0` or a non-zero digit followed by digits. Returns the value and the end.
fn int_at(line: &str, i: usize) -> Result<(u64, usize), ScanError> {
    let b = line.as_bytes();
    let digits = b[i.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return Err((
            i..(i + 1).min(line.len()).max(i),
            "bad-statement",
            "Expected a bit number.".to_owned(),
        ));
    }
    if digits > 1 && b[i] == b'0' {
        return Err((
            i..i + digits,
            "bad-statement",
            "A bit number has no leading zeros.".to_owned(),
        ));
    }
    if digits > 9 {
        return Err((
            i..i + digits,
            "bit-too-large",
            "A packet has at most 65,536 bits.".to_owned(),
        ));
    }
    let n = line[i..i + digits].parse::<u64>().unwrap_or(u64::MAX);
    Ok((n, i + digits))
}

/// Scan a field line from `st` (its first non-blank byte) to its end; `line` ends at the line's
/// text.
fn scan_field(line: &str, st: usize) -> Result<Scanned, ScanError> {
    let b = line.as_bytes();
    let mut i = st;
    let plus = b.get(i) == Some(&b'+');
    if plus {
        i = skip_blanks(b, i + 1);
    }
    let (first, mut j) = int_at(line, i)?;
    let mut bits = if plus { Bits::Plus(first) } else { Bits::Single(first) };
    if !plus {
        let k = skip_blanks(b, j);
        if b.get(k) == Some(&b'-') {
            let m = skip_blanks(b, k + 1);
            let (second, e) = int_at(line, m)?;
            bits = Bits::Range(first, second);
            j = e;
        }
    }
    let spec = st..j;
    let mut k = skip_blanks(b, j);
    if b.get(k) != Some(&b':') {
        return Err((
            k..(k + 1).min(line.len()).max(k),
            "bad-statement",
            "Expected `:` after the bits.".to_owned(),
        ));
    }
    k = skip_blanks(b, k + 1);
    if !matches!(b.get(k), Some(b'"' | b'\'')) {
        return Err((
            k..(k + 1).min(line.len()).max(k),
            "bad-statement",
            "Expected the field name in quotes.".to_owned(),
        ));
    }
    let Some(n) = string_len(&line[k..]) else {
        return Err((k..k + 1, "unterminated-string", "This string has no closing quote.".to_owned()));
    };
    let label = k..k + n;
    let tail = skip_blanks(b, label.end);
    if tail < line.len() && !line[tail..].starts_with("%%") {
        return Err((
            tail..line.len(),
            "bad-statement",
            "Only a `%%` comment may follow a field.".to_owned(),
        ));
    }
    Ok(Scanned { bits, spec, label })
}

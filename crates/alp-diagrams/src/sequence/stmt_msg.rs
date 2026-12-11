//! Statement grammar, part two: messages, notes, `autonumber` and the verbatim statements.

use super::model::{Act, ItemKind, Message, MsgSpans, Note, NoteSpans, Place, Raw};
use super::parser::P;
use super::stmt::span_of;
use super::syntax::{find_arrow, is_auto_number, keyword_of, text_end};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;

type Out = Result<(ItemKind, usize), Diagnostic>;

fn bad(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    P::err(span, code, msg)
}

impl P<'_> {
    /// `A->>B: text`, with `+`/`-` after the arrow and `()` central connections.
    pub(super) fn message(&mut self, start: usize, end: usize) -> Out {
        let line = &self.src[start..end];
        let Some(colon) = line.find(':') else {
            return Err(bad(
                start..end,
                "bad-message",
                "A message needs `:` and its text after the receiver (`A->>B: text`).",
            ));
        };
        let head = &line[..colon];
        let Some((apos, arrow)) = find_arrow(head) else {
            return Err(bad(
                start..end,
                "bad-message",
                "Expected an arrow such as `->>` between two participants.",
            ));
        };
        let from_full = head[..apos].trim();
        let (from_txt, from_c) = match from_full.strip_suffix("()") {
            Some(f) => (f.trim_end(), true),
            None => (from_full, false),
        };
        let mut after = &head[apos + arrow.token.len()..];
        let arrow_span = start + apos..start + apos + arrow.token.len();
        let mut act = Act::None;
        let mut act_span = None;
        if let Some(c) = after.chars().next().filter(|c| matches!(c, '+' | '-')) {
            act = if c == '+' { Act::Plus } else { Act::Minus };
            let o = span_of(start, line, after).start;
            act_span = Some(o..o + 1);
            after = &after[1..];
        }
        let after = after.trim_start();
        let (to_txt, to_c) = match after.strip_prefix("()") {
            Some(t) => (t.trim(), true),
            None => (after.trim(), false),
        };
        if from_txt.is_empty() || to_txt.is_empty() {
            return Err(bad(start..end, "bad-message", "A message needs a sender and a receiver."));
        }
        if keyword_of(to_txt).is_some() {
            return Err(bad(
                start..end,
                "bad-message",
                format!("`{to_txt}` is a Mermaid keyword and cannot be a participant id here."),
            ));
        }
        if act != Act::None && (from_c || to_c) {
            return Err(bad(
                start..end,
                "bad-message",
                "`+` and `-` cannot be combined with a `()` central connection.",
            ));
        }
        let from_span = span_of(start, line, from_txt);
        let to_span = span_of(start, line, to_txt);
        let from_c_span = from_c.then(|| from_span.end..start + apos);
        let to_c_span = to_c.then(|| {
            let o = span_of(start, line, after).start;
            o..o + 2
        });
        // The text runs to a comment or the end of the statement.
        let t_from = start + colon + 1;
        let t_to = text_end(self.src, t_from, end).max(t_from);
        let raw = &self.src[t_from..t_to];
        let text = raw.trim();
        let (text_span, stmt_end) = if text.is_empty() {
            (t_from..t_from, start + colon + 1)
        } else {
            let s = span_of(t_from, raw, text);
            (s.clone(), s.end)
        };
        let from = self.mention(from_txt, from_span.clone());
        let to = self.mention(to_txt, to_span.clone());
        self.check_message(from, to, start..stmt_end, act);
        let sp = MsgSpans {
            from: from_span,
            from_c: from_c_span.filter(|s| s.end > s.start),
            arrow: arrow_span,
            act: act_span,
            to_c: to_c_span,
            to: to_span,
            colon: start + colon,
            text: text_span,
        };
        let m = Message {
            from,
            to,
            arrow,
            act,
            from_c,
            to_c,
            text: text.to_owned(),
            sp,
        };
        Ok((ItemKind::Message(m), stmt_end))
    }

    /// Semantic rules of a message: what `create` and `destroy` wait for, activation counts.
    fn check_message(&mut self, from: usize, to: usize, span: Span, act: Act) {
        if let Some((c, _)) = self.pending_create.take() {
            if c != to {
                let name = self.m.participants[c].id.clone();
                self.diags.push(bad(
                    span.clone(),
                    "bad-create",
                    format!("The message after `create` must be sent to the new participant `{name}`."),
                ));
            }
        }
        if let Some((d, _)) = self.pending_destroy.take() {
            if d != from && d != to {
                let name = self.m.participants[d].id.clone();
                self.diags.push(bad(
                    span.clone(),
                    "bad-destroy",
                    format!("The message after `destroy` must involve `{name}`."),
                ));
            }
        }
        match act {
            Act::Plus => self.acts[to] += 1,
            Act::Minus => {
                if self.acts[from] > 0 {
                    self.acts[from] -= 1;
                } else {
                    let name = self.m.participants[from].id.clone();
                    self.warn(
                        span,
                        "inactive-participant",
                        format!("`{name}` is not active here; Mermaid refuses to draw this."),
                    );
                }
            }
            Act::None => {}
        }
    }

    /// `Note left of A: text`, `Note over A,B: text`.
    pub(super) fn note(&mut self, start: usize, end: usize) -> Out {
        let line = &self.src[start..end];
        let after_kw = line["note".len()..].trim_start();
        let lower = after_kw.to_ascii_lowercase();
        let (place, words) = if lower.starts_with("left of") {
            (Place::Left, "left of")
        } else if lower.starts_with("right of") {
            (Place::Right, "right of")
        } else if lower.starts_with("over") {
            (Place::Over, "over")
        } else {
            return Err(bad(
                start..end,
                "bad-note",
                "Expected `left of`, `right of` or `over` after `Note`.",
            ));
        };
        let place_span = span_of(start, line, &after_kw[..words.len()]);
        let rest = &after_kw[words.len()..];
        if rest.starts_with(super::syntax::is_word_char) {
            return Err(bad(
                start..end,
                "bad-note",
                "Expected `left of`, `right of` or `over` after `Note`.",
            ));
        }
        let Some(colon) = rest.find(':') else {
            return Err(bad(start..end, "bad-note", "A note needs `:` and its text."));
        };
        let ids: Vec<&str> = rest[..colon].split(',').map(str::trim).collect();
        let max = if place == Place::Over { 2 } else { 1 };
        if ids.is_empty() || ids.len() > max || ids.iter().any(|i| i.is_empty()) {
            return Err(bad(
                start..end,
                "bad-note",
                "A note is attached to one participant (`over` takes one or two).",
            ));
        }
        let spans: Vec<Span> = ids.iter().map(|i| span_of(start, line, i)).collect();
        let t_from = span_of(start, line, rest).start + colon + 1;
        let t_to = text_end(self.src, t_from, end).max(t_from);
        let raw = &self.src[t_from..t_to];
        let text = raw.trim();
        let (text_span, stmt_end) = if text.is_empty() {
            (t_from..t_from, t_from)
        } else {
            let s = span_of(t_from, raw, text);
            (s.clone(), s.end)
        };
        let p1 = self.mention(ids[0], spans[0].clone());
        let p2 = ids.get(1).map(|id| self.mention(id, spans[1].clone()));
        let n = Note {
            place,
            p1,
            p2,
            text: text.to_owned(),
            sp: NoteSpans {
                place: place_span,
                id1: spans[0].clone(),
                id2: spans.get(1).cloned(),
                colon: t_from - 1,
                text: text_span,
            },
        };
        Ok((ItemKind::Note(n), stmt_end))
    }

    /// `autonumber`, `autonumber off`, `autonumber 10`, `autonumber 10 5`.
    pub(super) fn autonumber(&mut self, start: usize, end: usize) -> Out {
        let kw_end = start + "autonumber".len();
        let rest = &self.src[kw_end..end];
        let (args_text, comment) = match rest.find("%%") {
            Some(i) => (&rest[..i], true),
            None => (rest, false),
        };
        let args: Vec<String> = args_text.split_whitespace().map(str::to_owned).collect();
        let ok = match args.as_slice() {
            [] => true,
            [a] => a.eq_ignore_ascii_case("off") || is_auto_number(a),
            [a, b] => is_auto_number(a) && is_auto_number(b),
            _ => false,
        };
        if !ok {
            return Err(bad(
                start..end,
                "bad-autonumber",
                "Expected `autonumber`, `autonumber off`, `autonumber <start>` or `autonumber <start> <step>` (numbers with up to two decimals).",
            ));
        }
        let stmt_end = if comment {
            self.trim_end(start, kw_end + args_text.len())
        } else {
            end
        };
        let args = args.into_iter().map(|a| if a.eq_ignore_ascii_case("off") { "off".to_owned() } else { a }).collect();
        Ok((ItemKind::Autonumber(args), stmt_end))
    }

    /// Statements kept as written: `title`, `accTitle`, `accDescr`, `link`, `links`,
    /// `properties` and `details`.
    pub(super) fn raw(&mut self, start: usize, end: usize, kw: &'static str) -> Out {
        let kw_end = start + kw.len();
        let mut mention = None;
        let mut stmt_end = end;
        match kw {
            "title" => {
                let rest = self.src[kw_end..end].trim_start_matches([':', ' ', '\t']);
                if rest.trim().is_empty() {
                    return Err(bad(start..end, "bad-statement", "`title` needs a text."));
                }
                stmt_end = text_end(self.src, kw_end, end).max(kw_end);
                stmt_end = self.trim_end(start, stmt_end);
            }
            "acctitle" => {
                if !self.src[kw_end..end].trim_start().starts_with(':') {
                    return Err(bad(start..end, "bad-statement", "Expected `accTitle: text`."));
                }
            }
            "accdescr" => {
                let rest = self.src[kw_end..].trim_start();
                if rest.starts_with('{') {
                    let open = span_of(0, self.src, rest).start;
                    let Some(close) = self.src[open..].find('}') else {
                        return Err(bad(start..end, "unterminated-block", "`accDescr {` has no closing `}`."));
                    };
                    stmt_end = open + close + 1;
                } else if !rest.starts_with(':') {
                    return Err(bad(start..end, "bad-statement", "Expected `accDescr: text` or `accDescr { … }`."));
                }
            }
            _ => {
                // link, links, properties, details: `<kw> <participant>: <rest>`.
                let rest = &self.src[kw_end..end];
                let Some(colon) = rest.find(':') else {
                    return Err(bad(start..end, "bad-statement", format!("Expected `{kw} <participant>: …`.")));
                };
                let id = rest[..colon].trim();
                if id.is_empty() {
                    return Err(bad(start..end, "bad-statement", format!("Expected a participant after `{kw}`.")));
                }
                let span = span_of(kw_end, rest, id);
                mention = Some(self.mention(id, span));
            }
        }
        let lines = self.src[start..stmt_end]
            .lines()
            .map(|l| l.trim().to_owned())
            .collect();
        Ok((ItemKind::Raw(Raw { kw, lines, mention }), stmt_end))
    }
}

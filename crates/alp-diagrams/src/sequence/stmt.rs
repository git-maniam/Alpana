//! Statement grammar of the Sequence parser, one function per statement kind. Each returns the
//! item and the end of the statement text, or a diagnostic that turns the line into an `ERROR`
//! node.

use super::model::{Branch, BoxDecl, Decl, DeclSpans, Frag, ItemKind};
use super::parser::{Frame, P};
use super::syntax::{branch_word, keyword_of, split_box_text, statement_end, text_end, FRAGMENTS};
use alp_core::ElementId;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::meta::parse_meta;
use alp_mermaid_common::scan::MAX_DEPTH;
use alp_mermaid_common::Diagnostic;

/// A parsed statement: the item and where its text ends.
type Out = Result<(ItemKind, usize), Diagnostic>;

fn bad(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    P::err(span, code, msg)
}

/// The span of `part` inside `whole`, which starts at byte `base` (both are the same string:
/// `part` must be a sub-slice of `whole`).
pub(super) fn span_of(base: usize, whole: &str, part: &str) -> Span {
    let off = (part.as_ptr() as usize).saturating_sub(whole.as_ptr() as usize);
    base + off..base + off + part.len()
}

fn skip_blanks(s: &str, mut i: usize) -> usize {
    let b = s.as_bytes();
    while i < b.len() && matches!(b[i], b' ' | b'\t') {
        i += 1;
    }
    i
}

/// True when `s` is the word `word` (ignoring case) at its start, followed by a blank or the end.
fn starts_word(s: &str, word: &str) -> bool {
    s.len() >= word.len()
        && s.is_char_boundary(word.len())
        && s[..word.len()].eq_ignore_ascii_case(word)
        && s[word.len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
}

impl P<'_> {
    pub(super) fn stmt(&mut self, start: usize) -> usize {
        let se = statement_end(self.src, start);
        let end = self.trim_end(start, se);
        let line = &self.src[start..end];
        let kw = keyword_of(line);
        if matches!(self.stack.last(), Some(Frame::Box { .. }))
            && !matches!(kw, Some("participant" | "actor" | "end"))
        {
            let d = bad(
                start..end,
                "bad-box-content",
                "Only `participant` and `actor` lines belong inside a `box`.",
            );
            return self.error_stmt(start, end, d);
        }
        let r = match kw {
            Some("participant" | "actor") => self.decl(start, end, None, start),
            Some("create") => self.create(start, end),
            Some("destroy") => self.destroy(start, end),
            Some("box") => self.box_open(start, end),
            Some(k) if FRAGMENTS.contains(&k) => self.frag_open(start, end, k),
            Some(k @ ("else" | "and" | "option")) => self.branch(start, end, k),
            Some("end") => self.end(start, end),
            Some("note") => self.note(start, end),
            Some("activate") => self.activation(start, end, true),
            Some("deactivate") => self.activation(start, end, false),
            Some("autonumber") => self.autonumber(start, end),
            Some(k) => self.raw(start, end, k),
            None => self.message(start, end),
        };
        match r {
            Ok((kind, e)) => self.push_item(kind, start, e),
            Err(d) => {
                let end = if kw == Some("accdescr") { end.max(d.span.end) } else { end };
                self.error_stmt(start, end, d)
            }
        }
    }

    /// The participant named `id`, created on first mention.
    pub(super) fn mention(&mut self, id: &str, span: Span) -> usize {
        match self.m.find(id) {
            Some(p) => p,
            None => {
                let p = self.m.add_participant(id, span);
                self.acts.push(0);
                p
            }
        }
    }

    // ---- participants --------------------------------------------------------------------

    fn create(&mut self, start: usize, end: usize) -> Out {
        let create = start..start + "create".len();
        let at = skip_blanks(self.src, create.end);
        let rest = &self.src[at.min(end)..end];
        match keyword_of(rest) {
            Some("participant" | "actor") => self.decl(start, end, Some(create), at),
            _ => Err(bad(
                start..end,
                "bad-statement",
                "Expected `participant` or `actor` after `create`.",
            )),
        }
    }

    /// `participant`/`actor` (also after `create`). `kw_start` is where that keyword is.
    fn decl(&mut self, start: usize, end: usize, create: Option<Span>, kw_start: usize) -> Out {
        let lower = self.src[kw_start..end].to_ascii_lowercase();
        let (actor, kw_len) = if lower.starts_with("participant") {
            (false, "participant".len())
        } else {
            (true, "actor".len())
        };
        let kw = kw_start..kw_start + kw_len;
        let at = skip_blanks(self.src, kw.end);
        if at >= end {
            return Err(bad(start..end, "bad-statement", "Expected a participant id."));
        }
        let rest = &self.src[at..end];
        let (id_text, meta, alias_text): (&str, Option<Span>, Option<&str>);
        let mut json_alias: Option<String> = None;
        let mut ptype: Option<String> = None;
        if let Some(i) = rest.find("@{") {
            id_text = rest[..i].trim_end();
            let m = parse_meta(&self.src[..end], at + i).map_err(|e| {
                bad(at + i..end, "bad-metadata", format!("The participant's `@{{ }}` block is invalid: {}.", e.message()))
            })?;
            ptype = m.get("type").map(str::to_owned);
            json_alias = m.get("alias").map(str::to_owned);
            let after = self.src[m.span.end..end].trim();
            alias_text = if after.is_empty() {
                None
            } else if starts_word(after, "as") || after.eq_ignore_ascii_case("as") {
                Some(after[2..].trim())
            } else {
                return Err(bad(
                    m.span.end..end,
                    "bad-statement",
                    "Expected `as` and an alias after the participant's `@{ }` block.",
                ));
            };
            meta = Some(m.span);
        } else {
            let first_len = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let r2 = rest[first_len..].trim_start();
            if !r2.is_empty() && (starts_word(r2, "as") || r2.eq_ignore_ascii_case("as")) {
                id_text = &rest[..first_len];
                alias_text = Some(r2[2..].trim());
            } else {
                id_text = rest;
                alias_text = None;
            }
            meta = None;
        }
        if id_text.is_empty() {
            return Err(bad(start..end, "bad-statement", "Expected a participant id."));
        }
        let id_span = span_of(at, rest, id_text);
        let alias_span = alias_text.map(|a| span_of(at, rest, a));
        let mut alias = alias_text.map(str::to_owned).or(json_alias);
        if alias.as_deref() == Some("") {
            alias = None;
            self.warn(start..end, "empty-alias", "The alias after `as` is empty, so the id is shown.");
        }
        let exists = self.m.find(id_text).is_some();
        if create.is_some() && exists {
            return Err(bad(
                id_span,
                "duplicate-participant",
                format!("`{id_text}` already exists: a created participant needs a new id (use `as` for a different label)."),
            ));
        }
        let p = self.mention(id_text, id_span.clone());
        {
            let part = &mut self.m.participants[p];
            part.actor = actor;
            if ptype.is_some() {
                part.ptype = ptype;
            }
            if alias.is_some() {
                part.alias = alias;
            }
        }
        if let Some(c) = &create {
            self.pending_create = Some((p, c.start..end));
        }
        let sp = DeclSpans { create, kw, id: id_span, meta, alias: alias_span.filter(|s| !s.is_empty()) };
        let d = Decl { p, sp };
        let kind = if d.sp.create.is_some() { ItemKind::Create(d) } else { ItemKind::Decl(d) };
        Ok((kind, end))
    }

    fn destroy(&mut self, start: usize, end: usize) -> Out {
        let at = skip_blanks(self.src, start + "destroy".len());
        let id = self.src[at.min(end)..end].trim();
        if id.is_empty() {
            return Err(bad(start..end, "bad-statement", "Expected a participant id after `destroy`."));
        }
        let span = span_of(start, &self.src[start..end], id);
        let p = self.mention(id, span.clone());
        self.pending_destroy = Some((p, start..end));
        Ok((ItemKind::Destroy { p, id: span }, end))
    }

    fn activation(&mut self, start: usize, end: usize, on: bool) -> Out {
        let kw_len = if on { "activate".len() } else { "deactivate".len() };
        let at = skip_blanks(self.src, start + kw_len);
        let id = self.src[at.min(end)..end].trim();
        let span = span_of(start, &self.src[start..end], id);
        let Some(p) = self.m.find(id).filter(|_| !id.is_empty()) else {
            return Err(bad(
                span,
                "unknown-participant",
                format!("`{id}` is not a participant yet: mention or declare it before it is (de)activated."),
            ));
        };
        if on {
            self.acts[p] += 1;
        } else if self.acts[p] > 0 {
            self.acts[p] -= 1;
        } else {
            self.warn(span.clone(), "inactive-participant", format!("`{id}` is not active here; Mermaid refuses to draw this."));
        }
        let kind = if on { ItemKind::Activate { p, id: span } } else { ItemKind::Deactivate { p, id: span } };
        Ok((kind, end))
    }

    // ---- boxes and fragments -----------------------------------------------------------------

    /// The text after a keyword up to a comment: its span, trimmed (empty at the keyword's end if
    /// there is none).
    fn tail(&self, kw_end: usize, end: usize) -> (Span, usize) {
        let from = skip_blanks(self.src, kw_end).min(end);
        let to = text_end(self.src, from, end).max(from);
        let t = self.src[from..to].trim_end();
        if t.is_empty() {
            (kw_end..kw_end, kw_end)
        } else {
            (from..from + t.len(), from + t.len())
        }
    }

    fn box_open(&mut self, start: usize, end: usize) -> Out {
        if !self.stack.is_empty() {
            return Err(bad(start..end, "bad-box", "A `box` cannot be inside another box or a fragment."));
        }
        let (text, stmt_end) = self.tail(start + "box".len(), end);
        let (color, label) = split_box_text(&self.src[text.clone()]);
        let b = self.m.boxes.len();
        self.m.boxes.push(BoxDecl {
            eid: ElementId(0),
            color: color.map(str::to_owned),
            label: label.to_owned(),
            text,
        });
        self.stack.push(Frame::Box { kw: start..start + "box".len() });
        Ok((ItemKind::BoxOpen(b), stmt_end))
    }

    fn frag_open(&mut self, start: usize, end: usize, kind: &'static str) -> Out {
        if self.stack.len() >= MAX_DEPTH {
            return Err(bad(start..end, "too-deep", "Fragments are nested too deeply."));
        }
        let kw = start..start + kind.len();
        let (label_span, stmt_end) = self.tail(kw.end, end);
        let label = self.src[label_span.clone()].to_owned();
        self.stack.push(Frame::Frag { kind, kw: kw.clone() });
        Ok((ItemKind::Open(Frag { kind, label, kw, label_span }), stmt_end))
    }

    fn branch(&mut self, start: usize, end: usize, word: &'static str) -> Out {
        let open = match self.stack.last() {
            Some(Frame::Frag { kind, .. }) => Some(*kind),
            _ => None,
        };
        if open.and_then(branch_word) != Some(word) {
            let msg = match word {
                "else" => "`else` only belongs inside `alt`.",
                "and" => "`and` only belongs inside `par`.",
                _ => "`option` only belongs inside `critical`.",
            };
            return Err(bad(start..end, "bad-branch", msg));
        }
        let kw = start..start + word.len();
        let (label_span, stmt_end) = self.tail(kw.end, end);
        let label = self.src[label_span.clone()].to_owned();
        Ok((ItemKind::Branch(Branch { word, label, kw, label_span }), stmt_end))
    }

    fn end(&mut self, start: usize, end: usize) -> Out {
        let kw_end = start + "end".len();
        let rest = self.src[kw_end..end].trim();
        if !rest.is_empty() && !rest.starts_with("%%") {
            return Err(bad(start..end, "bad-statement", "Nothing may follow `end` on its line."));
        }
        match self.stack.pop() {
            Some(Frame::Frag { .. }) => Ok((ItemKind::Close, kw_end)),
            Some(Frame::Box { .. }) => Ok((ItemKind::BoxClose, kw_end)),
            None => Err(bad(start..end, "unexpected-end", "This `end` closes nothing.")),
        }
    }
}

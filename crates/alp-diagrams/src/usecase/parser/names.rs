//! Parsing below the statement level: strings and labels, entity names, `@{ ... }` metadata,
//! stereotypes, `:::` classes and relationship operators.

use super::super::doc::RESERVED;
use super::super::model::{Arrow, Label, RelKind};
use super::super::serialize::derive_id;
use super::draft::{Meta, MetaProp, MetaVal, Name, Tail};
use super::{perr, PErr, Parser};
use alp_mermaid_common::diag::Span;

type R<T> = Result<T, PErr>;

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Characters an unquoted label may not hold: delimiters and quotes.
fn bare_ok(text: &str) -> bool {
    !text.is_empty()
        && !text.contains(['(', ')', '[', ']', '{', '}', '"', '\'', '\n', '\r'])
        && !["--", ":::", "<<", ">>", "@{"].iter().any(|s| text.contains(s))
}

/// What closes a labelled operator.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Closer {
    /// `-->` or `--->`.
    Forward,
    /// `--` or `---`.
    Line,
    /// `--o`.
    Circle,
    /// `--x`.
    Cross,
}

pub(super) struct ArrowTok {
    pub kind: RelKind,
    pub arrow: Arrow,
    pub label: Option<Label>,
    pub minlen: u32,
}

impl<'a> Parser<'a> {
    /// An ASCII word (`\w+`) at the cursor.
    pub(super) fn word(&mut self) -> Option<Span> {
        self.sc.ident(is_word)
    }

    pub(super) fn text(&self, s: &Span) -> &'a str {
        self.src.get(s.clone()).unwrap_or("")
    }

    /// A string at the cursor: markdown, double-quoted or single-quoted. `Ok(None)` when the
    /// cursor is not at a quote.
    pub(super) fn string_lit(&mut self) -> R<Option<(Label, Span)>> {
        let at = self.sc.pos();
        let rest = self.sc.rest();
        if rest.starts_with("\"`") {
            return match self.sc.markdown_string() {
                Some((whole, inner)) => Ok(Some((
                    Label {
                        text: self.text(&inner).to_string(),
                        markdown: true,
                    },
                    whole,
                ))),
                None => Err(perr(at, "unterminated-string", "This markdown string is not closed.")),
            };
        }
        let q = match rest.chars().next() {
            Some(c @ ('"' | '\'')) => c,
            _ => return Ok(None),
        };
        let line = rest.split(['\n', '\r']).next().unwrap_or("");
        match line[1..].find(q) {
            Some(i) => {
                let whole = at..at + i + 2;
                self.sc = alp_mermaid_common::scan::Scanner::new(self.src, whole.end);
                Ok(Some((Label::plain(&line[1..=i]), whole)))
            }
            None => Err(perr(at, "unterminated-string", "This string is not closed on its line.")),
        }
    }

    /// An unquoted label up to (not including) `stop` on this line.
    fn bare_until(&mut self, stop: char) -> R<(Label, Span)> {
        let at = self.sc.pos();
        let line = self.sc.rest().split(['\n', '\r']).next().unwrap_or("");
        let Some(i) = line.find(stop) else {
            return Err(perr(at, "unclosed-label", format!("Expected `{stop}` to close the label.")));
        };
        let raw = &line[..i];
        let text = raw.trim();
        if !bare_ok(text) {
            return Err(perr(at, "bad-label", "Quote this label: it is empty or holds a delimiter."));
        }
        let lead = raw.len() - raw.trim_start().len();
        let span = at + lead..at + lead + text.len();
        self.sc = alp_mermaid_common::scan::Scanner::new(self.src, at + i);
        Ok((Label::plain(text), span))
    }

    /// Everything to the end of the line as an unquoted label (a note's text).
    pub(super) fn bare_to_eol(&mut self) -> R<(Label, Span)> {
        let at = self.sc.pos();
        let span = self.sc.rest_of_line();
        let raw = self.text(&span);
        let text = raw.trim();
        if !bare_ok(text) {
            return Err(perr(at, "bad-label", "Expected a label: quoted, or plain text without delimiters."));
        }
        let lead = raw.len() - raw.trim_start().len();
        Ok((Label::plain(text), span.start + lead..span.start + lead + text.len()))
    }

    /// `(label)` or `[label]` after an id.
    fn label_group(&mut self, open: char, close: char) -> R<(Label, Span)> {
        self.sc.eat(&open.to_string());
        self.sc.skip_spaces();
        let (label, span) = match self.string_lit()? {
            Some(x) => x,
            None => self.bare_until(close)?,
        };
        self.sc.skip_spaces();
        if self.sc.eat(&close.to_string()).is_none() {
            return Err(perr(self.sc.pos(), "unclosed-label", format!("Expected `{close}` after the label.")));
        }
        Ok((label, span))
    }

    /// `@{ key: value, ... }`, which may span lines.
    pub(super) fn meta(&mut self) -> R<Meta> {
        let open = self.sc.pos();
        self.sc.eat("@{");
        let mut props: Vec<MetaProp> = Vec::new();
        loop {
            self.skip_blank();
            if self.sc.eat("}").is_some() {
                return Ok(Meta { props });
            }
            let at = self.sc.pos();
            let key = match self.string_lit()? {
                Some((l, _)) => l.text,
                None => match self.word() {
                    Some(w) => self.text(&w).to_string(),
                    None => return Err(perr(at, "bad-metadata", "Expected a key in `@{ ... }`.")),
                },
            };
            self.sc.skip_spaces();
            if self.sc.eat(":").is_none() {
                return Err(perr(self.sc.pos(), "bad-metadata", "Expected `:` after the key."));
            }
            self.sc.skip_spaces();
            let vat = self.sc.pos();
            let val = match self.string_lit()? {
                Some((l, _)) => MetaVal::Str(l.text),
                None => match self.word() {
                    Some(w) => match self.text(&w) {
                        "true" => MetaVal::Bool(true),
                        "false" => MetaVal::Bool(false),
                        other => MetaVal::Str(other.to_string()),
                    },
                    None => return Err(perr(vat, "bad-metadata", "Expected a value.")),
                },
            };
            props.push(MetaProp {
                key,
                val,
                span: at..self.sc.pos(),
            });
            let had_newline = self.skip_blank();
            if self.sc.eat(",").is_some() {
                continue;
            }
            if !had_newline && !self.sc.rest().starts_with('}') {
                return Err(perr(
                    self.sc.pos(),
                    "bad-metadata",
                    "Separate properties with a comma or a new line.",
                ));
            }
            if self.sc.eof() {
                return Err(perr(open, "bad-metadata", "This `@{` is not closed."));
            }
        }
    }

    /// Skip spaces and line breaks; true when a line break was skipped.
    fn skip_blank(&mut self) -> bool {
        let mut nl = false;
        loop {
            self.sc.skip_spaces();
            if self.sc.newline().is_some() {
                nl = true;
            } else {
                return nl;
            }
        }
    }

    fn stereotype(&mut self) -> R<String> {
        let at = self.sc.pos();
        self.sc.eat("<<");
        let line = self.sc.rest().split(['\n', '\r']).next().unwrap_or("");
        let Some(i) = line.find(">>") else {
            return Err(perr(at, "bad-stereotype", "This stereotype is not closed with `>>`."));
        };
        let text = line[..i].trim();
        if text.is_empty() {
            return Err(perr(at, "bad-stereotype", "A stereotype needs a name."));
        }
        let end = self.sc.pos() + i + 2;
        self.sc = alp_mermaid_common::scan::Scanner::new(self.src, end);
        Ok(text.to_string())
    }

    /// `:::a,b`.
    pub(super) fn marks(&mut self) -> R<Vec<String>> {
        self.sc.eat(":::");
        let mut out = Vec::new();
        loop {
            self.sc.skip_spaces();
            let at = self.sc.pos();
            let Some(w) = self.word() else {
                return Err(perr(at, "bad-class", "Expected a class name after `:::`."));
            };
            out.push(self.text(&w).to_string());
            let save = self.sc.clone();
            self.sc.skip_spaces();
            if self.sc.eat(",").is_none() {
                self.sc = save;
                return Ok(out);
            }
        }
    }

    /// Try `f` after optional spaces; restore the cursor when `starts` does not match.
    fn after_spaces(&mut self, starts: &str) -> bool {
        let save = self.sc.clone();
        self.sc.skip_spaces();
        if self.sc.rest().starts_with(starts) {
            true
        } else {
            self.sc = save;
            false
        }
    }

    /// An entity name. `brackets` allows `Id[label]`; `tail` allows metadata, stereotype and
    /// marks after it.
    pub(super) fn name(&mut self, brackets: bool, tail: bool) -> R<Name> {
        let start = self.sc.pos();
        let (id, id_span, string_form, mut label, mut has_group, mut rect);
        if let Some((l, whole)) = self.string_lit()? {
            id = derive_id(&l.text);
            id_span = whole;
            string_form = true;
            label = l;
            has_group = false;
            rect = false;
        } else {
            let Some(w) = self.word() else {
                return Err(perr(start, "expected-name", "Expected an id or a quoted name here."));
            };
            id = self.text(&w).to_string();
            if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&id)) {
                return Err(perr(start, "reserved-word", format!("`{id}` is a Mermaid keyword and cannot be an id.")));
            }
            id_span = w;
            string_form = false;
            label = Label::plain(&id);
            has_group = false;
            rect = false;
            if self.after_spaces("(") {
                label = self.label_group('(', ')')?.0;
                has_group = true;
            } else if brackets && self.after_spaces("[") {
                label = self.label_group('[', ']')?.0;
                has_group = true;
                rect = true;
            }
        }
        let (mut meta, mut stereo, mut marks) = (None, None, Vec::new());
        if tail {
            if self.after_spaces("@{") {
                meta = Some(self.meta()?);
            }
            if self.after_spaces("<<") {
                stereo = Some(self.stereotype()?);
            }
            if self.after_spaces(":::") {
                marks = self.marks()?;
            }
        }
        Ok(Name {
            id,
            id_span,
            string_form,
            label,
            has_group,
            rect,
            meta,
            stereo,
            marks,
            whole: start..self.sc.pos(),
        })
    }

    /// The relationship after a source name, or `None` when the statement is just the name.
    pub(super) fn rel_tail(&mut self, src_end: usize) -> R<Option<Tail>> {
        let save = self.sc.clone();
        self.sc.skip_spaces();
        let mut edge_id = None;
        let after_id = self.sc.clone();
        if let Some(w) = self.word() {
            self.sc.skip_spaces();
            if self.sc.rest().starts_with('@') && !self.sc.rest().starts_with("@{") {
                self.sc.eat("@");
                edge_id = Some((self.text(&w).to_string(), w));
            } else {
                self.sc = after_id;
            }
        }
        let Some(op) = self.arrow()? else {
            if edge_id.is_some() {
                return Err(perr(self.sc.pos(), "expected-operator", "Expected a relationship operator after the edge id."));
            }
            self.sc = save;
            return Ok(None);
        };
        self.sc.skip_spaces();
        let target = self.name(true, true)?;
        Ok(Some(Tail {
            edge_id,
            kind: op.kind,
            arrow: op.arrow,
            label: op.label,
            minlen: op.minlen,
            op: src_end..target.whole.start,
            target,
        }))
    }

    fn dashes(&self) -> usize {
        self.sc.rest().bytes().take_while(|b| *b == b'-').count()
    }

    fn eat_n(&mut self, n: usize) {
        let to = (self.sc.pos() + n).min(self.src.len());
        self.sc = alp_mermaid_common::scan::Scanner::new(self.src, to);
    }

    /// A closing operator of a labelled relationship, among `allowed`.
    fn closer(&mut self, allowed: &[Closer]) -> Option<(Closer, u32)> {
        let d = self.dashes();
        if d < 2 {
            return None;
        }
        let after = self.sc.rest().as_bytes().get(d).copied();
        let (c, len) = match after {
            Some(b'>') => (Closer::Forward, d + 1),
            Some(b'o') if d == 2 => (Closer::Circle, d + 1),
            Some(b'x') if d == 2 => (Closer::Cross, d + 1),
            _ => (Closer::Line, d),
        };
        if !allowed.contains(&c) {
            return None;
        }
        self.eat_n(len);
        Some((c, d as u32 - 1))
    }

    /// The label and closing operator after an opening `--`, `<--`, `o--` or `x--`.
    fn labelled(&mut self, allowed: &[Closer]) -> R<Option<(Label, Closer, u32)>> {
        let save = self.sc.clone();
        self.sc.skip_spaces();
        let label = match self.string_lit() {
            Ok(Some((l, _))) => Some(l),
            Ok(None) => {
                let line = self.sc.rest().split(['\n', '\r']).next().unwrap_or("");
                match line.find("--") {
                    Some(i) if bare_ok(line[..i].trim()) => {
                        let text = line[..i].trim().to_string();
                        self.eat_n(i);
                        Some(Label::plain(text))
                    }
                    _ => None,
                }
            }
            Err(_) => None,
        };
        if let Some(l) = label {
            self.sc.skip_spaces();
            if let Some((c, minlen)) = self.closer(allowed) {
                return Ok(Some((l, c, minlen)));
            }
        }
        self.sc = save;
        Ok(None)
    }

    /// A relationship operator at the cursor.
    fn arrow(&mut self) -> R<Option<ArrowTok>> {
        let rest = self.sc.rest();
        let plain = |arrow, minlen| ArrowTok {
            kind: RelKind::Association,
            arrow,
            label: None,
            minlen,
        };
        if rest.starts_with("..>") {
            self.eat_n(3);
            self.sc.skip_spaces();
            if self.sc.eat(":").is_none() {
                return Err(perr(self.sc.pos(), "bad-operator", "Expected `: include` or `: extend` after `..>`."));
            }
            self.sc.skip_spaces();
            let w = self.word().map(|w| self.text(&w).to_ascii_lowercase());
            let kind = match w.as_deref() {
                Some("include") => RelKind::Include,
                Some("extend") => RelKind::Extend,
                _ => return Err(perr(self.sc.pos(), "bad-operator", "Expected `include` or `extend`.")),
            };
            return Ok(Some(ArrowTok {
                kind,
                arrow: Arrow::Forward,
                label: None,
                minlen: 1,
            }));
        }
        if rest.starts_with("--|>") {
            self.eat_n(4);
            return Ok(Some(ArrowTok {
                kind: RelKind::Generalization,
                arrow: Arrow::Forward,
                label: None,
                minlen: 1,
            }));
        }
        if rest.starts_with("<<") {
            return Ok(None);
        }
        if rest.starts_with("<--") {
            self.eat_n(1);
            let d = self.dashes();
            self.eat_n(d);
            if d == 2 {
                if let Some((label, _, minlen)) = self.labelled(&[Closer::Line])? {
                    return Ok(Some(ArrowTok {
                        kind: RelKind::Association,
                        arrow: Arrow::Back,
                        label: Some(label),
                        minlen,
                    }));
                }
            }
            return Ok(Some(plain(Arrow::Back, d as u32 - 1)));
        }
        for (open, arrow) in [("o--", Arrow::CircleStart), ("x--", Arrow::CrossStart)] {
            if rest.starts_with(open) {
                self.eat_n(1);
                self.eat_n(2);
                let label = self.labelled(&[Closer::Line])?.map(|(l, _, _)| l);
                return Ok(Some(ArrowTok {
                    label,
                    ..plain(arrow, 1)
                }));
            }
        }
        let d = self.dashes();
        if d < 2 {
            return Ok(None);
        }
        let next = rest.as_bytes().get(d).copied();
        match next {
            Some(b'>') => {
                self.eat_n(d + 1);
                Ok(Some(plain(Arrow::Forward, d as u32 - 1)))
            }
            Some(b'o') if d == 2 => {
                self.eat_n(3);
                Ok(Some(plain(Arrow::CircleEnd, 1)))
            }
            Some(b'x') if d == 2 => {
                self.eat_n(3);
                Ok(Some(plain(Arrow::CrossEnd, 1)))
            }
            _ => {
                self.eat_n(d);
                if d == 2 {
                    let all = [Closer::Forward, Closer::Line, Closer::Circle, Closer::Cross];
                    if let Some((label, closer, minlen)) = self.labelled(&all)? {
                        let (arrow, minlen) = match closer {
                            Closer::Forward => (Arrow::Forward, minlen),
                            Closer::Line => (Arrow::Line, minlen),
                            Closer::Circle => (Arrow::CircleEnd, 1),
                            Closer::Cross => (Arrow::CrossEnd, 1),
                        };
                        return Ok(Some(ArrowTok {
                            kind: RelKind::Association,
                            arrow,
                            label: Some(label),
                            minlen,
                        }));
                    }
                }
                Ok(Some(plain(Arrow::Line, d as u32 - 1)))
            }
        }
    }
}

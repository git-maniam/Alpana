//! Lossless reader for Mermaid's inline metadata blocks: `@{ key: value, … }` (YAML flow
//! style, as in Kanban `@{ ticket: MC-2037, priority: 'High' }`) and JSON objects
//! (`@{ "type": "database", "alias": "Db" }`, Sequence participants).
//!
//! The reader records the byte span of every key and every value, so an edit replaces only the
//! bytes it must ([`Meta::set`], [`Meta::remove`]) and the rest of the line stays as written.
//!
//! Supported: bare, `'single'` and `"double"` quoted keys and values; values spanning several
//! lines; nested `{…}` and `[…]` values, kept as raw text; a trailing comma. Not supported: YAML
//! anchors, block scalars and comments inside the braces (a `#` is ordinary text).
//!
//! The reader is iterative, never panics, and refuses input over [`MAX_INPUT`] bytes.

use crate::diag::{Span, TextEdit};
use crate::scan::{MAX_DEPTH, MAX_INPUT};

/// Why a block could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaErrorKind {
    /// The position does not start with `@{` (or `{`).
    NotMeta,
    /// The source is larger than [`MAX_INPUT`].
    TooLarge,
    /// The closing `}` is missing.
    Unterminated,
    /// A quoted string is not closed.
    UnterminatedString,
    /// A key was expected.
    ExpectedKey,
    /// A `:` was expected after a key.
    ExpectedColon,
    /// A `,` or `}` was expected after a value.
    ExpectedComma,
    /// A value is nested deeper than [`MAX_DEPTH`].
    TooDeep,
}

/// A read error and where it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetaError {
    /// What went wrong.
    pub kind: MetaErrorKind,
    /// Byte offset of the problem.
    pub pos: usize,
}

impl MetaError {
    /// Text for a diagnostic.
    pub fn message(&self) -> &'static str {
        match self.kind {
            MetaErrorKind::NotMeta => "expected `@{`",
            MetaErrorKind::TooLarge => "the metadata block is too large",
            MetaErrorKind::Unterminated => "missing `}` to close the metadata block",
            MetaErrorKind::UnterminatedString => "unterminated quoted string in the metadata block",
            MetaErrorKind::ExpectedKey => "expected a key in the metadata block",
            MetaErrorKind::ExpectedColon => "expected `:` after the key in the metadata block",
            MetaErrorKind::ExpectedComma => "expected `,` or `}` after the value",
            MetaErrorKind::TooDeep => "metadata value is nested too deeply",
        }
    }
}

/// How a key or value was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quote {
    /// Plain text.
    Bare,
    /// `'…'` (YAML: `''` is a quote).
    Single,
    /// `"…"` (backslash escapes).
    Double,
}

/// One `key: value` pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaEntry {
    /// The key, unquoted.
    pub key: String,
    /// The key as written, quotes included.
    pub key_span: Span,
    /// How the key was written.
    pub key_quote: Quote,
    /// The value with quotes removed and escapes resolved. For a nested `{…}` or `[…]` it is the
    /// raw text.
    pub value: String,
    /// The value as written, quotes included.
    pub value_span: Span,
    /// How the value was written.
    pub value_quote: Quote,
    /// From the start of the key to the end of the value.
    pub entry: Span,
}

/// A parsed block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// From the `@` (or `{`) to the closing `}`, inclusive.
    pub span: Span,
    /// Just after the opening `{`.
    pub inner_start: usize,
    /// The position of the closing `}`.
    pub inner_end: usize,
    /// The pairs in source order. A repeated key keeps every occurrence; [`Meta::get`] returns the
    /// last, like a YAML loader.
    pub entries: Vec<MetaEntry>,
}

struct Reader<'a> {
    src: &'a str,
    b: &'a [u8],
    pos: usize,
}

fn err<T>(kind: MetaErrorKind, pos: usize) -> Result<T, MetaError> {
    Err(MetaError { kind, pos })
}

impl<'a> Reader<'a> {
    fn ws(&mut self) {
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    /// Read a quoted string starting at `self.pos` (on the quote). Returns the resolved text.
    fn quoted(&mut self) -> Result<(String, Quote), MetaError> {
        let start = self.pos;
        let q = self.b[start];
        let mut out = String::new();
        let mut i = start + 1;
        while i < self.b.len() {
            let c = self.b[i];
            if c == q {
                if q == b'\'' && self.b.get(i + 1) == Some(&b'\'') {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                self.pos = i + 1;
                let quote = if q == b'"' {
                    Quote::Double
                } else {
                    Quote::Single
                };
                return Ok((out, quote));
            }
            if c == b'\\' && q == b'"' {
                let Some(next) = self.src[i + 1..].chars().next() else {
                    break;
                };
                match next {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '"' | '\\' | '/' => out.push(next),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
                i += 1 + next.len_utf8();
                continue;
            }
            // Copy one whole character.
            let Some(ch) = self.src[i..].chars().next() else {
                break;
            };
            out.push(ch);
            i += ch.len_utf8();
        }
        err(MetaErrorKind::UnterminatedString, start)
    }

    /// A bare key: up to `:` (outside quotes), trimmed.
    fn bare_key(&mut self) -> Result<String, MetaError> {
        let start = self.pos;
        while self.pos < self.b.len() && !matches!(self.b[self.pos], b':' | b',' | b'}' | b'\n') {
            self.pos += 1;
        }
        let key = self.src[start..self.pos].trim_end();
        if key.is_empty() {
            return err(MetaErrorKind::ExpectedKey, start);
        }
        Ok(key.to_string())
    }

    /// A bare or nested value: up to `,` or `}` at bracket depth 0, trimmed. Returns the raw
    /// text and its span.
    fn bare_value(&mut self) -> Result<(String, Span), MetaError> {
        let start = self.pos;
        let mut depth = 0usize;
        let mut i = start;
        while i < self.b.len() {
            match self.b[i] {
                b'{' | b'[' => {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return err(MetaErrorKind::TooDeep, i);
                    }
                }
                b'}' | b']' if depth > 0 => depth -= 1,
                b'}' | b',' if depth == 0 => break,
                q @ (b'"' | b'\'') if depth > 0 => {
                    // Skip a quoted string inside a nested value.
                    let mut j = i + 1;
                    while j < self.b.len() && self.b[j] != q {
                        if self.b[j] == b'\\' && q == b'"' {
                            j += 1;
                        }
                        j += 1;
                    }
                    i = j.min(self.b.len().saturating_sub(1));
                }
                _ => {}
            }
            i += 1;
        }
        if i >= self.b.len() {
            return err(MetaErrorKind::Unterminated, start);
        }
        let raw = &self.src[start..i];
        let trimmed = raw.trim_end();
        self.pos = i;
        Ok((trimmed.to_string(), start..start + trimmed.len()))
    }
}

/// Read the block that starts at `at`, which must hold `@{`.
pub fn parse_meta(src: &str, at: usize) -> Result<Meta, MetaError> {
    parse(src, at, 2)
}

/// Read the JSON-style object that starts at `at`, which must hold `{`.
pub fn parse_object(src: &str, at: usize) -> Result<Meta, MetaError> {
    parse(src, at, 1)
}

fn parse(src: &str, at: usize, open: usize) -> Result<Meta, MetaError> {
    if src.len() > MAX_INPUT {
        return err(MetaErrorKind::TooLarge, at);
    }
    let head = if open == 2 { "@{" } else { "{" };
    if src.get(at..).is_none_or(|s| !s.starts_with(head)) {
        return err(MetaErrorKind::NotMeta, at);
    }
    let mut r = Reader {
        src,
        b: src.as_bytes(),
        pos: at + open,
    };
    let inner_start = r.pos;
    let mut entries = Vec::new();
    loop {
        r.ws();
        match r.b.get(r.pos) {
            None => return err(MetaErrorKind::Unterminated, at),
            Some(b'}') => break,
            Some(b',') => {
                r.pos += 1;
                continue;
            }
            _ => {}
        }
        let key_start = r.pos;
        let (key, key_quote) = if matches!(r.b[r.pos], b'"' | b'\'') {
            r.quoted()?
        } else {
            (r.bare_key()?, Quote::Bare)
        };
        let key_span = key_start..r.pos;
        r.ws();
        if r.b.get(r.pos) != Some(&b':') {
            return err(MetaErrorKind::ExpectedColon, r.pos);
        }
        r.pos += 1;
        r.ws();
        let value_start = r.pos;
        let (value, value_quote, value_span);
        match r.b.get(r.pos) {
            None => return err(MetaErrorKind::Unterminated, at),
            Some(b'"' | b'\'') => {
                let (v, q) = r.quoted()?;
                (value, value_quote, value_span) = (v, q, value_start..r.pos);
            }
            _ => {
                let (v, span) = r.bare_value()?;
                (value, value_quote, value_span) = (v, Quote::Bare, span);
            }
        }
        let entry = key_start..value_span.end;
        entries.push(MetaEntry {
            key,
            key_span,
            key_quote,
            value,
            value_span,
            value_quote,
            entry,
        });
        r.ws();
        match r.b.get(r.pos) {
            Some(b',') => r.pos += 1,
            Some(b'}') => break,
            // A quoted value followed by more text.
            Some(_) => return err(MetaErrorKind::ExpectedComma, r.pos),
            None => return err(MetaErrorKind::Unterminated, at),
        }
    }
    Ok(Meta {
        span: at..r.pos + 1,
        inner_start,
        inner_end: r.pos,
        entries,
    })
}

/// The position of the first `@{` in `src[range]` that is not inside a `"…"` string on the same
/// line, or `None`. Apostrophes are ordinary text, as in Mermaid's own lexers.
pub fn find_meta(src: &str, range: Span) -> Option<usize> {
    let text = src.get(range.clone())?;
    let mut quoted = false;
    let b = text.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'\n' => quoted = false,
            b'"' => quoted = !quoted,
            b'@' if !quoted && b.get(i + 1) == Some(&b'{') => return Some(range.start + i),
            _ => {}
        }
    }
    None
}

/// Text for `value` as a block value: bare when that reads back unchanged, else double-quoted.
pub fn quote_value(value: &str) -> String {
    let plain = !value.is_empty()
        && value.trim() == value
        && !value.starts_with(['-', '?', '!', '&', '*', '|', '>', '%', '#', '`'])
        && !value.contains([
            ',', '{', '}', '[', ']', ':', '"', '\'', '\\', '\n', '\r', '\t', '#',
        ]);
    if plain {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn quote_as(value: &str, like: Quote) -> String {
    match like {
        Quote::Double => quote_value_forced(value),
        Quote::Single if !value.contains(['\n', '\r', '\t']) => {
            format!("'{}'", value.replace('\'', "''"))
        }
        _ => quote_value(value),
    }
}

fn quote_value_forced(value: &str) -> String {
    let q = quote_value(value);
    if q.starts_with('"') {
        q
    } else {
        format!("\"{q}\"")
    }
}

impl Meta {
    /// The last entry named `key`.
    pub fn entry(&self, key: &str) -> Option<&MetaEntry> {
        self.entries.iter().rev().find(|e| e.key == key)
    }

    /// The unquoted value of the last entry named `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entry(key).map(|e| e.value.as_str())
    }

    /// An edit that gives `key` the value `value`. An existing entry keeps its quote style when
    /// it can; a new entry is appended after the last one (quoted keys if the block uses them).
    pub fn set(&self, key: &str, value: &str) -> TextEdit {
        if let Some(e) = self.entry(key) {
            // Nested raw values are replaced with the text as given.
            let text = if e.value_quote == Quote::Bare && e.value.starts_with(['{', '[']) {
                value.to_string()
            } else {
                quote_as(value, e.value_quote)
            };
            return TextEdit {
                range: e.value_span.clone(),
                new_text: text,
            };
        }
        let quoted_keys = self
            .entries
            .first()
            .is_some_and(|e| e.key_quote == Quote::Double);
        let k = if quoted_keys {
            format!("\"{key}\"")
        } else {
            key.to_string()
        };
        let v = if quoted_keys {
            quote_value_forced(value)
        } else {
            quote_value(value)
        };
        match self.entries.last() {
            Some(last) => TextEdit {
                range: last.entry.end..last.entry.end,
                new_text: format!(", {k}: {v}"),
            },
            None => TextEdit {
                range: self.inner_start..self.inner_end,
                new_text: format!(" {k}: {v} "),
            },
        }
    }

    /// An edit that removes the last entry named `key` (the one [`Meta::get`] sees), with one
    /// adjacent comma. `None` when the key is absent. Call again on the re-read block to remove
    /// a duplicate.
    pub fn remove(&self, src: &str, key: &str) -> Option<TextEdit> {
        let i = self.entries.iter().rposition(|e| e.key == key)?;
        let e = &self.entries[i];
        let after = skip_ws(src, e.entry.end);
        let comma_after = src.as_bytes().get(after) == Some(&b',');
        // Take the comma after the entry, else the one before it, else just the entry.
        let range = if comma_after && i + 1 < self.entries.len() {
            e.entry.start..skip_ws(src, after + 1)
        } else if i > 0 {
            self.entries[i - 1].entry.end..e.entry.end
        } else if comma_after {
            e.entry.start..skip_ws(src, after + 1)
        } else {
            e.entry.clone()
        };
        Some(TextEdit {
            range,
            new_text: String::new(),
        })
    }
}

fn skip_ws(src: &str, mut i: usize) -> usize {
    let b = src.as_bytes();
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::apply_edits;

    fn read(src: &str) -> Meta {
        parse_meta(src, find_meta(src, 0..src.len()).unwrap()).unwrap()
    }

    fn apply(src: &str, e: TextEdit) -> String {
        apply_edits(src, &[e]).unwrap()
    }

    #[test]
    fn kanban_style() {
        let src = "docs[Write docs] @{ ticket: MC-2037, assigned: 'knsv', priority: \"High\" }\n";
        let m = read(src);
        assert_eq!(m.get("ticket"), Some("MC-2037"));
        assert_eq!(m.get("assigned"), Some("knsv"));
        assert_eq!(m.get("priority"), Some("High"));
        assert_eq!(
            &src[m.span.clone()],
            "@{ ticket: MC-2037, assigned: 'knsv', priority: \"High\" }"
        );
        let e = m.entry("assigned").unwrap();
        assert_eq!(&src[e.value_span.clone()], "'knsv'");
        assert_eq!(&src[e.key_span.clone()], "assigned");
        assert_eq!(e.value_quote, Quote::Single);
    }

    #[test]
    fn json_participant() {
        let src = "participant A@{ \"type\": \"database\", \"alias\": \"Db, main\" }";
        let m = read(src);
        assert_eq!(m.get("type"), Some("database"));
        assert_eq!(m.get("alias"), Some("Db, main"));
        assert_eq!(m.entries[0].key_quote, Quote::Double);
        let obj = parse_object("x {\"a\": 1}", 2).unwrap();
        assert_eq!(obj.get("a"), Some("1"));
        assert_eq!(obj.span, 2..10);
    }

    #[test]
    fn set_keeps_style_and_neighbours() {
        let src = "T @{ ticket: A-1,  assigned: 'bob' } tail";
        let m = read(src);
        assert_eq!(
            apply(src, m.set("assigned", "al ice")),
            "T @{ ticket: A-1,  assigned: 'al ice' } tail"
        );
        assert_eq!(
            apply(src, m.set("ticket", "B: 2")),
            "T @{ ticket: \"B: 2\",  assigned: 'bob' } tail"
        );
        assert_eq!(
            apply(src, m.set("priority", "High")),
            "T @{ ticket: A-1,  assigned: 'bob', priority: High } tail"
        );
        let j = "@{ \"type\": \"actor\" }";
        assert_eq!(
            apply(j, read(j).set("alias", "Al")),
            "@{ \"type\": \"actor\", \"alias\": \"Al\" }"
        );
        assert_eq!(apply("@{}", read("@{}").set("a", "b")), "@{ a: b }");
        let q = "@{ a: \"x\" }";
        assert_eq!(
            apply(q, read(q).set("a", "say \"hi\"\n")),
            "@{ a: \"say \\\"hi\\\"\\n\" }"
        );
    }

    #[test]
    fn remove_takes_one_comma() {
        let src = "@{ a: 1, b: 2, c: 3 }";
        let m = read(src);
        assert_eq!(apply(src, m.remove(src, "a").unwrap()), "@{ b: 2, c: 3 }");
        assert_eq!(apply(src, m.remove(src, "b").unwrap()), "@{ a: 1, c: 3 }");
        assert_eq!(apply(src, m.remove(src, "c").unwrap()), "@{ a: 1, b: 2 }");
        assert!(m.remove(src, "z").is_none());
        let one = "@{ a: 1 }";
        assert_eq!(apply(one, read(one).remove(one, "a").unwrap()), "@{  }");
        let tc = "@{ a: 1, }";
        assert_eq!(apply(tc, read(tc).remove(tc, "a").unwrap()), "@{ }");
    }

    #[test]
    fn nested_values_and_multiline() {
        let src = "@{ a: [1, {x: \"}\"}], b:\n  two words ,\n c: {k: v} }";
        let m = read(src);
        assert_eq!(m.get("a"), Some("[1, {x: \"}\"}]"));
        assert_eq!(m.get("b"), Some("two words"));
        assert_eq!(m.get("c"), Some("{k: v}"));
        assert_eq!(
            apply(src, m.set("c", "{k: w}")),
            src.replace("{k: v}", "{k: w}")
        );
    }

    #[test]
    fn escapes() {
        let m = read("@{ a: \"x\\ny\\\"z\\\\\", b: 'it''s' }");
        assert_eq!(m.get("a"), Some("x\ny\"z\\"));
        assert_eq!(m.get("b"), Some("it's"));
        // The last duplicate wins.
        assert_eq!(read("@{ a: 1, a: 2 }").get("a"), Some("2"));
    }

    #[test]
    fn find_ignores_quoted_at_signs() {
        let s = "say \"@{ no }\" then @{ yes: 1 }";
        let at = find_meta(s, 0..s.len()).unwrap();
        assert_eq!(&s[at..], "@{ yes: 1 }");
        assert_eq!(find_meta("don't @{ a: 1 }", 0..15), Some(6));
        assert_eq!(find_meta("none", 0..4), None);
        assert_eq!(find_meta("x", 0..99), None);
    }

    #[test]
    fn errors_never_panic() {
        let kind = |s: &str, at: usize| parse_meta(s, at).unwrap_err().kind;
        assert_eq!(kind("@{ a: 1", 0), MetaErrorKind::Unterminated);
        assert_eq!(kind("@{ a: 'x }", 0), MetaErrorKind::UnterminatedString);
        assert_eq!(kind("@{ : 1 }", 0), MetaErrorKind::ExpectedKey);
        assert_eq!(kind("@{ a 1 }", 0), MetaErrorKind::ExpectedColon);
        assert_eq!(kind("@{ a: 'x' y }", 0), MetaErrorKind::ExpectedComma);
        assert_eq!(kind("{ a: 1 }", 0), MetaErrorKind::NotMeta);
        assert_eq!(kind("é@{}", 1), MetaErrorKind::NotMeta);
        assert_eq!(kind("@{", 9), MetaErrorKind::NotMeta);
        assert_eq!(kind("@{ a: [1", 0), MetaErrorKind::Unterminated);
        assert_eq!(kind("@{ a: \"x\\", 0), MetaErrorKind::UnterminatedString);
        for s in [
            "@{",
            "@{ \"",
            "@{ 'é",
            "@{ a: é",
            "@{ é: [\"",
            "@{,,,",
            "@{ a:",
        ] {
            assert!(parse_meta(s, 0).is_err(), "{s}");
        }
        assert_eq!(parse_meta("@{,,}", 0).unwrap().entries.len(), 0);
        assert!(!parse_meta("@{ ", 0).unwrap_err().message().is_empty());
    }

    #[test]
    fn deep_nesting_is_refused_not_recursed() {
        let s = format!("@{{ a: {} }}", "[".repeat(MAX_DEPTH + 5));
        assert_eq!(parse_meta(&s, 0).unwrap_err().kind, MetaErrorKind::TooDeep);
    }

    #[test]
    fn multibyte_values_round_trip() {
        let src = "@{ näme: \"café ☕\", w: wörd }";
        let m = read(src);
        assert_eq!(m.get("näme"), Some("café ☕"));
        assert_eq!(m.get("w"), Some("wörd"));
        assert_eq!(&src[m.entry("w").unwrap().value_span.clone()], "wörd");
    }

    #[test]
    fn quote_value_is_bare_only_when_safe() {
        assert_eq!(quote_value("MC-2037"), "MC-2037");
        assert_eq!(quote_value("two words"), "two words");
        for s in ["", " x", "a,b", "a: b", "-x", "#c", "a'b", "a{b"] {
            assert!(quote_value(s).starts_with('"'), "{s}");
        }
    }
}

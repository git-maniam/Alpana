//! A small byte-position scanner over a source string, for the line-oriented Mermaid grammars
//! that are not graph-like (Class, State, ER, Requirement, Use Case, Block).
//!
//! The scanner never panics on UTF-8 boundaries (positions are always on a boundary), never
//! recurses, and every [`Span`] it returns lies inside the input. Parsers built on it stay
//! within [`MAX_DEPTH`] nesting and [`MAX_INPUT`] bytes (spec §14, untrusted input).

use crate::diag::Span;

/// Maximum nesting a parser may recurse into.
pub const MAX_DEPTH: usize = 1000;

/// Maximum accepted source size in bytes (10 MB).
pub const MAX_INPUT: usize = 10 << 20;

/// A cursor over `&str`. Every method that consumes returns the [`Span`] it consumed.
#[derive(Debug, Clone)]
pub struct Scanner<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Scanner<'a> {
    /// A scanner at byte offset `pos`. An offset past the end is clamped to the end and one inside
    /// a multi-byte character moves forward to the next boundary.
    pub fn new(src: &'a str, pos: usize) -> Self {
        let mut pos = pos.min(src.len());
        while !src.is_char_boundary(pos) {
            pos += 1;
        }
        Self { src, pos }
    }

    /// The current byte offset.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The text from the current position to the end.
    pub fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    /// True at the end of the input.
    pub fn eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    /// The text of `span`, or `""` when it is out of range or not on character boundaries.
    pub fn text(&self, span: &Span) -> &'a str {
        self.src.get(span.clone()).unwrap_or("")
    }

    fn take(&mut self, len: usize) -> Span {
        let start = self.pos;
        self.pos += len;
        start..self.pos
    }

    /// Skip spaces and tabs (not line breaks). The span may be empty.
    pub fn skip_spaces(&mut self) -> Span {
        let n = self
            .rest()
            .bytes()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
        self.take(n)
    }

    /// Consume `s` if the input continues with it. An empty `s` never matches.
    pub fn eat(&mut self, s: &str) -> Option<Span> {
        (!s.is_empty() && self.rest().starts_with(s)).then(|| self.take(s.len()))
    }

    /// Consume the keyword `kw` if it is followed by a word boundary: the end of the input or a
    /// character that is not a letter, digit or `_`. `eat_keyword("class")` skips `classDef`.
    pub fn eat_keyword(&mut self, kw: &str) -> Option<Span> {
        let after = self.rest().strip_prefix(kw)?;
        let boundary = after
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        (!kw.is_empty() && boundary).then(|| self.take(kw.len()))
    }

    /// Consume one or more characters for which `is_ident` holds.
    pub fn ident(&mut self, is_ident: impl Fn(char) -> bool) -> Option<Span> {
        let n: usize = self
            .rest()
            .chars()
            .take_while(|c| is_ident(*c))
            .map(char::len_utf8)
            .sum();
        (n > 0).then(|| self.take(n))
    }

    /// Consume a `"…"` string. Returns the whole span (quotes included) and the inner span.
    /// An unterminated string consumes nothing. Mermaid strings have no escapes; the string may
    /// span lines.
    pub fn quoted(&mut self) -> Option<(Span, Span)> {
        let inner_len = self.rest().strip_prefix('"')?.find('"')?;
        let whole = self.take(inner_len + 2);
        Some((whole.clone(), whole.start + 1..whole.end - 1))
    }

    /// Consume a markdown string, a double-quoted string that starts and ends with a backtick
    /// (`` "`text`" ``). Returns the whole span and the span between the backticks. Consumes
    /// nothing when it is not one or is unterminated.
    pub fn markdown_string(&mut self) -> Option<(Span, Span)> {
        let body = self.rest().strip_prefix("\"`")?;
        let close = body.find("`\"")?;
        let whole = self.take(2 + close + 2);
        Some((whole.clone(), whole.start + 2..whole.end - 2))
    }

    /// Consume up to, not including, the first character for which `stop` holds (or the end).
    pub fn until(&mut self, stop: impl Fn(char) -> bool) -> Span {
        let n: usize = self
            .rest()
            .chars()
            .take_while(|c| !stop(*c))
            .map(char::len_utf8)
            .sum();
        self.take(n)
    }

    /// Consume a `%%` comment up to the end of the line (the line break is left). A `%%{`
    /// directive is not a comment.
    pub fn line_comment(&mut self) -> Option<Span> {
        let r = self.rest();
        (r.starts_with("%%") && !r.starts_with("%%{")).then(|| self.rest_of_line())
    }

    /// Consume one line break, LF or CRLF.
    pub fn newline(&mut self) -> Option<Span> {
        let r = self.rest();
        if r.starts_with("\r\n") {
            Some(self.take(2))
        } else if r.starts_with('\n') {
            Some(self.take(1))
        } else {
            None
        }
    }

    /// Consume everything up to the next line break (LF or CRLF), which is left unconsumed.
    pub fn rest_of_line(&mut self) -> Span {
        let r = self.rest();
        let n = match r.find('\n') {
            Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => i - 1,
            Some(i) => i,
            None => r.len(),
        };
        self.take(n)
    }
}

/// The lines of `src` from byte offset `from` as `(content, line ending)` spans. The ending is
/// `\n`, `\r\n`, or an empty span at the end of an unterminated last line. A trailing line break
/// does not yield an extra empty line, and an empty remainder yields nothing.
pub fn lines(src: &str, from: usize) -> impl Iterator<Item = (Span, Span)> + '_ {
    let mut sc = Scanner::new(src, from);
    std::iter::from_fn(move || {
        if sc.eof() {
            return None;
        }
        let content = sc.rest_of_line();
        let ending = sc.newline().unwrap_or(sc.pos()..sc.pos());
        Some((content, ending))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn eat_and_keywords() {
        let mut s = Scanner::new("classDef a\nclass b", 0);
        assert_eq!(s.eat_keyword("class"), None);
        assert_eq!(s.eat_keyword("classDef"), Some(0..8));
        assert_eq!(s.skip_spaces(), 8..9);
        assert_eq!(s.eat("a"), Some(9..10));
        assert_eq!(s.eat(""), None);
        assert_eq!(s.eat_keyword(""), None);
        assert_eq!(s.newline(), Some(10..11));
        assert_eq!(s.eat_keyword("class"), Some(11..16));
        assert_eq!(Scanner::new("end", 0).eat_keyword("end"), Some(0..3));
        assert_eq!(Scanner::new("end_x", 0).eat_keyword("end"), None);
        assert_eq!(Scanner::new("end-x", 0).eat_keyword("end"), Some(0..3));
    }

    #[test]
    fn idents_and_until() {
        let mut s = Scanner::new("héllo_1 rest", 0);
        let id = s.ident(|c| c.is_alphanumeric() || c == '_').unwrap();
        assert_eq!(s.text(&id), "héllo_1");
        assert_eq!(s.ident(|c| c.is_alphanumeric()), None);
        s.skip_spaces();
        assert_eq!(s.until(|c| c == 't'), 9..12);
        assert_eq!(s.rest(), "t");
        assert_eq!(s.until(|_| false), 12..13);
        assert!(s.eof());
    }

    #[test]
    fn quoted_strings() {
        let mut s = Scanner::new("\"a b\" \"open", 0);
        let (whole, inner) = s.quoted().unwrap();
        assert_eq!((whole, inner), (0..5, 1..4));
        s.skip_spaces();
        let before = s.pos();
        assert_eq!(s.quoted(), None);
        assert_eq!(s.pos(), before, "an unterminated string consumes nothing");
        let mut s = Scanner::new("\"`**bold** é`\" x", 0);
        let (whole, inner) = s.markdown_string().unwrap();
        assert_eq!(s.text(&whole), "\"`**bold** é`\"");
        assert_eq!(s.text(&inner), "**bold** é");
        assert_eq!(Scanner::new("\"plain\"", 0).markdown_string(), None);
        assert_eq!(Scanner::new("\"`open", 0).markdown_string(), None);
        // Strings may span lines.
        assert!(Scanner::new("\"a\nb\"", 0).quoted().is_some());
    }

    #[test]
    fn comments_and_lines() {
        let mut s = Scanner::new("%% note\r\n%%{init}%%\nx", 0);
        assert_eq!(s.line_comment(), Some(0..7));
        assert_eq!(s.newline(), Some(7..9));
        assert_eq!(s.line_comment(), None);
        assert_eq!(s.rest_of_line(), 9..19);
        assert_eq!(s.newline(), Some(19..20));
        assert_eq!(s.rest_of_line(), 20..21);
        assert_eq!(s.newline(), None);
    }

    #[test]
    fn line_iterator() {
        let got: Vec<_> = lines("a\r\nbc\n\nd", 0).collect();
        assert_eq!(
            got,
            [(0..1, 1..3), (3..5, 5..6), (6..6, 6..7), (7..8, 8..8)]
        );
        assert_eq!(lines("a\n", 0).count(), 1);
        assert_eq!(lines("", 0).count(), 0);
        let got: Vec<_> = lines("ab\ncd", 3).collect();
        assert_eq!(got, [(3..5, 5..5)]);
        assert_eq!(lines("abc", 99).count(), 0);
    }

    #[test]
    fn positions_are_clamped_to_boundaries() {
        let s = Scanner::new("é", 1);
        assert_eq!(s.pos(), 2);
        assert_eq!(Scanner::new("ab", 9).pos(), 2);
    }

    proptest! {
        #[test]
        fn never_panics_and_spans_stay_inside(
            src in "(\\PC|[\"`%\\r\\n\\t ]){0,80}",
            start in 0usize..100,
            ops in proptest::collection::vec(0u8..11, 0..40),
        ) {
            let mut s = Scanner::new(&src, start);
            let mut spans: Vec<Span> = Vec::new();
            for op in ops {
                let before = s.pos();
                match op {
                    0 => spans.push(s.skip_spaces()),
                    1 => spans.extend(s.eat("%%")),
                    2 => spans.extend(s.eat_keyword("end")),
                    3 => spans.extend(s.ident(char::is_alphanumeric)),
                    4 => spans.extend(s.quoted().into_iter().flat_map(|(a, b)| [a, b])),
                    5 => spans.extend(s.markdown_string().into_iter().flat_map(|(a, b)| [a, b])),
                    6 => spans.push(s.until(|c| c == '"' || c == '\n')),
                    7 => spans.extend(s.line_comment()),
                    8 => spans.extend(s.newline()),
                    9 => spans.push(s.rest_of_line()),
                    _ => { s.until(|_| false); }
                }
                prop_assert!(s.pos() >= before && s.pos() <= src.len());
                prop_assert!(src.is_char_boundary(s.pos()));
            }
            for sp in spans {
                prop_assert!(sp.start <= sp.end && src.get(sp.clone()).is_some());
            }
            for (content, ending) in lines(&src, start) {
                prop_assert!(src.get(content.clone()).is_some() && src.get(ending.clone()).is_some());
                prop_assert!(content.end <= ending.start);
            }
        }
    }
}

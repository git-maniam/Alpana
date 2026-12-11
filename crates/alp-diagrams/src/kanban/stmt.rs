//! Lexing of one Kanban node statement: `id[Title]@{ … }`, `id`, `[Title]`.
//!
//! The rules follow Mermaid 12.3's lexer as observed with the pinned `mmdc` (see
//! [`super::syntax`]). Every slice is taken at an ASCII position, so no input can split a
//! character, and nothing recurses.

use super::syntax::{closer_len, ends_bare, starts_with_header_word, Delim};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::meta::{parse_meta, MetaErrorKind};

/// A statement that does not lex: where, a stable code and the text for the Problems panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StmtError {
    /// The offending range.
    pub span: Span,
    /// Machine-readable code.
    pub code: &'static str,
    /// What was expected and what was found.
    pub message: String,
}

fn err<T>(span: Span, code: &'static str, message: impl Into<String>) -> Result<T, StmtError> {
    Err(StmtError {
        span,
        code,
        message: message.into(),
    })
}

/// Metadata entries in source order, the span of `@{ … }` and whether it was flow style.
pub type MetaBlock = (Vec<(String, String)>, Span, bool);

/// A lexed node statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// The id and its span.
    pub id: Option<(String, Span)>,
    /// The title (quotes removed), and the span between the delimiters (quotes included).
    pub title: Option<(String, Span)>,
    /// The bracket style (meaningful when `shape` is set).
    pub delim: Delim,
    /// From the opening delimiter to the end of the closing one.
    pub shape: Option<Span>,
    /// Metadata entries, the span of `@{ … }` and whether it was flow style.
    pub meta: Option<MetaBlock>,
    /// The end of the statement (before any trailing comment).
    pub end: usize,
}

/// The end of the line that holds `pos`, before `\r\n` or `\n`.
pub fn line_end(src: &str, pos: usize) -> usize {
    let r = src.get(pos..).unwrap_or("");
    match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => pos + i - 1,
        Some(i) => pos + i,
        None => src.len(),
    }
}

/// The end of the line that holds `pos`, with its terminator.
pub fn line_full_end(src: &str, pos: usize) -> usize {
    match src.get(pos..).and_then(|r| r.find('\n')) {
        Some(i) => pos + i + 1,
        None => src.len(),
    }
}

/// Lex the statement that starts at `start` (a non-blank, non-comment content position).
pub fn parse_node(src: &str, start: usize) -> Result<Parsed, StmtError> {
    let rest = src.get(start..).unwrap_or("");
    let line_stop = line_end(src, start);
    if rest.starts_with(":::") || rest.starts_with("::icon(") {
        return err(
            start..line_stop,
            "unsupported-decoration",
            "`:::class` and `::icon(…)` lines are not supported on a Kanban board.",
        );
    }
    let mut i = start;
    let mut id = None;
    if Delim::at(rest).is_none() {
        let end = rest.find(ends_bare).unwrap_or(rest.len());
        let text = rest[..end].trim_end();
        if text.is_empty() {
            let shown: String = rest.chars().take(1).collect();
            return err(
                start..(start + shown.len()).max(start + 1).min(src.len()),
                "bad-node",
                format!("Expected a column or task here, found `{shown}`."),
            );
        }
        if starts_with_header_word(text) {
            return err(
                start..start + text.len(),
                "reserved-word",
                "`kanban` is the diagram keyword and cannot start an id or a title.",
            );
        }
        id = Some((text.to_owned(), start..start + text.len()));
        i = start + end;
    }
    let mut parsed = Parsed {
        end: id.as_ref().map_or(start, |(_, s)| s.end),
        id,
        title: None,
        delim: Delim::Square,
        shape: None,
        meta: None,
    };
    if let Some((d, open_len)) = Delim::at(src.get(i..).unwrap_or("")) {
        let open_start = i;
        i += open_len;
        let (title, span, after) = lex_title(src, i, open_start)?;
        match closer_len(src.get(after..).unwrap_or("")) {
            Some(n) => i = after + n,
            None => {
                return err(
                    after..(after + 1).min(src.len()).max(after),
                    "bad-node",
                    "Expected the closing bracket after the title. A title with `(`, `)`, `]` or \
                     `}` must be written in double quotes.",
                )
            }
        }
        parsed.delim = d;
        parsed.title = Some((title, span));
        parsed.shape = Some(open_start..i);
        parsed.end = i;
    }
    if src.get(i..).is_some_and(|r| r.starts_with("@{")) {
        let (entries, span, flow) = lex_meta(src, i)?;
        parsed.end = span.end;
        parsed.meta = Some((entries, span, flow));
    }
    let tail_end = line_end(src, parsed.end);
    let tail = src.get(parsed.end..tail_end).unwrap_or("").trim();
    if !tail.is_empty() && !tail.starts_with("%%") {
        return err(
            parsed.end..tail_end,
            "unexpected-text",
            format!("Unexpected `{tail}` after the statement. A `@{{ … }}` block must follow the closing bracket directly."),
        );
    }
    Ok(parsed)
}

/// The title that starts at `i` (after the opening delimiter): its text, the span between the
/// delimiters, and the position after it.
fn lex_title(src: &str, i: usize, open_start: usize) -> Result<(String, Span, usize), StmtError> {
    let r = src.get(i..).unwrap_or("");
    let eol = r.find(['\n', '\r']).unwrap_or(r.len());
    if r.starts_with('"') {
        let Some(q) = r[1..eol].find('"') else {
            return err(
                open_start..i + eol,
                "unterminated-title",
                "The quoted title is missing its closing `\"`.",
            );
        };
        let text = &r[1..1 + q];
        if text.is_empty() {
            return err(open_start..i + q + 2, "empty-title", "A title cannot be empty.");
        }
        return Ok((text.to_owned(), i..i + q + 2, i + q + 2));
    }
    let end = r
        .find([')', ']', '(', '}', '\n', '\r'])
        .unwrap_or(r.len());
    let raw = &r[..end];
    let text = raw.trim();
    if text.is_empty() {
        return err(open_start..i + end, "empty-title", "A title cannot be empty.");
    }
    let lead = raw.len() - raw.trim_start().len();
    Ok((
        text.to_owned(),
        i + lead..i + lead + text.len(),
        i + end,
    ))
}

/// Read the `@{ … }` block at `at`: flow style through the shared reader, else the block style
/// (one `key: value` per line).
fn lex_meta(src: &str, at: usize) -> Result<MetaBlock, StmtError> {
    let (entries, span, flow) = match parse_meta(src, at) {
        // Block style (one `key: value` per line) reads as one long value in the flow reader.
        Ok(m) if m.entries.iter().any(|e| e.value.contains('\n')) => match block_meta(src, at) {
            Some((entries, span)) => (entries, span, false),
            None => {
                return err(
                    m.span,
                    "bad-metadata",
                    "Separate the entries of the metadata block with commas or put one per line.",
                )
            }
        },
        Ok(m) => {
            let entries = m
                .entries
                .iter()
                .map(|e| (e.key.clone(), e.value.clone()))
                .collect();
            (entries, m.span, true)
        }
        Err(e) => match block_meta(src, at) {
            Some((entries, span)) => (entries, span, false),
            None => {
                let kind = e.kind;
                let at_err = e.pos.min(src.len());
                let end = if kind == MetaErrorKind::NotMeta {
                    at + 2
                } else {
                    (at_err + 1).min(src.len())
                };
                return err(at..end.max(at + 1), "bad-metadata", e.message());
            }
        },
    };
    let mut seen: Vec<&str> = Vec::new();
    for (k, v) in &entries {
        if seen.contains(&k.as_str()) {
            return err(
                span,
                "duplicate-meta-key",
                format!("The key `{k}` appears twice in the metadata block."),
            );
        }
        seen.push(k);
        if k == "shape" && (v.to_lowercase() != *v || v.contains('_')) {
            return err(
                span,
                "bad-meta-shape",
                format!("No such shape: {v}. Shape names should be lowercase."),
            );
        }
    }
    Ok((entries, span, flow))
}

/// Block-style metadata: `@{` newline, one `key: value` per line, `}`.
fn block_meta(src: &str, at: usize) -> Option<(Vec<(String, String)>, Span)> {
    let body = src.get(at + 2..)?;
    let mut quote: Option<char> = None;
    let mut close = None;
    for (i, c) in body.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, '}') => {
                close = Some(i);
                break;
            }
            _ => {}
        }
    }
    let inner = &body[..close?];
    if !inner.contains('\n') {
        return None;
    }
    let mut entries = Vec::new();
    for line in inner.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once(':')?;
        let (k, v) = (unquote(k.trim()), unquote(v.trim()));
        if k.is_empty() {
            return None;
        }
        entries.push((k, v));
    }
    Some((entries, at..at + 2 + close? + 1))
}

fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    if b.len() >= 2 && b[0] == b'\'' && b[b.len() - 1] == b'\'' {
        s[1..s.len() - 1].replace("''", "'")
    } else if b.len() >= 2 && b[0] == b'"' && b[b.len() - 1] == b'"' {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> Parsed {
        parse_node(s, 0).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    fn code(s: &str) -> &'static str {
        parse_node(s, 0).expect_err(s).code
    }

    #[test]
    fn forms() {
        let p = ok("id[Title]");
        assert_eq!(p.id.unwrap().0, "id");
        assert_eq!(p.title.unwrap().0, "Title");
        let p = ok("[Only title]");
        assert!(p.id.is_none());
        let p = ok("Ready for deploy");
        assert_eq!(p.id.unwrap().0, "Ready for deploy");
        assert!(p.title.is_none());
        let p = ok("t[\"Fix (urgent)\"]@{ ticket: X, priority: 'Very High' }");
        assert_eq!(p.title.unwrap().0, "Fix (urgent)");
        let (entries, _, flow) = p.meta.unwrap();
        assert!(flow);
        assert_eq!(entries[1], ("priority".to_owned(), "Very High".to_owned()));
        let p = ok("t((Round))");
        assert_eq!(p.delim, Delim::Circle);
        let p = ok("t[T] %% note");
        assert_eq!(p.end, 4);
    }

    #[test]
    fn what_mermaid_rejects() {
        assert_eq!(code("t[]"), "empty-title");
        assert_eq!(code("t[\"\"]"), "empty-title");
        assert_eq!(code("t[Fix (urgent)]"), "bad-node");
        assert_eq!(code("t[T] @{ ticket: X }"), "unexpected-text");
        assert_eq!(code("t[T]:::c"), "unexpected-text");
        assert_eq!(code("t[T] trailing"), "unexpected-text");
        assert_eq!(code("kanban[T]"), "reserved-word");
        assert_eq!(code("t[T]@{ a: 1, a: 2 }"), "duplicate-meta-key");
        assert_eq!(code("t[T]@{ shape: Rect }"), "bad-meta-shape");
        assert_eq!(code("t[T"), "bad-node");
        assert_eq!(code(":::c"), "unsupported-decoration");
        assert_eq!(code(")"), "bad-node");
        assert_eq!(code("t[\"A\" x]"), "bad-node");
    }

    #[test]
    fn block_style_metadata() {
        let s = "t[T]@{\n  ticket: X\n  priority: 'High'\n}";
        let (entries, span, flow) = ok(s).meta.unwrap();
        assert!(!flow);
        assert_eq!(span, 4..s.len());
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].1, "High");
    }

    #[test]
    fn never_panics_on_prefixes() {
        let s = "t[\"é (x)\"]@{ ticket: 'é', a: \"b\" }";
        for (i, _) in s.char_indices() {
            let _ = parse_node(&s[..i], 0);
        }
    }
}

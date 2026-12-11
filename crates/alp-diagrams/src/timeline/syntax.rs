//! Lexical rules of the Timeline grammar (Mermaid 12.3, checked against the pinned `mmdc`).
//!
//! Mermaid lexes every line on its own and ignores indentation:
//!
//! - `title <text>` and `section <name>` (keywords in any case, one whitespace character after
//!   the keyword, the rest of the line is the text; a section name cannot hold `:`);
//! - a period `[^#:\n]+`: any text up to a `#` (which starts a comment) or a `:`;
//! - an event `: <text>`: a colon, one whitespace character, then text up to the next colon that
//!   is followed by whitespace. A colon followed by a non-space (`http://x`) belongs to the text;
//! - a line may hold a period and any number of events; a line that starts with `:` adds events
//!   to the previous period;
//! - lines starting with `%` (not `%{`), `%%` or `#` are comments.

use alp_mermaid_common::diag::Span;

/// Words a period cannot start with: the lexer reads the line as another statement.
const KEYWORDS: [&str; 2] = ["title", "section"];

/// The direction word of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Periods run left to right (the default).
    Lr,
    /// Periods run top to bottom.
    Td,
}

impl Dir {
    /// The word as written in the header.
    pub fn word(self) -> &'static str {
        match self {
            Dir::Lr => "LR",
            Dir::Td => "TD",
        }
    }
}

/// True when `s` starts with `kw`, ignoring ASCII case.
pub fn starts_ci(s: &str, kw: &str) -> bool {
    s.len() >= kw.len()
        && s.as_bytes()[..kw.len()].eq_ignore_ascii_case(kw.as_bytes())
        && s.is_char_boundary(kw.len())
}

/// For a statement `kw <text>` (the keyword in any case, then one whitespace character), the
/// offset where the text starts. `kw` alone, or followed by nothing but spaces, gives `Some` of
/// the line length: the text is empty.
pub fn keyword_stmt(content: &str, kw: &str) -> Option<usize> {
    if !starts_ci(content, kw) {
        return None;
    }
    let rest = &content[kw.len()..];
    match rest.chars().next() {
        None => Some(content.len()),
        Some(c) if c == ' ' || c == '\t' => Some(kw.len() + 1),
        _ => None,
    }
}

/// True when the line starts a second `timeline` header (the lexer reads the word with a word
/// boundary, so `timeline of events` is not a period).
pub fn is_header_word(content: &str) -> bool {
    starts_ci(content, "timeline")
        && !content[8..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// `accTitle: text` or `accDescr: text` (single line), or `accDescr {`. Returns whether the
/// statement is the block form, if `content` is one.
pub fn accessibility(content: &str) -> Option<bool> {
    for kw in ["accTitle", "accDescr"] {
        if !starts_ci(content, kw) {
            continue;
        }
        let rest = content[kw.len()..].trim_start();
        if rest.starts_with(':') {
            return Some(false);
        }
        if kw == "accDescr" && rest.starts_with('{') {
            return Some(true);
        }
    }
    None
}

/// A comment line: `%%`, `%` not followed by `{`, or `#`.
pub fn is_comment(content: &str) -> bool {
    (content.starts_with('%') && !content.starts_with("%{")) || content.starts_with('#')
}

/// One event found on a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEvent {
    /// Offset of the colon in the line.
    pub colon: usize,
    /// The trimmed text.
    pub text: Span,
}

/// Why a line's events did not lex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventError {
    /// Where.
    pub at: usize,
    /// Stable code.
    pub code: &'static str,
    /// Message.
    pub message: &'static str,
}

/// Lex the events of `line` (no terminator, no trailing blanks) from the colon at `from`.
pub fn scan_events(line: &str, from: usize) -> Result<Vec<RawEvent>, EventError> {
    let mut out = Vec::new();
    let mut i = from;
    loop {
        let after = line.get(i + 1..).and_then(|r| r.chars().next());
        let Some(ws) = after.filter(|c| c.is_whitespace()) else {
            return Err(EventError {
                at: i,
                code: "bad-event",
                message: "An event is `: ` followed by text; write a space after the colon and \
                          some text after it.",
            });
        };
        let start = i + 1 + ws.len_utf8();
        let mut stop = None;
        for (k, c) in line[start..].char_indices() {
            if c != ':' {
                continue;
            }
            let next = line[start + k + 1..].chars().next();
            if next.is_none_or(char::is_whitespace) {
                stop = Some(start + k);
                break;
            }
        }
        let end = stop.unwrap_or(line.len());
        let raw = &line[start..end];
        let text = raw.trim();
        if text.is_empty() {
            return Err(EventError {
                at: i,
                code: "empty-event",
                message: "An event needs text after `: `.",
            });
        }
        let ts = start + (raw.len() - raw.trim_start().len());
        out.push(RawEvent {
            colon: i,
            text: ts..ts + text.len(),
        });
        match stop {
            Some(k) => i = k,
            None => return Ok(out),
        }
    }
}

/// `text` as one line: line breaks become spaces, ends trimmed.
pub fn flatten(text: &str) -> String {
    text.split(['\n', '\r'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first word of `s` for keyword checks (up to whitespace, `:` or `{`).
fn first_word(s: &str) -> &str {
    s.split(|c: char| c.is_whitespace() || c == ':' || c == '{')
        .next()
        .unwrap_or("")
}

/// Why `text` cannot be a period, or `None` when it can.
pub fn period_problem(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Some("A time period cannot be empty.");
    }
    if t.contains(['\n', '\r']) {
        return Some("A time period is one line.");
    }
    if t.contains(['#', ':']) {
        return Some("A time period cannot contain `#` or `:`.");
    }
    if t.starts_with('%') {
        return Some("A time period cannot start with `%`.");
    }
    let w = first_word(t);
    if KEYWORDS.iter().any(|k| w.eq_ignore_ascii_case(k))
        || w.eq_ignore_ascii_case("accTitle")
        || w.eq_ignore_ascii_case("accDescr")
        || is_header_word(t)
    {
        return Some("A time period cannot start with `title`, `section`, `timeline` or `acc…`.");
    }
    None
}

/// Why `text` cannot be a section name, or `None`.
pub fn section_problem(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        Some("A section needs a name.")
    } else if t.contains(['\n', '\r', ':']) {
        Some("A section name is one line and cannot contain `:`.")
    } else {
        None
    }
}

/// Why `text` cannot be an event, or `None`.
pub fn event_problem(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Some("An event cannot be empty.");
    }
    if t.contains(['\n', '\r']) {
        return Some("An event is one line.");
    }
    let bytes = t.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b':' && t[i + 1..].chars().next().is_none_or(char::is_whitespace) {
            return Some("An event cannot contain `: ` or end with a colon.");
        }
    }
    None
}

/// The lines of a label as Mermaid draws it: split at `<br>`, `<br/>` and `<br />`.
pub fn split_br(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let tail = &rest[i..];
        let br = starts_ci(tail, "<br")
            .then(|| tail[3..].trim_start_matches([' ', '\t']))
            .and_then(|t| {
                t.strip_prefix("/>")
                    .or_else(|| t.strip_prefix('>'))
                    .map(|after| tail.len() - after.len())
            });
        match br {
            Some(n) => {
                cur.push_str(&rest[..i]);
                out.push(std::mem::take(&mut cur).trim().to_owned());
                rest = &rest[i + n..];
            }
            None => {
                cur.push_str(&rest[..=i]);
                rest = &rest[i + 1..];
            }
        }
    }
    cur.push_str(rest);
    out.push(cur.trim().to_owned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_split_at_colon_space_only() {
        let l = "2002 : see http://x.y : second";
        let ev = scan_events(l, 5).unwrap();
        assert_eq!(ev.len(), 2);
        assert_eq!(&l[ev[0].text.clone()], "see http://x.y");
        assert_eq!(&l[ev[1].text.clone()], "second");
    }

    #[test]
    fn bad_events_are_errors() {
        for (l, code) in [
            ("a : x :", "bad-event"),
            ("a :", "bad-event"),
            ("a :x", "bad-event"),
            ("a : : b", "empty-event"),
            ("a : x : : y", "empty-event"),
        ] {
            let i = l.find(':').unwrap();
            assert_eq!(scan_events(l, i).unwrap_err().code, code, "{l}");
        }
    }

    #[test]
    fn keywords_need_one_whitespace() {
        assert_eq!(keyword_stmt("title X", "title"), Some(6));
        assert_eq!(keyword_stmt("TITLE X", "title"), Some(6));
        assert_eq!(keyword_stmt("title", "title"), Some(5));
        assert_eq!(keyword_stmt("sectional", "section"), None);
    }

    #[test]
    fn br_splits_lines() {
        assert_eq!(split_br("a<br>b <br/> c<BR />d"), ["a", "b", "c", "d"]);
        assert_eq!(split_br("a < b"), ["a < b"]);
    }

    #[test]
    fn period_rules() {
        assert!(period_problem("2002").is_none());
        assert!(period_problem("sectional").is_none());
        assert!(period_problem("Title page").is_some());
        assert!(period_problem("timeline of x").is_some());
        assert!(period_problem("a#b").is_some());
        assert!(period_problem("a:b").is_some());
        assert!(event_problem("http://x").is_none());
        assert!(event_problem("a: b").is_some());
    }
}

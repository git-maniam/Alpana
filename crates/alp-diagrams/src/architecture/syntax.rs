//! Words and token shapes of `architecture-beta` (Mermaid 12.3 Langium grammar, spec
//! `docs/ENTERPRISE_HLD_SPEC.md` §2.4 and §4.1).
//!
//! ```text
//! Group:     'group' ID ARCH_ICON? ARCH_TITLE? ('in' ID)?
//! Service:   'service' ID (STRING | ARCH_ICON)? ARCH_TITLE? ('in' ID)?
//! Junction:  'junction' ID ('in' ID)?
//! Edge:      ID '{group}'? ':' DIR '<'? ('--' | '-' ARCH_TITLE '-') '>'? DIR ':' ID '{group}'?
//! Alignment: 'align' ('row' | 'column') ID ID+
//! ID         [\w]([-\w]*\w)?          ARCH_ICON  \([\w-:]+\)
//! ARCH_TITLE \[(?:"([^"\\]|\\.)*"|'([^'\\]|\\.)*'|[^\[\]\r\n]+)\]
//! ```

/// The diagram header.
pub const HEADER: &str = "architecture-beta";

/// Icons Mermaid draws without a registered pack (`architectureIcons.ts`).
pub const BUILTIN_ICONS: &[&str] = &[
    "database", "server", "disk", "internet", "cloud", "unknown", "blank",
];

/// Words that cannot be element ids: they lex as keywords or ports.
pub const RESERVED: &[&str] = &[
    "group", "service", "junction", "in", "align", "row", "column", "L", "R", "T", "B",
];

/// Largest id, icon or title, in bytes.
pub const MAX_VALUE: usize = 4096;

/// A side of a service or junction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Port {
    L,
    R,
    T,
    B,
}

impl Port {
    pub fn parse(c: u8) -> Option<Port> {
        match c {
            b'L' => Some(Port::L),
            b'R' => Some(Port::R),
            b'T' => Some(Port::T),
            b'B' => Some(Port::B),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Port::L => "L",
            Port::R => "R",
            Port::T => "T",
            Port::B => "B",
        }
    }
}

/// `align row` or `align column`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignDir {
    Row,
    Column,
}

impl AlignDir {
    pub fn as_str(self) -> &'static str {
        match self {
            AlignDir::Row => "row",
            AlignDir::Column => "column",
        }
    }
}

/// `\w` of JavaScript regular expressions (ASCII only).
pub fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Length of the `ID` token at the start of `s` (`[\w]([-\w]*\w)?`), 0 if there is none.
pub fn id_len(s: &str) -> usize {
    let b = s.as_bytes();
    if b.first().is_none_or(|c| !is_word(*c)) {
        return 0;
    }
    let run = b.iter().take_while(|c| is_word(**c) || **c == b'-').count();
    // Backtrack over trailing dashes: an id cannot end with one.
    let mut n = run;
    while n > 1 && b[n - 1] == b'-' {
        n -= 1;
    }
    n
}

/// Length of the `ARCH_ICON` token at the start of `s`, 0 if there is none.
pub fn icon_len(s: &str) -> usize {
    let b = s.as_bytes();
    if b.first() != Some(&b'(') {
        return 0;
    }
    let n = b[1..]
        .iter()
        .take_while(|c| is_word(**c) || **c == b'-' || **c == b':')
        .count();
    if n > 0 && b.get(1 + n) == Some(&b')') {
        n + 2
    } else {
        0
    }
}

/// Length of a quoted token (`"…"` or `'…'` with backslash escapes) at the start of `s`.
pub fn quoted_len(s: &str) -> usize {
    let b = s.as_bytes();
    let Some(&q) = b.first().filter(|c| **c == b'"' || **c == b'\'') else {
        return 0;
    };
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\\' if i + 1 < b.len() && b[i + 1] != b'\n' && b[i + 1] != b'\r' => i += 2,
            b'\n' | b'\r' if q == b'\'' || q == b'"' => {
                // The JS character classes allow line breaks in strings, but a statement ends at
                // the line: treat an unterminated string as no string.
                return 0;
            }
            c if c == q => return i + 1,
            _ => i += 1,
        }
    }
    0
}

/// Length of the `ARCH_TITLE` token at the start of `s`, 0 if there is none.
pub fn title_len(s: &str) -> usize {
    let b = s.as_bytes();
    if b.first() != Some(&b'[') {
        return 0;
    }
    let rest = &s[1..];
    // Quoted alternatives come first in the regex.
    let q = quoted_len(rest);
    if q > 0 && rest.as_bytes().get(q) == Some(&b']') {
        return q + 2;
    }
    let n = rest
        .bytes()
        .take_while(|c| !matches!(c, b'[' | b']' | b'\r' | b'\n'))
        .count();
    if n > 0 && rest.as_bytes().get(n) == Some(&b']') {
        n + 2
    } else {
        0
    }
}

/// The value of an `ARCH_TITLE` token, as Mermaid's value converter computes it: brackets off,
/// trimmed, matching outer quotes off with `\"` and `\'` unescaped, trimmed again.
pub fn title_value(token: &str) -> String {
    let inner = token
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(token)
        .trim();
    let quoted = inner.len() >= 2
        && ((inner.starts_with('"') && inner.ends_with('"'))
            || (inner.starts_with('\'') && inner.ends_with('\'')));
    if quoted {
        inner[1..inner.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\'", "'")
            .trim()
            .to_owned()
    } else {
        inner.to_owned()
    }
}

/// The canonical `[title]` for `text`: bare when that reads back unchanged, else double-quoted.
pub fn title_token(text: &str) -> String {
    let bare_ok = !text.is_empty()
        && text.trim() == text
        && !text.contains(['[', ']', '\r', '\n'])
        && !(text.starts_with(['"', '\'']) && text.ends_with(['"', '\'']));
    if bare_ok {
        format!("[{text}]")
    } else {
        format!("[\"{}\"]", text.replace('"', "\\\""))
    }
}

/// Why Mermaid 12.3's lexer splits an id that the `ID` terminal alone would accept, if it does
/// (checked with `mmdc`): the port terminal `L|R|T|B` comes before `ID`, so `Lambda` lexes as
/// `L` + `ambda`, and the `TITLE` terminal matches the start of `titled`.
pub fn id_lex_problem(id: &str) -> Option<&'static str> {
    if id.len() > 1 && matches!(id.as_bytes()[0], b'L' | b'R' | b'T' | b'B') {
        return Some("Mermaid reads a leading capital L, R, T or B as a side; start the id with another letter or a lower-case one.");
    }
    if id.starts_with("title") {
        return Some("Mermaid reads an id starting with `title` as a diagram title.");
    }
    None
}

/// True when `id` can be written as an element id (used by the edit planner, step 4).
#[allow(dead_code)]
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id_len(id) == id.len() && !RESERVED.contains(&id) && id_lex_problem(id).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(id_len("db1:L"), 3);
        assert_eq!(id_len("src-a-- x"), 5);
        assert_eq!(id_len("a-"), 1);
        assert_eq!(id_len("-a"), 0);
        assert!(is_valid_id("api_gw-2"));
        assert!(!is_valid_id("in"));
        assert!(!is_valid_id("a b"));
    }

    #[test]
    fn icons() {
        assert_eq!(icon_len("(aws:arch-amazon-ec2)[x]"), 21);
        assert_eq!(icon_len("(cloud)"), 7);
        assert_eq!(icon_len("()"), 0);
        assert_eq!(icon_len("(a b)"), 0);
    }

    #[test]
    fn titles() {
        assert_eq!(title_len("[API Gateway] in x"), 13);
        assert_eq!(title_len("[\"a ] b\"]"), 9);
        assert_eq!(title_len("[]"), 0);
        assert_eq!(title_value("[ API ]"), "API");
        assert_eq!(title_value("[\"say \\\"hi\\\"\"]"), "say \"hi\"");
        assert_eq!(title_value("['x']"), "x");
        for t in ["API", "a ] b", " padded", "\"q\"", "it's", "x\\y"] {
            let tok = title_token(t);
            assert_eq!(title_len(&tok), tok.len(), "{tok}");
            let expect = t.trim();
            assert_eq!(title_value(&tok), expect, "{tok}");
        }
    }
}

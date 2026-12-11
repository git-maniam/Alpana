//! Low-level scanning for the flowchart parser: ids, edge operators, strings and `@{ }` blocks.
//!
//! These are pure functions over `&str` and byte offsets. They never panic, never recurse and
//! never look past what they are asked to scan, so the parser stays linear on hostile input. The
//! rules follow Mermaid's own lexer (`flow.jison`): where Mermaid is quirky (a start marker `o`
//! glued to the dashes, ids that contain `-` or `=`) the quirk is reproduced on purpose.

use super::model::{LineStyle, Marker};

/// Characters Mermaid allows in an id besides letters and digits (`-` and `=` have extra rules).
const ID_PUNCT: &[char] = &[
    '!', '#', '$', '%', '\'', '*', '+', '.', '`', '?', '\\', '/', '_',
];

/// True for the horizontal whitespace the parser skips inside a line (not a line break).
pub fn is_inline_ws(c: char) -> bool {
    c != '\n' && c.is_whitespace()
}

/// Skip inline whitespace from `pos`. A `\r` directly before `\n` is a line break and stops it.
pub fn skip_ws(src: &str, mut pos: usize) -> usize {
    let b = src.as_bytes();
    while pos < b.len() {
        match b[pos] {
            b' ' | b'\t' => pos += 1,
            b'\r' => {
                if b.get(pos + 1) == Some(&b'\n') {
                    break;
                }
                pos += 1;
            }
            b'\n' => break,
            x if x < 0x80 => break,
            _ => {
                let c = src[pos..].chars().next().unwrap_or('a');
                if is_inline_ws(c) {
                    pos += c.len_utf8();
                } else {
                    break;
                }
            }
        }
    }
    pos
}

/// End of the line that contains `pos`: the offset of its `\n` (excluding a `\r` before it), or
/// the end of the text.
pub fn line_end(src: &str, pos: usize) -> usize {
    let rest = &src[pos.min(src.len())..];
    match rest.find('\n') {
        Some(i) => {
            let end = pos + i;
            if end > pos && src.as_bytes()[end - 1] == b'\r' {
                end - 1
            } else {
                end
            }
        }
        None => src.len(),
    }
}

fn char_at(src: &str, pos: usize) -> Option<char> {
    src.get(pos..).and_then(|s| s.chars().next())
}

/// True when `c` can be part of an id at all (the `-` and `=` lookahead rules are applied by
/// [`id_end`]).
fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || ID_PUNCT.contains(&c) || (!c.is_ascii() && c.is_alphanumeric())
}

/// The end of the id starting at `pos` (`pos` itself when there is none).
///
/// Mermaid's `NODE_STRING`: letters, digits, `!#$%'*+.`?\/_`, a `-` not followed by `>`, `-` or
/// `.`, and a `=` not followed by `=`. `&` and `"` never belong to an id. A `%%` pair ends it
/// (comment).
pub fn id_end(src: &str, pos: usize) -> usize {
    let mut i = pos;
    while let Some(c) = char_at(src, i) {
        let ok = match c {
            '-' => !matches!(
                char_at(src, i + 1),
                None | Some('>') | Some('-') | Some('.')
            ),
            '=' => char_at(src, i + 1) != Some('='),
            '%' => char_at(src, i + 1) != Some('%'),
            _ => is_id_char(c),
        };
        if !ok {
            break;
        }
        i += c.len_utf8();
    }
    i
}

/// True when the text at `pos` starts with `kw` followed by whitespace, the end of the text, a
/// `;` or (for keywords that take none) a line break.
pub fn keyword_at(src: &str, pos: usize, kw: &str) -> bool {
    match src.get(pos..) {
        Some(rest) if rest.starts_with(kw) => match rest[kw.len()..].chars().next() {
            None => true,
            Some(c) => c.is_whitespace() || c == ';',
        },
        _ => false,
    }
}

// ---- edge operators -----------------------------------------------------------------------

/// A complete edge operator found by [`match_link`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkTok {
    /// Length in bytes.
    pub len: usize,
    /// Line style.
    pub line: LineStyle,
    /// Marker at the start (`<`, `o`, `x`).
    pub start: Marker,
    /// Marker at the end (`>`, `o`, `x`).
    pub end: Marker,
    /// Minimum length (1 for `-->`).
    pub min_len: u32,
    /// Byte offset (relative to the token start) of the end marker character when the operator
    /// ends in `o` or `x`.
    pub marker_char_at: Option<usize>,
}

/// The family an inline label (`-- text -->`) belongs to; its end operator must match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// `--`.
    Solid,
    /// `==`.
    Thick,
    /// `-.`.
    Dotted,
}

/// An operator that opens an inline label (`--`, `==`, `-.`) with its optional start marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartLink {
    /// Length in bytes (marker included, trailing whitespace not).
    pub len: usize,
    /// Which family.
    pub family: Family,
    /// Start marker.
    pub start: Marker,
}

fn start_marker(c: u8) -> Option<Marker> {
    match c {
        b'<' => Some(Marker::Arrow),
        b'o' => Some(Marker::Circle),
        b'x' => Some(Marker::Cross),
        _ => None,
    }
}

fn end_marker(c: u8) -> Option<Marker> {
    match c {
        b'>' => Some(Marker::Arrow),
        b'o' => Some(Marker::Circle),
        b'x' => Some(Marker::Cross),
        _ => None,
    }
}

/// Match `[xo<]?<c><c>+[<c>xo>]` (solid with `-`, thick with `=`).
fn match_run(b: &[u8], pos: usize, c: u8, line: LineStyle) -> Option<LinkTok> {
    let mut i = pos;
    let start = b.get(i).and_then(|&x| start_marker(x));
    if start.is_some() {
        i += 1;
    }
    let run_start = i;
    while b.get(i) == Some(&c) {
        i += 1;
    }
    let d = i - run_start;
    if d < 2 {
        return None;
    }
    match b.get(i).and_then(|&x| end_marker(x)) {
        Some(end) => Some(LinkTok {
            len: i + 1 - pos,
            line,
            start: start.unwrap_or(Marker::None),
            end,
            min_len: (d - 1) as u32,
            marker_char_at: matches!(end, Marker::Circle | Marker::Cross).then_some(i - pos),
        }),
        None if d >= 3 => Some(LinkTok {
            len: i - pos,
            line,
            start: start.unwrap_or(Marker::None),
            end: Marker::None,
            min_len: (d - 2) as u32,
            marker_char_at: None,
        }),
        None => None,
    }
}

/// Match `[xo<]?-?\.+-[xo>]?`.
fn match_dotted(b: &[u8], pos: usize) -> Option<LinkTok> {
    let mut i = pos;
    let start = b.get(i).and_then(|&x| start_marker(x));
    if start.is_some() {
        i += 1;
    }
    if b.get(i) == Some(&b'-') {
        i += 1;
    }
    let dots_start = i;
    while b.get(i) == Some(&b'.') {
        i += 1;
    }
    let dots = i - dots_start;
    if dots == 0 || b.get(i) != Some(&b'-') {
        return None;
    }
    i += 1;
    let (end, marker_char_at) = match b.get(i).and_then(|&x| end_marker(x)) {
        Some(m) => {
            let at = i - pos;
            i += 1;
            (m, matches!(m, Marker::Circle | Marker::Cross).then_some(at))
        }
        None => (Marker::None, None),
    };
    Some(LinkTok {
        len: i - pos,
        line: LineStyle::Dotted,
        start: start.unwrap_or(Marker::None),
        end,
        min_len: dots as u32,
        marker_char_at,
    })
}

/// Match `~~~+`.
fn match_invisible(b: &[u8], pos: usize) -> Option<LinkTok> {
    let mut i = pos;
    while b.get(i) == Some(&b'~') {
        i += 1;
    }
    let n = i - pos;
    (n >= 3).then(|| LinkTok {
        len: n,
        line: LineStyle::Invisible,
        start: Marker::None,
        end: Marker::None,
        min_len: (n - 2) as u32,
        marker_char_at: None,
    })
}

/// A complete operator at `pos`: solid, thick, dotted or invisible (Mermaid tries them in this
/// order).
pub fn match_link(src: &str, pos: usize) -> Option<LinkTok> {
    let b = src.as_bytes();
    match_run(b, pos, b'-', LineStyle::Solid)
        .or_else(|| match_run(b, pos, b'=', LineStyle::Thick))
        .or_else(|| match_dotted(b, pos))
        .or_else(|| match_invisible(b, pos))
}

/// The operator that closes an inline label of `family`.
pub fn match_end_link(src: &str, pos: usize, family: Family) -> Option<LinkTok> {
    let b = src.as_bytes();
    match family {
        Family::Solid => match_run(b, pos, b'-', LineStyle::Solid),
        Family::Thick => match_run(b, pos, b'=', LineStyle::Thick),
        Family::Dotted => match_dotted(b, pos),
    }
}

/// An operator that opens an inline label: `[xo<]?--`, `[xo<]?==` or `[xo<]?-.`.
pub fn match_start_link(src: &str, pos: usize) -> Option<StartLink> {
    let b = src.as_bytes();
    let mut i = pos;
    let start = b.get(i).and_then(|&x| start_marker(x));
    if start.is_some() {
        i += 1;
    }
    let family = match (b.get(i), b.get(i + 1)) {
        (Some(b'-'), Some(b'-')) => Family::Solid,
        (Some(b'='), Some(b'=')) => Family::Thick,
        (Some(b'-'), Some(b'.')) => Family::Dotted,
        _ => return None,
    };
    Some(StartLink {
        len: i + 2 - pos,
        family,
        start: start.unwrap_or(Marker::None),
    })
}

/// Result of [`scan_edge_text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeText {
    /// End of the text (before the whitespace that precedes the end operator).
    pub text_end: usize,
    /// Start of the end operator token.
    pub link_at: usize,
    /// The end operator.
    pub link: LinkTok,
}

/// Find the end operator of an inline label starting at `from`, on the same line. Quoted strings
/// are skipped. `None` when the line has no such operator or a quote is not closed.
pub fn scan_edge_text(src: &str, from: usize, family: Family) -> Option<EdgeText> {
    let end = line_end(src, from);
    let mut i = from;
    let mut prev_ws = false;
    while i < end {
        let c = char_at(src, i)?;
        if c == '"' {
            let close = src[i + 1..end].find('"')?;
            i += close + 2;
            prev_ws = false;
            continue;
        }
        if !prev_ws {
            let j = skip_ws(src, i);
            if let Some(link) = match_end_link(src, j, family) {
                return Some(EdgeText {
                    text_end: i,
                    link_at: j,
                    link,
                });
            }
        }
        prev_ws = is_inline_ws(c);
        i += c.len_utf8();
    }
    None
}

/// Find an edge id before an operator at `pos`: a run of non-space, non-quote characters ending
/// in `@` where the `@` is not followed by `{` or `"` and a link starts right after it.
/// Returns `(id_end, link_start)`.
pub fn scan_edge_id(src: &str, pos: usize) -> Option<(usize, usize)> {
    let mut end = pos;
    for (i, c) in src[pos..].char_indices() {
        if c.is_whitespace() || c == '"' {
            break;
        }
        end = pos + i + c.len_utf8();
        if end - pos > 4096 {
            return None;
        }
    }
    let run = &src[pos..end];
    // Greedy match: the last `@` that satisfies the lookahead.
    let mut candidates: Vec<usize> = run.match_indices('@').map(|(i, _)| i).collect();
    while let Some(at) = candidates.pop() {
        if at == 0 {
            continue;
        }
        let after = pos + at + 1;
        if matches!(char_at(src, after), None | Some('{') | Some('"')) {
            continue;
        }
        if match_link(src, after).is_some() || match_start_link(src, after).is_some() {
            return Some((pos + at, after));
        }
    }
    None
}

// ---- strings and blocks ----------------------------------------------------------------------

/// The offset just after the closing `"` of the string that opens at `pos`, or `None`.
pub fn scan_string(src: &str, pos: usize) -> Option<usize> {
    debug_assert_eq!(src.as_bytes().get(pos), Some(&b'"'));
    src[pos + 1..].find('"').map(|i| pos + 1 + i + 1)
}

/// Characters that end plain label text (Mermaid's `text` state).
pub fn is_text_stop(c: char) -> bool {
    matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | '|' | '"')
}

/// One `key: value` entry of an `@{ }` block with absolute offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    /// The key.
    pub key: String,
    /// Key span.
    pub key_span: std::ops::Range<usize>,
    /// Value text without quotes.
    pub value: String,
    /// Value span (quotes included).
    pub value_span: std::ops::Range<usize>,
    /// Quoted in the source.
    pub quoted: bool,
}

/// A parsed `@{ … }` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawBlock {
    /// End offset (just past `}`).
    pub end: usize,
    /// The entries.
    pub entries: Vec<RawEntry>,
}

/// Why an `@{ }` block could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockError {
    /// Offset of the problem.
    pub at: usize,
    /// Message.
    pub message: String,
}

fn is_key_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == '.'
}

/// Read an `@{ … }` block whose `@` is at `pos`. Entries are separated by commas or line breaks;
/// values are `"…"`, `'…'` or bare text up to the next comma, line break or `}`.
pub fn scan_block(src: &str, pos: usize) -> Result<RawBlock, BlockError> {
    let err = |at: usize, m: &str| BlockError {
        at,
        message: m.to_string(),
    };
    let mut i = pos + 2; // past `@{`
    let mut entries = Vec::new();
    loop {
        // Separators.
        while let Some(c) = char_at(src, i) {
            if c.is_whitespace() || c == ',' {
                i += c.len_utf8();
            } else {
                break;
            }
        }
        match char_at(src, i) {
            None => return Err(err(src.len(), "Unterminated `@{`: expected `}`")),
            Some('}') => {
                return Ok(RawBlock {
                    end: i + 1,
                    entries,
                })
            }
            _ => {}
        }
        if entries.len() >= 256 {
            return Err(err(i, "Too many entries in `@{ }`"));
        }
        // Key.
        let key_start = i;
        while let Some(c) = char_at(src, i) {
            if is_key_char(c) {
                i += c.len_utf8();
            } else {
                break;
            }
        }
        if i == key_start {
            return Err(err(i, "Expected a key such as `shape:` inside `@{ }`"));
        }
        let key_end = i;
        i = skip_ws(src, i);
        if char_at(src, i) != Some(':') {
            return Err(err(i, "Expected `:` after the key inside `@{ }`"));
        }
        i = skip_ws(src, i + 1);
        // Value.
        let (value, v_start, v_end, quoted, next) = match char_at(src, i) {
            Some(q @ ('"' | '\'')) => {
                let mut j = i + 1;
                let close = loop {
                    match char_at(src, j) {
                        None => return Err(err(i, "Unterminated string inside `@{ }`")),
                        Some('\\') if q == '"' => {
                            j += 1 + char_at(src, j + 1).map_or(0, char::len_utf8);
                        }
                        Some(c) if c == q => {
                            if q == '\'' && char_at(src, j + 1) == Some('\'') {
                                j += 2;
                                continue;
                            }
                            break j;
                        }
                        Some(c) => j += c.len_utf8(),
                    }
                };
                let inner = &src[i + 1..close];
                let text = if q == '\'' {
                    inner.replace("''", "'")
                } else {
                    inner.replace("\\\"", "\"")
                };
                (text, i, close + 1, true, close + 1)
            }
            _ => {
                let mut j = i;
                while let Some(c) = char_at(src, j) {
                    if c == ',' || c == '}' || c == '\n' {
                        break;
                    }
                    j += c.len_utf8();
                }
                let raw = &src[i..j];
                let trimmed = raw.trim_end();
                (trimmed.to_string(), i, i + trimmed.len(), false, j)
            }
        };
        entries.push(RawEntry {
            key: src[key_start..key_end].to_string(),
            key_span: key_start..key_end,
            value,
            value_span: v_start..v_end,
            quoted,
        });
        i = next;
        if i - pos > 1_000_000 {
            return Err(err(i, "`@{ }` block is too long"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(s: &str) -> Option<LinkTok> {
        match_link(s, 0)
    }

    #[test]
    fn ids() {
        assert_eq!(id_end("A-->B", 0), 1);
        assert_eq!(id_end("A-B --> C", 0), 3);
        assert_eq!(id_end("a=b", 0), 3);
        assert_eq!(id_end("a==>b", 0), 1);
        assert_eq!(id_end("A-.->B", 0), 1);
        assert_eq!(id_end("A--->B", 0), 1);
        assert_eq!(id_end("node_1 x", 0), 6);
        assert_eq!(id_end("Büro-1", 0), "Büro-1".len());
        assert_eq!(id_end("A%%x", 0), 1);
        assert_eq!(id_end("A&B", 0), 1);
        assert_eq!(id_end("A\"", 0), 1);
        assert_eq!(id_end("A-", 0), 1);
    }

    #[test]
    fn solid_links() {
        let l = link("-->").unwrap();
        assert_eq!(
            (l.len, l.line, l.end, l.min_len),
            (3, LineStyle::Solid, Marker::Arrow, 1)
        );
        let l = link("--->").unwrap();
        assert_eq!((l.end, l.min_len), (Marker::Arrow, 2));
        let l = link("---->").unwrap();
        assert_eq!(l.min_len, 3);
        let l = link("---").unwrap();
        assert_eq!((l.len, l.end, l.min_len), (3, Marker::None, 1));
        let l = link("----").unwrap();
        assert_eq!((l.end, l.min_len), (Marker::None, 2));
        assert!(link("--").is_none());
        assert!(link("-- x").is_none());
        let l = link("--o").unwrap();
        assert_eq!((l.end, l.marker_char_at), (Marker::Circle, Some(2)));
        let l = link("--x B").unwrap();
        assert_eq!(l.end, Marker::Cross);
        let l = link("<-->").unwrap();
        assert_eq!((l.start, l.end), (Marker::Arrow, Marker::Arrow));
        let l = link("o--o").unwrap();
        assert_eq!((l.start, l.end), (Marker::Circle, Marker::Circle));
        let l = link("x--x").unwrap();
        assert_eq!((l.start, l.end), (Marker::Cross, Marker::Cross));
    }

    #[test]
    fn thick_dotted_invisible() {
        let l = link("==>").unwrap();
        assert_eq!(
            (l.line, l.end, l.min_len),
            (LineStyle::Thick, Marker::Arrow, 1)
        );
        let l = link("===").unwrap();
        assert_eq!(
            (l.line, l.end, l.min_len),
            (LineStyle::Thick, Marker::None, 1)
        );
        let l = link("====>").unwrap();
        assert_eq!(l.min_len, 3);
        let l = link("-.->").unwrap();
        assert_eq!(
            (l.line, l.end, l.min_len, l.len),
            (LineStyle::Dotted, Marker::Arrow, 1, 4)
        );
        let l = link("-.-").unwrap();
        assert_eq!((l.end, l.min_len), (Marker::None, 1));
        let l = link("-...->").unwrap();
        assert_eq!(l.min_len, 3);
        let l = link("~~~").unwrap();
        assert_eq!((l.line, l.min_len), (LineStyle::Invisible, 1));
        assert_eq!(link("~~~~").unwrap().min_len, 2);
        assert!(link("~~").is_none());
        assert!(link("-.").is_none());
    }

    #[test]
    fn start_links_and_edge_text() {
        let s = match_start_link("-- text -->", 0).unwrap();
        assert_eq!((s.len, s.family), (2, Family::Solid));
        let s = match_start_link("-. text .->", 0).unwrap();
        assert_eq!(s.family, Family::Dotted);
        let s = match_start_link("== t ==>", 0).unwrap();
        assert_eq!(s.family, Family::Thick);
        let s = match_start_link("<-- t -->", 0).unwrap();
        assert_eq!((s.len, s.start), (3, Marker::Arrow));
        let t = scan_edge_text("-- This is the text! ---B", 3, Family::Solid).unwrap();
        assert_eq!(
            &"-- This is the text! ---B"[3..t.text_end],
            "This is the text!"
        );
        assert_eq!(t.link.min_len, 1);
        assert!(scan_edge_text("-- no end", 3, Family::Solid).is_none());
        let t = scan_edge_text("-. text .-> B", 3, Family::Dotted).unwrap();
        assert_eq!(&"-. text .-> B"[3..t.text_end], "text");
        let t = scan_edge_text("-- \"a --> b\" --> C", 3, Family::Solid).unwrap();
        assert_eq!(t.link_at, 13);
    }

    #[test]
    fn edge_ids() {
        assert_eq!(scan_edge_id("e1@--> B", 0), Some((2, 3)));
        assert_eq!(scan_edge_id("e1@{ animate: true }", 0), None);
        assert_eq!(scan_edge_id("e1@\"x\"", 0), None);
        assert_eq!(scan_edge_id("plain --> B", 0), None);
        assert_eq!(scan_edge_id("e1@-- text --> B", 0), Some((2, 3)));
    }

    #[test]
    fn blocks() {
        let src = "@{ shape: diam, label: \"hi, there\", h: 60 }";
        let b = scan_block(src, 0).unwrap();
        assert_eq!(b.end, src.len());
        let kv: Vec<_> = b
            .entries
            .iter()
            .map(|e| (e.key.as_str(), e.value.as_str()))
            .collect();
        assert_eq!(kv, [("shape", "diam"), ("label", "hi, there"), ("h", "60")]);
        assert!(b.entries[1].quoted);
        let src = "@{\n  shape: rect\n  label: 'it''s'\n}";
        let b = scan_block(src, 0).unwrap();
        assert_eq!(b.entries[1].value, "it's");
        assert!(scan_block("@{ shape: rect", 0).is_err());
        assert!(scan_block("@{ : rect }", 0).is_err());
        assert!(scan_block("@{ a: \"x }", 0).is_err());
        assert!(scan_block("@{ }", 0).unwrap().entries.is_empty());
        let b = scan_block("@{ img: https://x.y/z.png, w: 3 }", 0).unwrap();
        assert_eq!(b.entries[0].value, "https://x.y/z.png");
    }

    #[test]
    fn keywords() {
        assert!(keyword_at("end", 0, "end"));
        assert!(keyword_at("end;", 0, "end"));
        assert!(keyword_at("end --> B", 0, "end"));
        assert!(!keyword_at("endpoint", 0, "end"));
        assert!(!keyword_at("class1 x", 0, "class"));
    }

    #[test]
    fn whitespace_and_lines() {
        assert_eq!(skip_ws("  \t x", 0), 4);
        assert_eq!(skip_ws("a\r\nb", 1), 1);
        assert_eq!(line_end("ab\r\ncd", 0), 2);
        assert_eq!(line_end("ab", 0), 2);
    }
}

//! Mermaid entity codes (spec §6.8): `#quot;`, `#35;`, `#9829;`, `#40;`, named HTML entities.
//!
//! Mermaid writes an entity as `#name;` (named) or `#123;` (decimal code point). Decoding turns
//! those into characters for display; encoding writes back **only** the characters that would
//! break the syntax of the position the text goes into.
//!
//! Known limit: decoding follows Mermaid for decimal numbers only (`#x1F;` is left alone) and
//! knows a common subset of the HTML named entities (see [`NAMED`]); unknown names stay as written.

/// Where an encoded label will be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelPosition {
    /// An unquoted label (`A[text]`, `A->>B: text`, `-- text -->`).
    Plain,
    /// Inside double quotes (`A["text"]`).
    Quoted,
}

/// Named entities understood by [`decode_entities`]: (name without `#` and `;`, character).
pub const NAMED: &[(&str, char)] = &[
    ("quot", '"'),
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("hellip", '…'),
    ("mdash", '—'),
    ("ndash", '–'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("laquo", '«'),
    ("raquo", '»'),
    ("bull", '•'),
    ("middot", '·'),
    ("times", '×'),
    ("divide", '÷'),
    ("plusmn", '±'),
    ("deg", '°'),
    ("micro", 'µ'),
    ("para", '¶'),
    ("sect", '§'),
    ("euro", '€'),
    ("pound", '£'),
    ("yen", '¥'),
    ("cent", '¢'),
    ("larr", '←'),
    ("rarr", '→'),
    ("uarr", '↑'),
    ("darr", '↓'),
    ("harr", '↔'),
    ("hearts", '♥'),
    ("spades", '♠'),
    ("clubs", '♣'),
    ("diams", '♦'),
    ("check", '✓'),
    ("cross", '✗'),
    ("infin", '∞'),
    ("ne", '≠'),
    ("le", '≤'),
    ("ge", '≥'),
    ("asymp", '≈'),
    ("alpha", 'α'),
    ("beta", 'β'),
    ("gamma", 'γ'),
    ("delta", 'δ'),
    ("lambda", 'λ'),
    ("mu", 'μ'),
    ("pi", 'π'),
    ("sigma", 'σ'),
    ("theta", 'θ'),
    ("omega", 'ω'),
];

/// Longest digit run accepted in `#123;` (U+10FFFF has 7 decimal digits).
const MAX_DIGITS: usize = 7;
/// Longest entity name accepted in `#name;`.
const MAX_NAME: usize = 16;

/// Length in bytes of the entity starting at `s[0] == '#'`, with its decoded character.
fn entity_at(s: &str) -> Option<(usize, char)> {
    let b = s.as_bytes();
    debug_assert_eq!(b.first(), Some(&b'#'));
    let mut n = 1;
    while n < b.len() && (b[n].is_ascii_alphanumeric() || b[n] == b'_') {
        n += 1;
        if n > MAX_NAME + 1 {
            return None;
        }
    }
    if n == 1 || b.get(n) != Some(&b';') {
        return None;
    }
    let name = &s[1..n];
    let ch = if name.bytes().all(|c| c.is_ascii_digit()) {
        if name.len() > MAX_DIGITS {
            return None;
        }
        let cp: u32 = name.parse().ok()?;
        // NUL and control characters other than tab/newline are not worth round-tripping.
        if cp == 0 || (cp < 0x20 && cp != 9 && cp != 10) {
            return None;
        }
        char::from_u32(cp)?
    } else {
        NAMED.iter().find(|(k, _)| *k == name)?.1
    };
    Some((n + 1, ch))
}

/// True when `#` at the start of `s` begins something shaped like an entity (`#\w+;`), whether
/// or not it would decode.
fn looks_like_entity(s: &str) -> bool {
    let b = s.as_bytes();
    let mut n = 1;
    while n < b.len() && (b[n].is_ascii_alphanumeric() || b[n] == b'_') {
        n += 1;
    }
    n > 1 && b.get(n) == Some(&b';')
}

/// Decode `#name;` and `#123;` entity codes into characters. Unknown or malformed codes are left
/// untouched. Never panics.
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match entity_at(rest) {
            Some((len, ch)) => {
                out.push(ch);
                rest = &rest[len..];
            }
            None => {
                out.push('#');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn push_code(out: &mut String, c: char) {
    out.push('#');
    out.push_str(&(c as u32).to_string());
    out.push(';');
}

/// Encode `s` for writing into a label at `pos`, escaping only what would break the syntax there.
///
/// - Both positions: `"` becomes `#quot;`; a backtick at the very start or end (it would turn
///   the label into a markdown string) becomes `#96;`; a `#` that would be read as an entity
///   becomes `#35;`; line breaks become `<br/>` (labels cannot contain physical newlines).
/// - [`LabelPosition::Plain`] additionally encodes `( ) [ ] { } | ;`, a `%%` pair, and a leading
///   or trailing space (Mermaid trims it), each as its decimal code.
/// - [`LabelPosition::Quoted`] needs nothing beyond the first group.
///
/// For text without line breaks, `decode_entities(&encode_for_label(s, p)) == s`.
pub fn encode_for_label(s: &str, pos: LabelPosition) -> String {
    let chars: Vec<char> = s.chars().collect();
    let last = chars.len().saturating_sub(1);
    let mut out = String::with_capacity(s.len() + 8);
    let mut i = 0;
    let mut byte = 0;
    while i < chars.len() {
        let c = chars[i];
        let edge = i == 0 || i == last;
        match c {
            '"' => out.push_str("#quot;"),
            '`' if edge => push_code(&mut out, c),
            '#' if looks_like_entity(&s[byte..]) => push_code(&mut out, c),
            '\r' => {
                if chars.get(i + 1) == Some(&'\n') {
                    // CRLF is one break.
                    byte += c.len_utf8();
                    i += 1;
                    continue;
                }
                out.push_str("<br/>");
            }
            '\n' => out.push_str("<br/>"),
            '(' | ')' | '[' | ']' | '{' | '}' | '|' | ';' if pos == LabelPosition::Plain => {
                push_code(&mut out, c)
            }
            '%' if pos == LabelPosition::Plain
                && (chars.get(i + 1) == Some(&'%') || (i > 0 && chars[i - 1] == '%')) =>
            {
                push_code(&mut out, c)
            }
            ' ' if pos == LabelPosition::Plain && edge => push_code(&mut out, c),
            _ => out.push(c),
        }
        byte += c.len_utf8();
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn decodes_named_and_numeric() {
        assert_eq!(
            decode_entities("a #quot;b#quot; #35; #9829; #amp;"),
            "a \"b\" # ♥ &"
        );
        assert_eq!(decode_entities("#40;x#41; #91;#93; #96;"), "(x) [] `");
        assert_eq!(decode_entities("#nbsp;"), "\u{a0}");
    }

    #[test]
    fn leaves_unknown_and_malformed() {
        for s in [
            "#",
            "#;",
            "#foo;",
            "#12",
            "#12 ;",
            "#x41;",
            "#0;",
            "#55296;",
            "#99999999;",
            "##35;",
            "no # here",
        ] {
            let d = decode_entities(s);
            if s == "##35;" {
                assert_eq!(d, "##");
            } else {
                assert_eq!(d, s, "{s}");
            }
        }
    }

    #[test]
    fn single_pass() {
        assert_eq!(decode_entities("#35;35;"), "#35;");
        assert_eq!(decode_entities("#35;quot;"), "#quot;");
    }

    #[test]
    fn encodes_by_position() {
        assert_eq!(
            encode_for_label("say \"hi\" (now)", LabelPosition::Plain),
            "say #quot;hi#quot; #40;now#41;"
        );
        assert_eq!(
            encode_for_label("say \"hi\" (now)", LabelPosition::Quoted),
            "say #quot;hi#quot; (now)"
        );
        assert_eq!(
            encode_for_label("a;b|c{d}[e]", LabelPosition::Plain),
            "a#59;b#124;c#123;d#125;#91;e#93;"
        );
        assert_eq!(
            encode_for_label("a;b|c{d}[e]", LabelPosition::Quoted),
            "a;b|c{d}[e]"
        );
        assert_eq!(encode_for_label("`x`", LabelPosition::Quoted), "#96;x#96;");
        assert_eq!(encode_for_label("a`b", LabelPosition::Quoted), "a`b");
        assert_eq!(
            encode_for_label("l1\nl2\r\nl3", LabelPosition::Quoted),
            "l1<br/>l2<br/>l3"
        );
        assert_eq!(
            encode_for_label(" pad ", LabelPosition::Plain),
            "#32;pad#32;"
        );
        assert_eq!(encode_for_label(" pad ", LabelPosition::Quoted), " pad ");
        assert_eq!(encode_for_label("a%%b", LabelPosition::Plain), "a#37;#37;b");
        assert_eq!(encode_for_label("50%", LabelPosition::Plain), "50%");
        assert_eq!(
            encode_for_label("#35; and #1", LabelPosition::Quoted),
            "#35;35; and #1"
        );
        assert_eq!(
            encode_for_label("plain text é→", LabelPosition::Plain),
            "plain text é→"
        );
    }

    proptest! {
        #[test]
        fn decode_never_panics(s in "\\PC{0,200}|[#;a-z0-9_ ]{0,60}") {
            let _ = decode_entities(&s);
        }

        #[test]
        fn round_trips(s in "[^\\r\\n]{0,80}|[#;a-z0-9_ \"`()\\[\\]{}|%é]{0,60}", plain in any::<bool>()) {
            let pos = if plain { LabelPosition::Plain } else { LabelPosition::Quoted };
            let enc = encode_for_label(&s, pos);
            prop_assert_eq!(decode_entities(&enc), s.clone());
            prop_assert!(!enc.contains('"'));
            if plain {
                let bad: &[char] = &['(', ')', '[', ']', '{', '}', '|'];
                prop_assert!(!enc.contains(bad));
                // Every `;` must be the terminator of an entity code.
                let mut rest = enc.as_str();
                while let Some(i) = rest.find('#') {
                    rest = &rest[i..];
                    match entity_at(rest) {
                        Some((n, _)) => rest = &rest[n..],
                        None if looks_like_entity(rest) => {
                            let n = rest.find(';').unwrap() + 1;
                            rest = &rest[n..];
                        }
                        None => rest = &rest[1..],
                    }
                }
                prop_assert!(!rest.contains(';'), "{enc:?}");
            }
        }

        #[test]
        fn encode_has_no_raw_line_breaks(s in "\\PC{0,80}|[a-z\\r\\n#;]{0,40}") {
            let enc = encode_for_label(&s, LabelPosition::Quoted);
            prop_assert!(!enc.contains(['\n', '\r']));
        }
    }
}

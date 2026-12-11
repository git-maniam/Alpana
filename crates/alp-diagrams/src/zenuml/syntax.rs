//! Words and scanning helpers for ZenUML statements. Everything here works on one line of text
//! and never slices inside a character: positions come from `char_indices` or from ASCII
//! delimiters, which are always boundaries.

/// The name of the implicit caller of top-level statements (ZenUML calls it `_STARTER_`).
pub const STARTER: &str = "_STARTER_";

/// Fragments whose parentheses (the condition) are required.
pub const COND_FRAGS: [&str; 6] = ["if", "while", "for", "forEach", "foreach", "loop"];
/// Fragments with an optional condition.
pub const OPT_COND_FRAGS: [&str; 2] = ["critical", "section"];
/// Fragments without a condition.
pub const BARE_FRAGS: [&str; 3] = ["opt", "par", "try"];

/// Words that cannot be a participant or method name.
pub const RESERVED: [&str; 21] = [
    "if", "while", "for", "forEach", "foreach", "loop", "critical", "section", "opt", "par", "try",
    "else", "catch", "finally", "return", "new", "title", "as", "true", "false", "group",
];

/// True for a fragment keyword.
pub fn is_fragment(word: &str) -> bool {
    COND_FRAGS.contains(&word) || OPT_COND_FRAGS.contains(&word) || BARE_FRAGS.contains(&word)
}

/// True when the fragment keyword needs a condition.
pub fn needs_cond(word: &str) -> bool {
    COND_FRAGS.contains(&word)
}

/// True when the fragment keyword may carry a condition.
pub fn takes_cond(word: &str) -> bool {
    needs_cond(word) || OPT_COND_FRAGS.contains(&word)
}

/// True for a character of a plain name.
pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// True for a plain name: letters, digits, `_` and `$`, not starting with a digit, not a keyword.
pub fn is_plain_name(s: &str) -> bool {
    let mut it = s.chars();
    match it.next() {
        Some(c) if is_ident_char(c) && !c.is_ascii_digit() => {}
        _ => return false,
    }
    it.all(is_ident_char) && !RESERVED.contains(&s)
}

/// Bytes of the leading plain name (letters, digits, `_`, `$`); 0 when there is none.
pub fn ident_len(s: &str) -> usize {
    s.char_indices()
        .find(|(_, c)| !is_ident_char(*c))
        .map_or(s.len(), |(i, _)| i)
}

/// Bytes of a leading `"..."` string including the quotes; `None` when it does not close on
/// this line.
pub fn quoted_len(s: &str) -> Option<usize> {
    let rest = s.strip_prefix('"')?;
    let mut esc = false;
    for (i, c) in rest.char_indices() {
        match c {
            '\n' | '\r' => return None,
            '\\' if !esc => esc = true,
            '"' if !esc => return Some(i + 2),
            _ => esc = false,
        }
    }
    None
}

/// Bytes of a leading name: a plain name or a quoted string. 0 when there is none.
pub fn name_len(s: &str) -> usize {
    if s.starts_with('"') {
        quoted_len(s).unwrap_or(0)
    } else {
        ident_len(s)
    }
}

/// Bytes of leading blanks.
pub fn blanks(s: &str) -> usize {
    s.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count()
}

/// The end of the line, before `\r\n` or `\n`.
pub fn line_end(src: &str, from: usize) -> usize {
    let rest = &src[from.min(src.len())..];
    match rest.find('\n') {
        Some(i) if i > 0 && rest.as_bytes()[i - 1] == b'\r' => from + i - 1,
        Some(i) => from + i,
        None => src.len(),
    }
}

/// The index of the `)` that matches the `(` at byte `open` of `s`; quoted text inside is
/// skipped. `None` when the line ends first.
pub fn paren_end(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut esc = false;
    for (i, c) in s[open..].char_indices() {
        if c == '\n' || c == '\r' {
            return None;
        }
        if let Some(q) = quote {
            match c {
                '\\' if !esc => esc = true,
                c if c == q && !esc => quote = None,
                _ => esc = false,
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The index of the first `//` of `s` that starts a comment: outside quotes and at the start or
/// after a blank.
pub fn comment_start(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut esc = false;
    let mut prev_blank = true;
    let b = s.as_bytes();
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            match c {
                '\\' if !esc => esc = true,
                c if c == q && !esc => quote = None,
                _ => esc = false,
            }
            prev_blank = false;
            continue;
        }
        if c == '/' && prev_blank && b.get(i + 1) == Some(&b'/') {
            return Some(i);
        }
        if c == '"' {
            quote = Some(c);
        }
        prev_blank = c == ' ' || c == '\t';
    }
    None
}

/// The text of `s` up to a trailing comment, without trailing blanks.
pub fn code_part(s: &str) -> &str {
    match comment_start(s) {
        Some(i) => s[..i].trim_end(),
        None => s.trim_end(),
    }
}

/// The unquoted text of a participant name.
pub fn unquote(name: &str) -> &str {
    name.strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .unwrap_or(name)
}

/// `name` as it is written in a statement: plain names stay, everything else is quoted.
pub fn written_name(name: &str) -> String {
    if name.starts_with('"') && quoted_len(name) == Some(name.len()) || is_plain_name(name) {
        name.to_owned()
    } else {
        format!("\"{}\"", unquote(name).replace(['"', '\n', '\r'], ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_strings() {
        assert_eq!(ident_len("héllo world"), "héllo".len());
        assert_eq!(quoted_len("\"a b\" c"), Some(5));
        assert_eq!(quoted_len("\"a b"), None);
        assert_eq!(name_len("\"é\"x"), 4);
        assert!(is_plain_name("Alice") && !is_plain_name("if") && !is_plain_name("1a"));
        assert_eq!(written_name("A B"), "\"A B\"");
        assert_eq!(written_name("\"A B\""), "\"A B\"");
    }

    #[test]
    fn parens_and_comments() {
        assert_eq!(paren_end("(a, (b), \"x)\") {", 0), Some(13));
        assert_eq!(paren_end("(a", 0), None);
        assert_eq!(comment_start("x // c"), Some(2));
        assert_eq!(comment_start("http://x"), None);
        assert_eq!(comment_start("\"//\" y"), None);
        assert_eq!(code_part("a  // c"), "a");
    }
}

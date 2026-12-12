//! Label text as drawn: line breaks, entity codes and markdown markers resolved.

use crate::entities::decode_entities;

/// The length of a `<br>`, `<br/>` or `<br />` tag (any case, spaces allowed before `/` and
/// `>`) at the start of `s`.
fn br_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() < 4
        || b[0] != b'<'
        || !b[1].eq_ignore_ascii_case(&b'b')
        || !b[2].eq_ignore_ascii_case(&b'r')
    {
        return None;
    }
    let mut i = 3;
    while b.get(i) == Some(&b' ') {
        i += 1;
    }
    if b.get(i) == Some(&b'/') {
        i += 1;
        while b.get(i) == Some(&b' ') {
            i += 1;
        }
    }
    (b.get(i) == Some(&b'>')).then_some(i + 1)
}

fn breaks_to_newlines(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        match br_len(tail) {
            Some(n) => {
                out.push('\n');
                rest = &tail[n..];
            }
            None => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Find `token` in `chars[from..]` at a position that is not already removed.
fn find_token(chars: &[char], removed: &[bool], from: usize, token: &[char]) -> Option<usize> {
    let n = token.len();
    (from..chars.len().checked_sub(n - 1)?)
        .find(|&j| chars[j..j + n] == *token && !removed[j..j + n].iter().any(|r| *r))
}

/// Remove paired `**`, `__`, `*` and `_` emphasis markers (a single `_` only at word
/// boundaries, so `snake_case_name` is untouched). Unpaired markers stay.
fn strip_emphasis(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut removed = vec![false; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        if removed[i] || !matches!(chars[i], '*' | '_') {
            i += 1;
            continue;
        }
        let c = chars[i];
        let n = if chars.get(i + 1) == Some(&c) { 2 } else { 1 };
        let token = vec![c; n];
        let opens_word = i == 0 || !chars[i - 1].is_alphanumeric();
        if c == '_' && !opens_word {
            i += n;
            continue;
        }
        let close = find_token(&chars, &removed, i + n + 1, &token).filter(|&j| {
            let after = chars.get(j + n);
            c != '_' || after.is_none_or(|a| !a.is_alphanumeric())
        });
        match close {
            Some(j) => {
                removed[i..i + n].iter_mut().for_each(|r| *r = true);
                removed[j..j + n].iter_mut().for_each(|r| *r = true);
                i += n;
            }
            None => i += n,
        }
    }
    chars
        .iter()
        .zip(&removed)
        .filter(|(_, r)| !**r)
        .map(|(c, _)| *c)
        .collect()
}

/// The few HTML named entities Mermaid's HTML labels show as characters (`&nbsp;` as a space).
/// One pass, so `&amp;lt;` becomes `&lt;`, not `<`.
fn decode_html_entities(s: &str) -> String {
    const NAMED: [(&str, char); 5] = [
        ("&nbsp;", '\u{a0}'),
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
    ];
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    'outer: while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        for (name, ch) in NAMED {
            if let Some(tail) = rest.strip_prefix(name) {
                out.push(ch);
                rest = tail;
                continue 'outer;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Label text as drawn.
///
/// - `<br>`, `<br/>` and `<br />` (any case) become a newline.
/// - Entity codes (`#quot;`, `#35;`) become their characters. Breaks are resolved first, so an
///   encoded `#lt;br#gt;` stays literal text.
/// - A markdown string, wrapped in backticks, loses the backticks and paired `**`, `__`, `*`
///   and `_` markers. Text not wrapped in backticks is never touched, so `a * b` and
///   `snake_case` survive.
pub fn display_text(raw: &str) -> String {
    let text = decode_html_entities(&decode_entities(&breaks_to_newlines(raw)));
    match text.strip_prefix('`').and_then(|t| t.strip_suffix('`')) {
        Some(inner) if !raw.is_empty() => strip_emphasis(inner),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks() {
        let cases = [
            ("a<br>b", "a\nb"),
            ("a<br/>b", "a\nb"),
            ("a<br />b", "a\nb"),
            ("a<BR/>b<Br>c", "a\nb\nc"),
            ("a <b>bold</b> <brx>", "a <b>bold</b> <brx>"),
            ("1 < 2 <", "1 < 2 <"),
            ("<br", "<br"),
            ("", ""),
        ];
        for (raw, want) in cases {
            assert_eq!(display_text(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn entities() {
        assert_eq!(display_text("say #quot;hi#quot;"), "say \"hi\"");
        assert_eq!(display_text("#35;1"), "#1");
        assert_eq!(display_text("#lt;br#gt;"), "<br>");
        assert_eq!(display_text("a # b #;"), "a # b #;");
        assert_eq!(display_text("a&nbsp;&nbsp;b"), "a\u{a0}\u{a0}b");
        assert_eq!(display_text("&amp;lt; &x; &"), "&lt; &x; &");
    }

    #[test]
    fn markdown_only_inside_backticks() {
        let cases = [
            ("`**bold** and *it*`", "bold and it"),
            ("`__bold__ _it_`", "bold it"),
            ("`***both***`", "both"),
            ("`snake_case_name`", "snake_case_name"),
            ("`2 * 3`", "2 * 3"),
            ("`unpaired **x`", "unpaired **x"),
            ("`line<br>two`", "line\ntwo"),
            ("**not markdown**", "**not markdown**"),
            ("a * b _ c", "a * b _ c"),
            ("`", "`"),
            ("``", ""),
        ];
        for (raw, want) in cases {
            assert_eq!(display_text(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn never_panics_on_odd_input() {
        for raw in [
            "`*`",
            "`**`",
            "`_`",
            "`*_*_`",
            "<",
            "<<br>>",
            "é<br/>é",
            "`é*é*`",
        ] {
            let _ = display_text(raw);
        }
        assert_eq!(display_text("`é*é*`"), "éé");
    }
}

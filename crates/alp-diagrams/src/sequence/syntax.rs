//! Lexical grammar of the Sequence diagram, checked against the pinned `mmdc` (Mermaid 12.3).
//!
//! Statements end at a line break or a `;` that is not part of an entity code. Keywords are case
//! insensitive and end at a word boundary. Message text, notes, fragment labels and box lines stop
//! at a `#` that is not an entity code (the rest of the line is a comment); participant lines
//! do not.

/// Statement keywords, lower case. A line that starts with one of them (case-insensitively, then
/// a non-word character) is that statement, so none of them can start a message line.
pub const KEYWORDS: &[&str] = &[
    "participant",
    "actor",
    "create",
    "destroy",
    "box",
    "loop",
    "rect",
    "opt",
    "alt",
    "else",
    "par_over",
    "par",
    "and",
    "critical",
    "option",
    "break",
    "end",
    "note",
    "links",
    "link",
    "properties",
    "details",
    "title",
    "acctitle",
    "accdescr",
    "autonumber",
    "activate",
    "deactivate",
];

/// Words a generated id must avoid (the statement keywords plus the note placements).
pub const RESERVED: &[&str] = &[
    "participant",
    "actor",
    "create",
    "destroy",
    "box",
    "loop",
    "rect",
    "opt",
    "alt",
    "else",
    "par",
    "par_over",
    "and",
    "critical",
    "option",
    "break",
    "end",
    "note",
    "links",
    "link",
    "properties",
    "details",
    "title",
    "acctitle",
    "accdescr",
    "autonumber",
    "activate",
    "deactivate",
    "as",
    "over",
    "left",
    "right",
    "of",
    "off",
];

/// The participant types of `@{ "type": … }`.
pub const PTYPES: [&str; 6] = [
    "boundary",
    "control",
    "entity",
    "database",
    "collections",
    "queue",
];

/// Fragment keywords that open a block closed by `end`.
pub const FRAGMENTS: [&str; 8] = [
    "loop", "alt", "opt", "par", "par_over", "critical", "break", "rect",
];

/// The word that starts a further branch of a fragment, if the fragment has branches.
pub fn branch_word(fragment: &str) -> Option<&'static str> {
    match fragment {
        "alt" => Some("else"),
        "par" | "par_over" => Some("and"),
        "critical" => Some("option"),
        _ => None,
    }
}

/// True for the characters of a keyword.
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The lower-case keyword `s` starts with, if the keyword is followed by a non-word character or
/// the end of the text.
pub fn keyword_of(s: &str) -> Option<&'static str> {
    let n = s.chars().take_while(|c| is_word_char(*c)).map(char::len_utf8).sum::<usize>();
    let word = &s[..n];
    if word.is_empty() {
        return None;
    }
    KEYWORDS.iter().copied().find(|k| k.eq_ignore_ascii_case(word))
}

/// True when `s` is a statement keyword or placement word, ignoring case.
pub fn is_reserved(s: &str) -> bool {
    RESERVED.iter().any(|k| k.eq_ignore_ascii_case(s))
}

// ---- arrows --------------------------------------------------------------------------------

/// The head at one end of a message line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Head {
    /// Plain line end.
    None,
    /// Filled arrow head (`->>`).
    Arrow,
    /// Open "V" head (`-)`).
    Open,
    /// Cross (`-x`).
    Cross,
    /// Upper half of an arrow head, seen from above the line when it points right.
    HalfTop,
    /// Lower half of an arrow head.
    HalfBottom,
    /// Upper stick half head.
    StickTop,
    /// Lower stick half head.
    StickBottom,
}

/// One arrow token of Appendix B.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrow {
    /// The token as written.
    pub token: &'static str,
    /// Dotted line (`--` forms).
    pub dotted: bool,
    /// Head at the sender.
    pub start: Head,
    /// Head at the receiver.
    pub end: Head,
}

const fn arrow(token: &'static str, dotted: bool, start: Head, end: Head) -> Arrow {
    Arrow {
        token,
        dotted,
        start,
        end,
    }
}

/// Every arrow token, longest first so a prefix scan finds the longest match.
pub const ARROWS: &[Arrow] = &[
    arrow("<<-->>", true, Head::Arrow, Head::Arrow),
    arrow("<<->>", false, Head::Arrow, Head::Arrow),
    arrow("--|\\", true, Head::None, Head::HalfTop),
    arrow("--|/", true, Head::None, Head::HalfBottom),
    arrow("/|--", true, Head::HalfBottom, Head::None),
    arrow("\\|--", true, Head::HalfTop, Head::None),
    arrow("--\\\\", true, Head::None, Head::StickTop),
    arrow("--//", true, Head::None, Head::StickBottom),
    arrow("//--", true, Head::StickBottom, Head::None),
    arrow("\\\\--", true, Head::StickTop, Head::None),
    arrow("-->>", true, Head::None, Head::Arrow),
    arrow("-|\\", false, Head::None, Head::HalfTop),
    arrow("-|/", false, Head::None, Head::HalfBottom),
    arrow("/|-", false, Head::HalfBottom, Head::None),
    arrow("\\|-", false, Head::HalfTop, Head::None),
    arrow("-\\\\", false, Head::None, Head::StickTop),
    arrow("-//", false, Head::None, Head::StickBottom),
    arrow("//-", false, Head::StickBottom, Head::None),
    arrow("\\\\-", false, Head::StickTop, Head::None),
    arrow("--x", true, Head::None, Head::Cross),
    arrow("--)", true, Head::None, Head::Open),
    arrow("->>", false, Head::None, Head::Arrow),
    arrow("-->", true, Head::None, Head::None),
    arrow("-x", false, Head::None, Head::Cross),
    arrow("-)", false, Head::None, Head::Open),
    arrow("->", false, Head::None, Head::None),
];

/// The longest arrow token `s` starts with.
pub fn arrow_at(s: &str) -> Option<&'static Arrow> {
    ARROWS.iter().find(|a| s.starts_with(a.token))
}

/// The arrow with exactly this token.
pub fn arrow_by_token(token: &str) -> Option<&'static Arrow> {
    ARROWS.iter().find(|a| a.token == token)
}

/// The first arrow in `s`: its byte offset and token.
pub fn find_arrow(s: &str) -> Option<(usize, &'static Arrow)> {
    s.char_indices()
        .filter(|(_, c)| matches!(c, '-' | '<' | '/' | '\\'))
        .find_map(|(i, _)| arrow_at(&s[i..]).map(|a| (i, a)))
}

// ---- statements and text ------------------------------------------------------------------

/// Length of the entity code (`#35;`, `#infin;`) that starts `s`, or 0.
pub fn entity_len(s: &str) -> usize {
    let Some(rest) = s.strip_prefix('#') else {
        return 0;
    };
    let n: usize = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .count();
    if n > 0 && rest[n..].starts_with(';') {
        n + 2
    } else {
        0
    }
}

/// The end of the statement that starts at `from`: before the next line break or `;` that is not
/// inside an entity code, and before a `\r` of a `\r\n`.
pub fn statement_end(src: &str, from: usize) -> usize {
    let b = src.as_bytes();
    let mut i = from.min(b.len());
    while i < b.len() {
        match b[i] {
            b'\n' | b';' => break,
            b'\r' if b.get(i + 1) == Some(&b'\n') => break,
            b'#' => {
                let n = entity_len(&src[i..]);
                i += n.max(1);
            }
            _ => i += 1,
        }
    }
    i.min(b.len())
}

/// The end of the text of a statement whose text stops at a comment: the first `#` that is not an
/// entity code, or `stmt_end`.
pub fn text_end(src: &str, from: usize, stmt_end: usize) -> usize {
    let b = src.as_bytes();
    let end = stmt_end.min(b.len());
    let mut i = from.min(end);
    while i < end {
        if b[i] == b'#' {
            let n = entity_len(&src[i..end]);
            if n == 0 {
                return i;
            }
            i += n;
        } else {
            i += 1;
        }
    }
    end
}

/// The text without a leading `wrap:` or `nowrap:` marker, as Mermaid draws it.
pub fn strip_wrap(text: &str) -> &str {
    let t = text.trim();
    for p in ["nowrap:", "wrap:"] {
        if let Some(head) = t.get(..p.len()) {
            if head.eq_ignore_ascii_case(p) {
                return t[p.len()..].trim_start();
            }
        }
    }
    t
}

/// Mermaid's name for the first word of a `box` line when it is a CSS colour: the colour and the
/// rest (the label). A colour is `rgb(…)`, `rgba(…)`, `hsl(…)`, `hsla(…)` or a CSS colour name.
pub fn split_box_text(s: &str) -> (Option<&str>, &str) {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    for f in ["rgba(", "rgb(", "hsla(", "hsl("] {
        if lower.starts_with(f) {
            if let Some(close) = s.find(')') {
                let colour = &s[..=close];
                if alp_render::mermaid_theme::parse_color(colour).is_some() {
                    return (Some(colour), s[close + 1..].trim());
                }
            }
            return (None, s);
        }
    }
    let n = s
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .map(char::len_utf8)
        .sum::<usize>();
    let (word, rest) = s.split_at(n);
    if !word.is_empty() && is_css_colour(word) && !rest.starts_with(is_word_char) {
        (Some(word), rest.trim())
    } else {
        (None, s)
    }
}

/// True for a CSS named colour (and `transparent`), ignoring case.
pub fn is_css_colour(word: &str) -> bool {
    CSS_COLOURS.iter().any(|c| c.eq_ignore_ascii_case(word))
}

const CSS_COLOURS: &[&str] = &[
    "transparent", "aliceblue", "antiquewhite", "aqua", "aquamarine", "azure", "beige", "bisque",
    "black", "blanchedalmond", "blue", "blueviolet", "brown", "burlywood", "cadetblue",
    "chartreuse", "chocolate", "coral", "cornflowerblue", "cornsilk", "crimson", "cyan",
    "darkblue", "darkcyan", "darkgoldenrod", "darkgray", "darkgreen", "darkgrey", "darkkhaki",
    "darkmagenta", "darkolivegreen", "darkorange", "darkorchid", "darkred", "darksalmon",
    "darkseagreen", "darkslateblue", "darkslategray", "darkslategrey", "darkturquoise",
    "darkviolet", "deeppink", "deepskyblue", "dimgray", "dimgrey", "dodgerblue", "firebrick",
    "floralwhite", "forestgreen", "fuchsia", "gainsboro", "ghostwhite", "gold", "goldenrod",
    "gray", "green", "greenyellow", "grey", "honeydew", "hotpink", "indianred", "indigo", "ivory",
    "khaki", "lavender", "lavenderblush", "lawngreen", "lemonchiffon", "lightblue", "lightcoral",
    "lightcyan", "lightgoldenrodyellow", "lightgray", "lightgreen", "lightgrey", "lightpink",
    "lightsalmon", "lightseagreen", "lightskyblue", "lightslategray", "lightslategrey",
    "lightsteelblue", "lightyellow", "lime", "limegreen", "linen", "magenta", "maroon",
    "mediumaquamarine", "mediumblue", "mediumorchid", "mediumpurple", "mediumseagreen",
    "mediumslateblue", "mediumspringgreen", "mediumturquoise", "mediumvioletred", "midnightblue",
    "mintcream", "mistyrose", "moccasin", "navajowhite", "navy", "oldlace", "olive", "olivedrab",
    "orange", "orangered", "orchid", "palegoldenrod", "palegreen", "paleturquoise",
    "palevioletred", "papayawhip", "peachpuff", "peru", "pink", "plum", "powderblue", "purple",
    "rebeccapurple", "red", "rosybrown", "royalblue", "saddlebrown", "salmon", "sandybrown",
    "seagreen", "seashell", "sienna", "silver", "skyblue", "slateblue", "slategray", "slategrey",
    "snow", "springgreen", "steelblue", "tan", "teal", "thistle", "tomato", "turquoise", "violet",
    "wheat", "white", "whitesmoke", "yellow", "yellowgreen",
];

/// True for a number as `autonumber` takes it: digits with at most two decimals.
pub fn is_auto_number(s: &str) -> bool {
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    !int.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && frac.is_none_or(|f| (1..=2).contains(&f.len()) && f.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_need_a_word_boundary() {
        assert_eq!(keyword_of("loop x"), Some("loop"));
        assert_eq!(keyword_of("LOOP->>x"), Some("loop"));
        assert_eq!(keyword_of("Note over A: x"), Some("note"));
        assert_eq!(keyword_of("looper->>A: x"), None);
        assert_eq!(keyword_of("endpoint->>A: x"), None);
        assert_eq!(keyword_of("par_over x"), Some("par_over"));
        assert_eq!(keyword_of("->>"), None);
    }

    #[test]
    fn arrows_longest_first() {
        assert_eq!(find_arrow("A-->>B").map(|(i, a)| (i, a.token)), Some((1, "-->>")));
        assert_eq!(find_arrow("A<<-->>B").map(|(i, a)| (i, a.token)), Some((1, "<<-->>")));
        assert_eq!(find_arrow("API-Gateway->>B").map(|(i, a)| (i, a.token)), Some((11, "->>")));
        assert_eq!(find_arrow("A-xB").map(|(i, a)| (i, a.token)), Some((1, "-x")));
        assert_eq!(find_arrow("Ax->>B").map(|(i, a)| (i, a.token)), Some((2, "->>")));
        assert_eq!(find_arrow("A\\-B"), None);
        assert_eq!(find_arrow("A\\\\-B").map(|(_, a)| a.token), Some("\\\\-"));
        assert_eq!(find_arrow("A/|-B").map(|(_, a)| a.token), Some("/|-"));
        assert!(ARROWS.windows(2).all(|w| w[0].token.len() >= w[1].token.len()));
        assert_eq!(ARROWS.len(), 26);
    }

    #[test]
    fn statements_end_at_semicolons_but_not_in_entities() {
        let s = "A->>B: a #59; b; C->>D: x";
        assert_eq!(&s[..statement_end(s, 0)], "A->>B: a #59; b");
        let s = "x\r\ny";
        assert_eq!(statement_end(s, 0), 1);
        assert_eq!(text_end("hi # c", 0, 6), 3);
        assert_eq!(text_end("hi #35; c", 0, 9), 9);
    }

    #[test]
    fn box_text_splits_colour_and_label() {
        assert_eq!(split_box_text("Purple Alice & John"), (Some("Purple"), "Alice & John"));
        assert_eq!(split_box_text("Another Group"), (None, "Another Group"));
        assert_eq!(split_box_text("rgb(1,2,3) Label"), (Some("rgb(1,2,3)"), "Label"));
        assert_eq!(split_box_text("transparent"), (Some("transparent"), ""));
        assert_eq!(split_box_text("Aquarium"), (None, "Aquarium"));
        assert_eq!(split_box_text(""), (None, ""));
    }

    #[test]
    fn auto_numbers() {
        for ok in ["1", "10", "1.5", "1.55", "0"] {
            assert!(is_auto_number(ok), "{ok}");
        }
        for bad in ["", "x", "1.", ".5", "1.555", "-1", "1.5.2"] {
            assert!(!is_auto_number(bad), "{bad}");
        }
    }

    #[test]
    fn wrap_markers_are_stripped() {
        assert_eq!(strip_wrap("wrap: a b"), "a b");
        assert_eq!(strip_wrap("nowrap:a"), "a");
        assert_eq!(strip_wrap(" plain "), "plain");
    }
}

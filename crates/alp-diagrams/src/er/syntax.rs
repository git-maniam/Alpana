//! Lexical rules of the ER grammar, following Mermaid's own lexer (`erDiagram.jison`, pinned
//! 12.3.0): names, labels, cardinality and relationship tokens, and attribute lines.
//!
//! Everything works on `&str` through [`Scanner`], never panics on character boundaries and never
//! recurses. Where Mermaid is quirky the quirk is kept on purpose (a name that starts with a
//! keyword such as `one` or `class` is not a name).

use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::Scanner;

/// Words the lexer treats as tokens before it treats them as names. A bare name whose first
/// word run (up to a `-`, `.` or `*`) is one of these breaks the statement, so the serializer
/// quotes such names.
const KEYWORDS: &[&str] = &[
    "classdef",
    "class",
    "style",
    "subgraph",
    "end",
    "direction",
    "to",
    "optionally",
    "one",
    "many",
    "only",
    "zero",
    "u",
    "erdiagram",
    "acctitle",
    "accdescr",
];

/// Longest name, label or attribute text accepted (bytes).
pub const MAX_TEXT: usize = 4096;

/// A diagram or subgraph direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Top to bottom.
    TB,
    /// Bottom to top.
    BT,
    /// Right to left.
    RL,
    /// Left to right.
    LR,
}

impl Dir {
    /// Parse `TB`, `BT`, `RL` or `LR`, ignoring ASCII case.
    pub fn parse(s: &str) -> Option<Dir> {
        [Dir::TB, Dir::BT, Dir::RL, Dir::LR]
            .into_iter()
            .find(|d| d.as_str().eq_ignore_ascii_case(s))
    }

    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            Dir::TB => "TB",
            Dir::BT => "BT",
            Dir::RL => "RL",
            Dir::LR => "LR",
        }
    }
}

/// How many of the related entities take part, at one end of a relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// `|o` / `o|`.
    ZeroOrOne,
    /// `||`.
    ExactlyOne,
    /// `}o` / `o{`.
    ZeroOrMore,
    /// `}|` / `|{`.
    OneOrMore,
}

impl Card {
    /// Every cardinality, in inspector order.
    pub const ALL: [Card; 4] = [
        Card::ZeroOrOne,
        Card::ExactlyOne,
        Card::ZeroOrMore,
        Card::OneOrMore,
    ];

    /// Symbol written before the line (`left`) or after it.
    pub fn symbol(self, left: bool) -> &'static str {
        match (self, left) {
            (Card::ZeroOrOne, true) => "|o",
            (Card::ZeroOrOne, false) => "o|",
            (Card::ExactlyOne, _) => "||",
            (Card::ZeroOrMore, true) => "}o",
            (Card::ZeroOrMore, false) => "o{",
            (Card::OneOrMore, true) => "}|",
            (Card::OneOrMore, false) => "|{",
        }
    }

    /// Property value used by the inspector.
    pub fn key(self) -> &'static str {
        match self {
            Card::ZeroOrOne => "zero_or_one",
            Card::ExactlyOne => "exactly_one",
            Card::ZeroOrMore => "zero_or_more",
            Card::OneOrMore => "one_or_more",
        }
    }

    /// Inverse of [`Card::key`].
    pub fn from_key(s: &str) -> Option<Card> {
        Card::ALL.into_iter().find(|c| c.key() == s)
    }

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Card::ZeroOrOne => "Zero or one",
            Card::ExactlyOne => "Exactly one",
            Card::ZeroOrMore => "Zero or more",
            Card::OneOrMore => "One or more",
        }
    }
}

/// The operator of a relationship: both cardinalities and the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Op {
    /// Cardinality next to the first entity.
    pub left: Card,
    /// Cardinality next to the second entity.
    pub right: Card,
    /// `--` (identifying, solid) when true, `..` (non-identifying, dashed) when false.
    pub identifying: bool,
    /// The three tokens as written, when any of them was a word form (`one or more`, `to`);
    /// `None` for the symbolic form.
    pub words: Option<[String; 3]>,
}

impl Op {
    /// A symbolic operator.
    pub fn new(left: Card, right: Card, identifying: bool) -> Op {
        Op {
            left,
            right,
            identifying,
            words: None,
        }
    }

    /// The operator text: `||--o{`, or the word tokens joined by blanks.
    pub fn text(&self) -> String {
        if let Some(w) = &self.words {
            return w.join(" ");
        }
        let line = if self.identifying { "--" } else { ".." };
        format!("{}{line}{}", self.left.symbol(true), self.right.symbol(false))
    }
}

const CARD_WORDS: &[(&str, Card, bool)] = &[
    ("one or zero", Card::ZeroOrOne, true),
    ("one or more", Card::OneOrMore, true),
    ("one or many", Card::OneOrMore, true),
    ("1+", Card::OneOrMore, false),
    ("zero or one", Card::ZeroOrOne, true),
    ("zero or more", Card::ZeroOrMore, true),
    ("zero or many", Card::ZeroOrMore, true),
    ("0+", Card::ZeroOrMore, false),
    ("many(0)", Card::ZeroOrMore, false),
    ("many(1)", Card::OneOrMore, false),
    ("many", Card::ZeroOrMore, true),
    ("only one", Card::ExactlyOne, true),
    ("one", Card::ExactlyOne, true),
];

const CARD_SYMBOLS: &[(&str, Card, bool)] = &[
    ("||", Card::ExactlyOne, false),
    ("|o", Card::ZeroOrOne, true),
    ("o|", Card::ZeroOrOne, false),
    ("}o", Card::ZeroOrMore, true),
    ("o{", Card::ZeroOrMore, false),
    ("}|", Card::OneOrMore, false),
    ("|{", Card::OneOrMore, false),
];

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// True when `rest` starts with `word` (ignoring ASCII case) and, if `boundary`, the next
/// character does not continue a word.
fn starts_word(rest: &str, word: &str, boundary: bool) -> bool {
    let Some(head) = rest.get(..word.len()) else {
        return false;
    };
    head.eq_ignore_ascii_case(word)
        && (!boundary || rest[word.len()..].chars().next().is_none_or(|c| !is_word_char(c)))
}

/// A cardinality token at the scanner: symbol or word form. Returns it, its span and whether it
/// was a word form.
pub fn eat_card(sc: &mut Scanner<'_>) -> Option<(Card, Span, bool)> {
    let rest = sc.rest();
    for (w, card, boundary) in CARD_WORDS {
        if starts_word(rest, w, *boundary) {
            return sc.eat(&rest[..w.len()]).map(|s| (*card, s, true));
        }
    }
    if let Some(after) = rest.strip_prefix('1') {
        let t = after.trim_start_matches([' ', '\t']);
        let gap = after.len() - t.len();
        let next = t.chars().next();
        let ok = (gap > 0
            && next.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '"' | '\'')))
            || (gap == 0 && ["--", "..", ".-", "-."].iter().any(|p| after.starts_with(p)));
        if ok {
            return sc.eat("1").map(|s| (Card::ExactlyOne, s, true));
        }
    }
    for (sym, card, boundary) in CARD_SYMBOLS {
        if rest.starts_with(sym) && (!boundary || starts_word(rest, sym, true)) {
            return sc.eat(sym).map(|s| (*card, s, false));
        }
    }
    None
}

/// The line token: `--`, `..`, `.-`, `-.`, `to` or `optionally to`. Returns whether it is
/// identifying, its span and whether it was a word form.
pub fn eat_line(sc: &mut Scanner<'_>) -> Option<(bool, Span, bool)> {
    let rest = sc.rest();
    for (tok, id) in [("--", true), ("..", false), (".-", false), ("-.", false)] {
        if rest.starts_with(tok) {
            return sc.eat(tok).map(|s| (id, s, tok != ".." && tok != "--"));
        }
    }
    for (w, id) in [("optionally to", false), ("to", true)] {
        if starts_word(rest, w, true) {
            return sc.eat(&rest[..w.len()]).map(|s| (id, s, true));
        }
    }
    None
}

/// Characters of a bare name: letters, digits, `_ - * .` and anything non-ASCII.
pub fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*' | '.') || !c.is_ascii()
}

/// True when the first word run of `s` is a lexer keyword (the whole lexer rule is anchored at
/// a word boundary, so `class-x` breaks too).
fn starts_with_keyword(s: &str) -> bool {
    let run: String = s.chars().take_while(|c| is_word_char(*c)).collect();
    KEYWORDS.iter().any(|k| run.eq_ignore_ascii_case(k))
}

/// True when the lexer would not read `text` (followed by `next`) as a name: its first word run
/// is a keyword token on its own.
fn lexes_as_keyword(text: &str, next: Option<char>) -> bool {
    let run: String = text.chars().take_while(|c| is_word_char(*c)).collect();
    const LONE: &[&str] = &["classdef", "class", "style", "subgraph", "end", "to", "one", "many", "erdiagram"];
    if LONE.iter().any(|k| run.eq_ignore_ascii_case(k)) {
        return true;
    }
    // `u` is the "markdown parent" cardinality only before `.`, `-` or `|`.
    run.eq_ignore_ascii_case("u") && run.len() == text.len() && next.is_some_and(|c| matches!(c, '.' | '-' | '|'))
        || run.eq_ignore_ascii_case("u") && text[run.len()..].starts_with(['.', '-'])
}

/// True when `s` may be written without quotes.
pub fn is_bare_name(s: &str) -> bool {
    let mut cs = s.chars();
    let Some(first) = cs.next() else { return false };
    (first.is_ascii_alphabetic() || matches!(first, '_' | '*') || !first.is_ascii())
        && s.chars().all(is_name_char)
        && !s.contains("..")
        && !starts_with_keyword(s)
}

/// True when `s` can be the text of a quoted entity name, alias or title: non-empty, no `"`,
/// `%`, `\`, control characters or line breaks.
pub fn is_quotable(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_TEXT
        && !s
            .chars()
            .any(|c| matches!(c, '"' | '%' | '\\') || c.is_control())
}

/// `s` as it is written for an entity name, alias or subgraph id: bare when possible, else
/// quoted. `None` when it cannot be written.
pub fn write_name(s: &str) -> Option<String> {
    if is_bare_name(s) {
        Some(s.to_owned())
    } else if is_quotable(s) {
        Some(format!("\"{s}\""))
    } else {
        None
    }
}

/// A relationship label as written: `""` when empty, bare when possible, else quoted. Quotes
/// are dropped and line breaks become `<br/>`, because Mermaid's quoted string has no escape.
pub fn write_label(s: &str) -> String {
    let clean: String = s
        .replace("\r\n", "\n")
        .replace('\n', "<br/>")
        .chars()
        .filter(|c| *c != '"' && !c.is_control())
        .collect();
    if clean.is_empty() {
        "\"\"".to_owned()
    } else if is_bare_name(&clean) {
        clean
    } else {
        format!("\"{clean}\"")
    }
}

/// A scanned name: its text without quotes and the span including them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameTok {
    /// The name without quotes.
    pub text: String,
    /// The token including quotes.
    pub span: Span,
    /// True when it was quoted.
    pub quoted: bool,
}

/// Why a name could not be scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    /// No name starts here.
    Missing,
    /// A quoted name contains `%`, `\` or a control character, or is empty.
    BadQuoted(Span),
    /// A keyword stands where a name should be.
    Keyword(Span),
}

/// Scan an entity name, alias or subgraph id: a quoted string or a run of name characters that
/// is not a keyword.
pub fn eat_name(sc: &mut Scanner<'_>) -> Result<NameTok, NameError> {
    if sc.rest().starts_with('"') {
        let Some((whole, inner)) = sc.quoted() else {
            return Err(NameError::Missing);
        };
        let text = sc.text(&inner).to_owned();
        if !is_quotable(&text) {
            return Err(NameError::BadQuoted(whole));
        }
        return Ok(NameTok {
            text,
            span: whole,
            quoted: true,
        });
    }
    let before = sc.clone();
    let Some(span) = sc.ident(is_name_char) else {
        return Err(NameError::Missing);
    };
    let text = sc.text(&span);
    if text.len() > MAX_TEXT || lexes_as_keyword(text, sc.rest().chars().next()) {
        // Leave the scanner where it was so the caller can report at the keyword.
        *sc = before;
        return Err(NameError::Keyword(span));
    }
    Ok(NameTok {
        text: text.to_owned(),
        span,
        quoted: false,
    })
}

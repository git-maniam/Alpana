//! Lexical pieces of the Block grammar, mirroring Mermaid 12.3's lexer
//! (`blockDiagram-*.mjs`), checked against the pinned `mmdc`.
//!
//! What the lexer does that surprises: identifiers are any run of characters except
//! `( [ ) { } < > : =`, `-` and blanks; keywords need an ASCII word boundary after them; a link
//! can only start with `-`, `=` or `<` (an `x` or `o` in front of it is an identifier); `~~~` is
//! an identifier; labels are always double-quoted and no blank may sit between the opener and
//! the quote.

use alp_graphlike::shapes;

/// True for a character that may be part of a block id.
pub fn is_id_char(c: char) -> bool {
    !c.is_whitespace()
        && !matches!(
            c,
            '(' | '[' | ')' | '{' | '}' | '<' | '>' | ':' | '=' | '-' | '\n'
        )
}

/// True for the ASCII word characters that decide a keyword's right boundary (JavaScript `\b`).
pub fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Keywords that cannot be used as a generated id.
pub const RESERVED: &[&str] = &[
    "block",
    "block-beta",
    "end",
    "columns",
    "space",
    "style",
    "class",
    "classDef",
    "default",
    "linkStyle",
    "interpolate",
    "auto",
];

/// Block arrow direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowDir {
    /// `right`.
    Right,
    /// `left`.
    Left,
    /// `up`.
    Up,
    /// `down`.
    Down,
    /// `x`: both horizontal directions.
    X,
    /// `y`: both vertical directions.
    Y,
}

impl ArrowDir {
    /// Every direction, in palette order.
    pub const ALL: [ArrowDir; 6] = [
        ArrowDir::Right,
        ArrowDir::Left,
        ArrowDir::Up,
        ArrowDir::Down,
        ArrowDir::X,
        ArrowDir::Y,
    ];

    /// The keyword.
    pub fn as_str(self) -> &'static str {
        match self {
            ArrowDir::Right => "right",
            ArrowDir::Left => "left",
            ArrowDir::Up => "up",
            ArrowDir::Down => "down",
            ArrowDir::X => "x",
            ArrowDir::Y => "y",
        }
    }

    /// The direction named `s`.
    pub fn parse(s: &str) -> Option<ArrowDir> {
        ArrowDir::ALL.into_iter().find(|d| d.as_str() == s)
    }
}

/// Parse `right, down` (any case-sensitive keyword list separated by commas).
pub fn parse_dirs(s: &str) -> Option<Vec<ArrowDir>> {
    let dirs: Option<Vec<ArrowDir>> = s.split(',').map(|p| ArrowDir::parse(p.trim())).collect();
    dirs.filter(|d| !d.is_empty())
}

/// `right, down`.
pub fn dirs_text(dirs: &[ArrowDir]) -> String {
    dirs.iter()
        .map(|d| d.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `columns` setting of a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cols {
    /// `columns auto`, also the default: every block in one row.
    Auto,
    /// `columns n` with `n >= 1`.
    N(u32),
}

impl Cols {
    /// `auto` or the number.
    pub fn text(self) -> String {
        match self {
            Cols::Auto => "auto".to_owned(),
            Cols::N(n) => n.to_string(),
        }
    }
}

/// The stroke of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// `--`.
    Solid,
    /// `==`.
    Thick,
    /// `-.`.
    Dotted,
}

impl Line {
    /// The inspector value.
    pub fn key(self) -> &'static str {
        match self {
            Line::Solid => "solid",
            Line::Thick => "thick",
            Line::Dotted => "dotted",
        }
    }

    /// The line named `s`.
    pub fn from_key(s: &str) -> Option<Line> {
        [Line::Solid, Line::Thick, Line::Dotted]
            .into_iter()
            .find(|l| l.key() == s)
    }
}

/// What a link ends in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// Nothing (`---`).
    None,
    /// `>`.
    Arrow,
    /// `o`.
    Circle,
    /// `x`.
    Cross,
}

impl Head {
    /// The inspector value.
    pub fn key(self) -> &'static str {
        match self {
            Head::None => "none",
            Head::Arrow => "arrow",
            Head::Circle => "circle",
            Head::Cross => "cross",
        }
    }

    /// The head named `s`.
    pub fn from_key(s: &str) -> Option<Head> {
        [Head::None, Head::Arrow, Head::Circle, Head::Cross]
            .into_iter()
            .find(|h| h.key() == s)
    }

    fn from_char(c: u8) -> Head {
        match c {
            b'>' => Head::Arrow,
            b'o' => Head::Circle,
            b'x' => Head::Cross,
            _ => Head::None,
        }
    }

    fn ch(self) -> Option<char> {
        match self {
            Head::None => None,
            Head::Arrow => Some('>'),
            Head::Circle => Some('o'),
            Head::Cross => Some('x'),
        }
    }
}

/// The parts of a link that do not depend on how it was spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkStyle {
    /// A `<` in front (arrow at the start).
    pub start_arrow: bool,
    /// Stroke.
    pub line: Line,
    /// End decoration.
    pub end: Head,
}

impl Default for LinkStyle {
    fn default() -> Self {
        LinkStyle {
            start_arrow: false,
            line: Line::Solid,
            end: Head::Arrow,
        }
    }
}

impl LinkStyle {
    fn closer(self) -> String {
        let mut s = String::new();
        match self.line {
            Line::Solid => s.push_str("--"),
            Line::Thick => s.push_str("=="),
            Line::Dotted => s.push_str(".-"),
        }
        match (self.end.ch(), self.line) {
            (Some(c), _) => s.push(c),
            (None, Line::Solid) => s.push('-'),
            (None, Line::Thick) => s.push('='),
            (None, Line::Dotted) => {}
        }
        s
    }

    /// The link without a label: `-->`, `<==>`, `-.-`.
    pub fn op_text(self) -> String {
        let mut s = String::new();
        if self.start_arrow {
            s.push('<');
        }
        if self.line == Line::Dotted {
            s.push('-');
        }
        s.push_str(&self.closer());
        s
    }

    /// The text before a label: `--`, `<==`, `-.`.
    pub fn opener_text(self) -> String {
        let body = match self.line {
            Line::Solid => "--",
            Line::Thick => "==",
            Line::Dotted => "-.",
        };
        format!("{}{body}", if self.start_arrow { "<" } else { "" })
    }

    /// The text after a label: `-->`, `==>`, `.->`.
    pub fn closer_text(self) -> String {
        self.closer()
    }
}

/// A link token (unlabelled form, or a closer) at the start of `s`: its byte length and style.
/// `closer` allows the leading-dash-less dotted form `.->` that only follows a label.
pub fn link_token(s: &str, closer: bool) -> Option<(usize, LinkStyle)> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut start_arrow = false;
    if !closer && b.first() == Some(&b'<') {
        start_arrow = true;
        i = 1;
    }
    let make = |len: usize, line: Line, end: Head| {
        Some((
            len,
            LinkStyle {
                start_arrow,
                line,
                end,
            },
        ))
    };
    let run = |from: usize, ch: u8| b[from..].iter().take_while(|c| **c == ch).count();
    match b.get(i) {
        Some(&c @ (b'-' | b'=')) => {
            let line = if c == b'-' { Line::Solid } else { Line::Thick };
            let d = run(i, c);
            if d >= 2 {
                match b.get(i + d) {
                    Some(h @ (b'x' | b'o' | b'>')) => return make(i + d + 1, line, Head::from_char(*h)),
                    _ if d >= 3 => return make(i + d, line, Head::None),
                    _ => {}
                }
            }
            if c == b'-' {
                return dotted(b, i, make);
            }
            None
        }
        Some(b'.') if closer => dotted(b, i, make),
        _ => None,
    }
}

/// `-?\.+-[xo>]?` at `i`.
fn dotted(
    b: &[u8],
    mut i: usize,
    make: impl Fn(usize, Line, Head) -> Option<(usize, LinkStyle)>,
) -> Option<(usize, LinkStyle)> {
    if b.get(i) == Some(&b'-') {
        i += 1;
    }
    let dots = b[i.min(b.len())..].iter().take_while(|c| **c == b'.').count();
    if dots == 0 || b.get(i + dots) != Some(&b'-') {
        return None;
    }
    let end = i + dots + 1;
    match b.get(end) {
        Some(h @ (b'x' | b'o' | b'>')) => make(end + 1, Line::Dotted, Head::from_char(*h)),
        _ => make(end, Line::Dotted, Head::None),
    }
}

/// The opener of a labelled link (`--`, `==`, `-.`, optionally behind `<`) at the start of `s`:
/// its length and style. The caller checks that a quoted label follows.
pub fn link_opener(s: &str) -> Option<(usize, LinkStyle)> {
    let (start_arrow, rest, base) = match s.strip_prefix('<') {
        Some(r) => (true, r, 1),
        None => (false, s, 0),
    };
    let line = if rest.starts_with("--") {
        Line::Solid
    } else if rest.starts_with("==") {
        Line::Thick
    } else if rest.starts_with("-.") {
        Line::Dotted
    } else {
        return None;
    };
    Some((
        base + 2,
        LinkStyle {
            start_arrow,
            line,
            end: Head::Arrow,
        },
    ))
}

/// The shape key of the classic delimiters, `"rect"` for `[ ]`.
pub fn shape_of(open: &str, close: &str) -> Option<&'static str> {
    shapes::from_classic(open, close).map(|d| d.key)
}

/// The delimiters of a shape key.
pub fn delimiters(key: &str) -> Option<(&'static str, &'static str)> {
    shapes::classic_for(key)
}

/// Shape keys a Block can draw: those with classic delimiters, which are the 13 of the docs plus
/// the plain rectangle.
pub fn block_shape(name: &str) -> Option<&'static str> {
    let key = shapes::canonical_key(name)?;
    shapes::classic_for(key).map(|_| key)
}

/// The opening delimiters of a node's shape, longest first.
pub fn openers() -> &'static [&'static str] {
    shapes::classic_openers()
}

/// The closing delimiters that may follow `open`.
pub fn closers(open: &str) -> &'static [&'static str] {
    shapes::closers_for(open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_tokens_match_the_lexer() {
        let style = |s: &str| link_token(s, false).map(|(n, l)| (n, l.line, l.end, l.start_arrow));
        assert_eq!(style("-->"), Some((3, Line::Solid, Head::Arrow, false)));
        assert_eq!(style("---"), Some((3, Line::Solid, Head::None, false)));
        assert_eq!(style("<-->"), Some((4, Line::Solid, Head::Arrow, true)));
        assert_eq!(style("==>"), Some((3, Line::Thick, Head::Arrow, false)));
        assert_eq!(style("-.->"), Some((4, Line::Dotted, Head::Arrow, false)));
        assert_eq!(style("-.-"), Some((3, Line::Dotted, Head::None, false)));
        assert_eq!(style("--o"), Some((3, Line::Solid, Head::Circle, false)));
        assert_eq!(style("----->"), Some((6, Line::Solid, Head::Arrow, false)));
        assert_eq!(style("-- \"x\""), None);
        assert_eq!(style("--"), None);
        assert_eq!(style("x--x"), None);
        assert_eq!(link_token(".->", true).map(|(n, _)| n), Some(3));
    }

    #[test]
    fn link_text_round_trips() {
        for line in [Line::Solid, Line::Thick, Line::Dotted] {
            for end in [Head::None, Head::Arrow, Head::Circle, Head::Cross] {
                for start_arrow in [false, true] {
                    let l = LinkStyle {
                        start_arrow,
                        line,
                        end,
                    };
                    let t = l.op_text();
                    let (n, back) = link_token(&t, false).expect(&t);
                    assert_eq!((n, back), (t.len(), l), "{t}");
                    let (on, o) = link_opener(&l.opener_text()).expect("opener");
                    assert_eq!(on, l.opener_text().len());
                    assert_eq!((o.line, o.start_arrow), (line, start_arrow));
                    let (cn, c) = link_token(&l.closer_text(), true).expect("closer");
                    assert_eq!((cn, c.line, c.end), (l.closer_text().len(), line, end));
                }
            }
        }
    }

    #[test]
    fn shapes_come_from_the_catalogue() {
        assert_eq!(shape_of("((", "))"), Some("circle"));
        assert_eq!(shape_of("[", "]"), Some("rect"));
        assert_eq!(shape_of("[/", "\\]"), Some("trap-b"));
        assert_eq!(block_shape("diamond"), Some("diam"));
        assert_eq!(block_shape("text"), None);
        assert_eq!(delimiters("hex"), Some(("{{", "}}")));
    }

    #[test]
    fn dirs_parse() {
        assert_eq!(
            parse_dirs("x, down"),
            Some(vec![ArrowDir::X, ArrowDir::Down])
        );
        assert_eq!(parse_dirs("diagonal"), None);
        assert_eq!(dirs_text(&[ArrowDir::X, ArrowDir::Down]), "x, down");
    }
}

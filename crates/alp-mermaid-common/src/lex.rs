//! Generic, line-incremental Mermaid highlighter (spec §9.2).
//!
//! Every diagram kind uses this lexer until it supplies its own. It never
//! panics, runs in linear time, uses no recursion, and treats its input as
//! untrusted. Only classified ranges are reported; whitespace and plain
//! punctuation (`[ ] ( ) , ;`) produce no span.
//!
//! The lexer is line-incremental: [`highlight_line`] takes the [`LexState`]
//! left by the previous line and returns the state for the next one. An editor
//! caches the state at the start of every line and re-lexes from the first
//! changed line until the state matches its cache again.
//!
//! Known limits: keywords are single words (`note over` is two tokens), and a
//! leading arrow decoration (`o--o`, `x--x`) is only recognised at the arrow's
//! tail (`--o`, `--x`, `-)`).

use crate::diag::Span;
use crate::highlight::{HighlightSpan, TokenClass};

/// Inputs larger than this (10 MB, CLAUDE.md) are not highlighted.
pub const MAX_INPUT_BYTES: usize = 10 * 1024 * 1024;

/// What starts a line comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineComment {
    /// `%% …` (almost every Mermaid type). Also enables `%%{ … }%%` directives.
    Percent,
    /// `// …` (a few types such as `zenuml`).
    SlashSlash,
}

/// Per-kind lexer settings.
#[derive(Debug, Clone, Copy)]
pub struct LexConfig<'a> {
    /// Statement keywords (`subgraph`, `participant`, `end`, `as`, …), case-sensitive.
    pub keywords: &'a [&'a str],
    /// Diagram header keywords (`flowchart`, `sequenceDiagram`, …), case-sensitive.
    pub header_keywords: &'a [&'a str],
    /// Line comment style.
    pub line_comment: LineComment,
}

impl Default for LexConfig<'_> {
    fn default() -> Self {
        LexConfig {
            keywords: &[],
            header_keywords: &[],
            line_comment: LineComment::Percent,
        }
    }
}

/// The lexer state carried from one line to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LexState {
    /// Start of the document: blank lines, comments and directives may come
    /// first, and a `---` line opens frontmatter.
    #[default]
    Start,
    /// After frontmatter (or a directive) but before the header: the next
    /// statement's first word is the header.
    AwaitHeader,
    /// Ordinary statements, after the header.
    Normal,
    /// Inside `--- … ---` frontmatter.
    Frontmatter,
    /// Inside a multi-line `%%{ … }%%` directive.
    DirectiveOpen {
        /// Whether the header line was already seen (decides where to resume).
        header_seen: bool,
    },
    /// Inside a multi-line `accDescr { … }` block.
    AccBlock,
    /// Inside a multi-line `@{ … }` metadata block.
    MetaBlock {
        /// Open-brace nesting depth (at least 1).
        depth: u32,
    },
    /// Inside a multi-line markdown string (`"` + backtick … backtick + `"`).
    MarkdownString,
}

/// Highlight a whole document. Spans have absolute byte offsets, are sorted
/// and never overlap. Equivalent to running [`highlight_line`] over every line
/// from [`LexState::Start`]. Input over [`MAX_INPUT_BYTES`] yields no spans.
#[must_use]
pub fn highlight_all(src: &str, cfg: &LexConfig) -> Vec<HighlightSpan> {
    if src.len() > MAX_INPUT_BYTES {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut state = LexState::Start;
    let mut base = 0usize;
    for line in src.split_inclusive('\n') {
        let (spans, next) = highlight_line(line, state, cfg);
        out.extend(spans.into_iter().map(|h| HighlightSpan {
            span: h.span.start + base..h.span.end + base,
            class: h.class,
        }));
        state = next;
        base += line.len();
    }
    out
}

/// Highlight one line (with or without its `\n` / `\r\n`) given the state at
/// its start. Spans are byte offsets within `line`. Returns the spans and the
/// state for the next line.
#[must_use]
pub fn highlight_line(
    line: &str,
    state: LexState,
    cfg: &LexConfig,
) -> (Vec<HighlightSpan>, LexState) {
    let content = line
        .strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l));
    let content = content.strip_suffix('\r').unwrap_or(content);
    let mut lx = Lexer {
        s: content,
        cfg,
        spans: Vec::new(),
        i: 0,
        st: state,
        seen_token: false,
    };
    lx.run(state);
    (lx.spans, lx.st)
}

struct Lexer<'a, 'c> {
    s: &'a str,
    cfg: &'a LexConfig<'c>,
    spans: Vec<HighlightSpan>,
    i: usize,
    st: LexState,
    seen_token: bool,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_arrow_char(b: u8) -> bool {
    matches!(b, b'-' | b'=' | b'.' | b'<' | b'>' | b'~' | b'*')
}

impl Lexer<'_, '_> {
    fn n(&self) -> usize {
        self.s.len()
    }

    fn push(&mut self, span: Span, class: TokenClass) {
        if span.start < span.end {
            self.spans.push(HighlightSpan { span, class });
        }
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.s.get(i..).and_then(|r| r.chars().next())
    }

    fn byte_at(&self, i: usize) -> Option<u8> {
        self.s.as_bytes().get(i).copied()
    }

    /// `true` if position `j` is the end of the line or not an identifier character.
    fn boundary_at(&self, j: usize) -> bool {
        self.char_at(j).is_none_or(|c| !is_ident_continue(c))
    }

    fn find_from(&self, from: usize, pat: &str) -> Option<usize> {
        self.s
            .get(from..)
            .and_then(|r| r.find(pat))
            .map(|p| p + from)
    }

    /// Shrink `a..b` so it excludes leading and trailing whitespace.
    fn trimmed(&self, a: usize, b: usize) -> Span {
        let seg = self.s.get(a..b).unwrap_or("");
        let lead = seg.len() - seg.trim_start().len();
        let end = a + seg.trim_end().len();
        if lead >= seg.len() {
            return a..a;
        }
        a + lead..end
    }

    fn run(&mut self, entry: LexState) {
        let n = self.n();
        match entry {
            LexState::Frontmatter => {
                self.push(0..n, TokenClass::Frontmatter);
                if self.s.trim() == "---" {
                    self.st = LexState::AwaitHeader;
                }
                return;
            }
            LexState::Start if self.s.trim() == "---" => {
                self.push(0..n, TokenClass::Frontmatter);
                self.st = LexState::Frontmatter;
                return;
            }
            LexState::DirectiveOpen { header_seen } => match self.find_from(0, "}%%") {
                None => {
                    self.push(0..n, TokenClass::Directive);
                    return;
                }
                Some(p) => {
                    self.push(0..p + 3, TokenClass::Directive);
                    self.i = p + 3;
                    self.st = if header_seen {
                        LexState::Normal
                    } else {
                        LexState::AwaitHeader
                    };
                }
            },
            LexState::AccBlock => match self.find_from(0, "}") {
                None => {
                    let t = self.trimmed(0, n);
                    self.push(t, TokenClass::String);
                    return;
                }
                Some(p) => {
                    let t = self.trimmed(0, p);
                    self.push(t, TokenClass::String);
                    self.i = p + 1;
                    self.st = LexState::Normal;
                }
            },
            LexState::MetaBlock { depth } => {
                let (end, d) = self.scan_meta(0, depth);
                self.push(0..end, TokenClass::Metadata);
                self.i = end;
                if d > 0 {
                    self.st = LexState::MetaBlock { depth: d };
                    return;
                }
                self.st = LexState::Normal;
            }
            LexState::MarkdownString => match self.find_from(0, "`\"") {
                None => {
                    self.push(0..n, TokenClass::MarkdownString);
                    return;
                }
                Some(p) => {
                    self.push(0..p + 2, TokenClass::MarkdownString);
                    self.i = p + 2;
                    self.st = LexState::Normal;
                }
            },
            LexState::Start | LexState::AwaitHeader | LexState::Normal => {}
        }
        self.main_loop();
    }

    fn main_loop(&mut self) {
        let n = self.n();
        while self.i < n {
            let Some(c) = self.char_at(self.i) else {
                // Not on a char boundary: cannot happen, but never loop forever.
                self.i += 1;
                continue;
            };
            let i = self.i;
            if c.is_whitespace() {
                self.i += c.len_utf8();
                continue;
            }
            if self.at_comment(i) {
                if self.directive_start(i) {
                    if !self.directive(i) {
                        return;
                    }
                    continue;
                }
                self.push(i..n, TokenClass::Comment);
                self.i = n;
                return;
            }
            // A real token: the first one in the document is the header.
            let first = self.st != LexState::Normal;
            self.st = LexState::Normal;
            let was_first_on_line = !self.seen_token;
            self.seen_token = true;
            match c {
                '"' => {
                    if !self.string(i) {
                        return;
                    }
                }
                '@' => {
                    if self.byte_at(i + 1) == Some(b'{') {
                        let (end, d) = self.scan_meta(i + 2, 1);
                        self.push(i..end, TokenClass::Metadata);
                        self.i = end;
                        if d > 0 {
                            self.st = LexState::MetaBlock { depth: d };
                            return;
                        }
                    } else {
                        self.push(i..i + 1, TokenClass::Operator);
                        self.i += 1;
                    }
                }
                '#' => self.color_or_plain(i),
                ':' => {
                    let mut j = i;
                    while self.byte_at(j) == Some(b':') {
                        j += 1;
                    }
                    self.push(i..j, TokenClass::Operator);
                    self.i = j;
                }
                '&' | '|' => {
                    self.push(i..i + 1, TokenClass::Operator);
                    self.i += 1;
                }
                '0'..='9' => self.number_or_ident(i),
                '-' if self.negative_number(i) => {}
                '-' | '=' | '.' | '<' | '>' | '~' | '*' => self.arrow(i),
                _ if is_ident_start(c) => {
                    if !self.word(i, first, was_first_on_line) {
                        return;
                    }
                }
                _ => self.i += c.len_utf8(),
            }
        }
    }

    fn at_comment(&self, i: usize) -> bool {
        let rest = self.s.get(i..).unwrap_or("");
        match self.cfg.line_comment {
            LineComment::Percent => rest.starts_with("%%"),
            LineComment::SlashSlash => rest.starts_with("//"),
        }
    }

    fn directive_start(&self, i: usize) -> bool {
        self.cfg.line_comment == LineComment::Percent
            && self.s.get(i..).is_some_and(|r| r.starts_with("%%{"))
    }

    /// Lex a directive starting at `i`. Returns `false` if it continues on the next line.
    fn directive(&mut self, i: usize) -> bool {
        match self.find_from(i + 3, "}%%") {
            Some(p) => {
                self.push(i..p + 3, TokenClass::Directive);
                self.i = p + 3;
                true
            }
            None => {
                let n = self.n();
                self.push(i..n, TokenClass::Directive);
                self.st = LexState::DirectiveOpen {
                    header_seen: self.st == LexState::Normal,
                };
                self.i = n;
                false
            }
        }
    }

    /// Lex a string starting at the opening quote. Returns `false` if the
    /// token continues on the next line (markdown strings only).
    fn string(&mut self, i: usize) -> bool {
        let n = self.n();
        if self.byte_at(i + 1) == Some(b'`') {
            return match self.find_from(i + 2, "`\"") {
                Some(p) => {
                    self.push(i..p + 2, TokenClass::MarkdownString);
                    self.i = p + 2;
                    true
                }
                None => {
                    self.push(i..n, TokenClass::MarkdownString);
                    self.st = LexState::MarkdownString;
                    self.i = n;
                    false
                }
            };
        }
        match self.find_from(i + 1, "\"") {
            Some(p) => {
                self.push(i..p + 1, TokenClass::String);
                self.i = p + 1;
            }
            None => {
                self.push(i..n, TokenClass::Error);
                self.i = n;
            }
        }
        true
    }

    /// Scan `@{ … }` content from `from` with `depth` braces open. Quoted
    /// strings (to the end of the line) are skipped so braces inside them do
    /// not count. Returns the end offset and the remaining depth (0 = closed).
    fn scan_meta(&self, from: usize, mut depth: u32) -> (usize, u32) {
        let bytes = self.s.as_bytes();
        let mut j = from;
        while j < bytes.len() {
            match bytes[j] {
                b'"' => {
                    j += 1;
                    while j < bytes.len() && bytes[j] != b'"' {
                        j += 1;
                    }
                    if j >= bytes.len() {
                        return (bytes.len(), depth);
                    }
                }
                b'{' => depth = depth.saturating_add(1),
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return (j + 1, 0);
                    }
                }
                _ => {}
            }
            j += 1;
        }
        (bytes.len(), depth)
    }

    fn color_or_plain(&mut self, i: usize) {
        let mut j = i + 1;
        while self.byte_at(j).is_some_and(|b| b.is_ascii_hexdigit()) {
            j += 1;
        }
        let digits = j - i - 1;
        if matches!(digits, 3 | 6 | 8) && self.boundary_at(j) {
            self.push(i..j, TokenClass::Color);
        }
        self.i = if j > i { j.max(i + 1) } else { i + 1 };
    }

    fn date_at(&self, i: usize) -> bool {
        let b = self.s.as_bytes();
        if b.len() < i + 10 {
            return false;
        }
        let d = &b[i..i + 10];
        d.iter().enumerate().all(|(k, &c)| match k {
            4 | 7 => c == b'-',
            _ => c.is_ascii_digit(),
        }) && self.boundary_at(i + 10)
    }

    fn digits_end(&self, mut j: usize) -> usize {
        while self.byte_at(j).is_some_and(|b| b.is_ascii_digit()) {
            j += 1;
        }
        j
    }

    /// Consume digits with an optional fraction starting at `j` (at least one digit).
    fn number_end(&self, j: usize) -> usize {
        let mut e = self.digits_end(j);
        if self.byte_at(e) == Some(b'.') && self.byte_at(e + 1).is_some_and(|b| b.is_ascii_digit())
        {
            e = self.digits_end(e + 1);
        }
        e
    }

    fn number_or_ident(&mut self, i: usize) {
        if self.date_at(i) {
            self.push(i..i + 10, TokenClass::Date);
            self.i = i + 10;
            return;
        }
        let e = self.number_end(i);
        if self.boundary_at(e) {
            self.push(i..e, TokenClass::Number);
            self.i = e;
            return;
        }
        // Starts with digits but continues as a word, e.g. `3d` or `1st`.
        let mut j = i;
        while let Some(c) = self.char_at(j) {
            if !is_ident_continue(c) {
                break;
            }
            j += c.len_utf8();
        }
        self.push(i..j, TokenClass::Identifier);
        self.i = j.max(i + 1);
    }

    /// A `-` directly before digits, not glued to a preceding word, is a negative number.
    fn negative_number(&mut self, i: usize) -> bool {
        if !self.byte_at(i + 1).is_some_and(|b| b.is_ascii_digit()) {
            return false;
        }
        let prev_glued = i > 0
            && self
                .s
                .get(..i)
                .and_then(|p| p.chars().next_back())
                .is_some_and(|c| is_ident_continue(c) || c == ')' || c == ']');
        if prev_glued {
            return false;
        }
        let e = self.number_end(i + 1);
        self.push(i..e, TokenClass::Number);
        self.i = e;
        true
    }

    fn arrow(&mut self, i: usize) {
        let b = self.s.as_bytes();
        let mut j = i;
        while j < b.len() {
            let c = b[j];
            let pipe_ok = c == b'|' && j > i && (b[j - 1] == b'<' || b.get(j + 1) == Some(&b'>'));
            if is_arrow_char(c) || pipe_ok {
                j += 1;
            } else {
                break;
            }
        }
        let run = &b[i..j];
        let is_op = run
            .iter()
            .any(|c| matches!(c, b'-' | b'=' | b'~' | b'<' | b'>'));
        if !is_op {
            self.i = j.max(i + 1);
            return;
        }
        // Tail decoration: `--o`, `--x`, `--)`, `-)`.
        if matches!(run.last(), Some(b'-' | b'=')) {
            match self.byte_at(j) {
                Some(b'o' | b'x') if self.boundary_at(j + 1) => j += 1,
                Some(b')') => j += 1,
                _ => {}
            }
        }
        self.push(i..j, TokenClass::Operator);
        self.i = j;
    }

    /// Lex an identifier or keyword. Returns `false` if the line ends in a
    /// multi-line construct (`accDescr {`).
    fn word(&mut self, i: usize, first: bool, first_on_line: bool) -> bool {
        let mut j = i;
        while let Some(c) = self.char_at(j) {
            if is_ident_continue(c) {
                j += c.len_utf8();
            } else if c == '-' && self.char_at(j + 1).is_some_and(is_ident_continue) {
                j += 1;
            } else {
                break;
            }
        }
        let j = j.max(i + 1);
        let word = self.s.get(i..j).unwrap_or("");
        if first && self.cfg.header_keywords.contains(&word) {
            self.push(i..j, TokenClass::Header);
            self.i = j;
            return true;
        }
        if first_on_line && (word == "accTitle" || word == "accDescr") {
            self.push(i..j, TokenClass::Keyword);
            self.i = j;
            return self.accessibility(word == "accDescr");
        }
        let class = if self.cfg.keywords.contains(&word) {
            TokenClass::Keyword
        } else {
            TokenClass::Identifier
        };
        self.push(i..j, class);
        self.i = j;
        true
    }

    /// After `accTitle` / `accDescr`: `: text` or (accDescr only) `{ … }`.
    fn accessibility(&mut self, allow_block: bool) -> bool {
        let n = self.n();
        let mut j = self.i;
        while self.char_at(j).is_some_and(char::is_whitespace) {
            j += self.char_at(j).map_or(1, char::len_utf8);
        }
        match self.byte_at(j) {
            Some(b':') => {
                self.push(j..j + 1, TokenClass::Operator);
                let t = self.trimmed(j + 1, n);
                self.push(t, TokenClass::String);
                self.i = n;
            }
            Some(b'{') if allow_block => match self.find_from(j + 1, "}") {
                Some(p) => {
                    let t = self.trimmed(j + 1, p);
                    self.push(t, TokenClass::String);
                    self.i = p + 1;
                }
                None => {
                    let t = self.trimmed(j + 1, n);
                    self.push(t, TokenClass::String);
                    self.st = LexState::AccBlock;
                    self.i = n;
                    return false;
                }
            },
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use TokenClass as T;

    const CFG: LexConfig<'static> = LexConfig {
        keywords: &[
            "subgraph",
            "end",
            "participant",
            "as",
            "class",
            "section",
            "title",
        ],
        header_keywords: &[
            "flowchart",
            "graph",
            "sequenceDiagram",
            "architecture-beta",
            "gantt",
        ],
        line_comment: LineComment::Percent,
    };

    fn toks(src: &str) -> Vec<(&str, TokenClass)> {
        highlight_all(src, &CFG)
            .into_iter()
            .map(|h| (&src[h.span], h.class))
            .collect()
    }

    fn assert_wellformed(src: &str, spans: &[HighlightSpan]) {
        let mut prev = 0;
        for h in spans {
            assert!(
                h.span.start >= prev,
                "overlap/unsorted in {src:?}: {spans:?}"
            );
            assert!(h.span.start < h.span.end, "empty span");
            assert!(h.span.end <= src.len());
            assert!(src.is_char_boundary(h.span.start) && src.is_char_boundary(h.span.end));
            prev = h.span.end;
        }
    }

    #[test]
    fn header_keywords_identifiers_operators() {
        let t = toks("flowchart TD\n    A[Start] --> B{Ok?}\n    A & B ==> C\n");
        assert_eq!(t[0], ("flowchart", T::Header));
        assert_eq!(t[1], ("TD", T::Identifier));
        assert!(t.contains(&("-->", T::Operator)));
        assert!(t.contains(&("==>", T::Operator)));
        assert!(t.contains(&("&", T::Operator)));
        assert!(!t.contains(&("flowchart", T::Identifier)));
    }

    #[test]
    fn hyphenated_header_and_arrows_next_to_ids() {
        let t = toks("architecture-beta\nA-->B\nA-B\n");
        assert_eq!(t[0], ("architecture-beta", T::Header));
        assert_eq!(
            &t[1..4],
            &[
                ("A", T::Identifier),
                ("-->", T::Operator),
                ("B", T::Identifier)
            ]
        );
        assert_eq!(t[4], ("A-B", T::Identifier));
    }

    #[test]
    fn arrow_zoo() {
        for a in [
            "-->", "---", "-.->", "==>", "--o", "--x", "<-->", "->>", "-->>", "-->>", "--)", "-)",
            "<|--", "--|>", "..|>", "~~~", "<<-->>", "-.-", "->", "=>",
        ] {
            let src = format!("graph\nA {a} B\n");
            let t = toks(&src);
            assert!(t.contains(&(a, T::Operator)), "{a}: {t:?}");
        }
    }

    #[test]
    fn decoration_needs_boundary() {
        let t = toks("graph\nA --oB\n");
        assert!(t.contains(&("--", T::Operator)), "{t:?}");
        assert!(t.contains(&("oB", T::Identifier)));
    }

    #[test]
    fn edge_label_pipes_and_colons() {
        let t = toks("graph\nA -->|yes| B\nA:::cls\nB : text\n");
        assert_eq!(t.iter().filter(|x| x.0 == "|").count(), 2);
        assert!(t.contains(&(":::", T::Operator)));
        assert!(t.contains(&(":", T::Operator)));
    }

    #[test]
    fn strings_and_unterminated() {
        let t = toks("graph\nA[\"hello world\"] --> B[\"oops\n");
        assert!(t.contains(&("\"hello world\"", T::String)));
        assert!(t.contains(&("\"oops", T::Error)));
    }

    #[test]
    fn markdown_string_multiline() {
        let src = "graph\nA[\"`**bold**\nsecond line`\"] --> B\n";
        let t = toks(src);
        assert!(t.contains(&("\"`**bold**", T::MarkdownString)), "{t:?}");
        assert!(t.contains(&("second line`\"", T::MarkdownString)), "{t:?}");
        assert!(t.contains(&("B", T::Identifier)));
        let (_, st) = highlight_line("A[\"`open\n", LexState::Normal, &CFG);
        assert_eq!(st, LexState::MarkdownString);
    }

    #[test]
    fn numbers_dates_colors() {
        let t = toks("gantt\ntitle X\nsection s\nT :a1, 2024-01-15, 3d\nv 1.5 -2 7\nstyle A fill:#ff3300,stroke:#fff,x:#12345\n");
        assert!(t.contains(&("2024-01-15", T::Date)));
        assert!(t.contains(&("3d", T::Identifier)));
        assert!(t.contains(&("1.5", T::Number)));
        assert!(t.contains(&("-2", T::Number)));
        assert!(t.contains(&("7", T::Number)));
        assert!(t.contains(&("#ff3300", T::Color)));
        assert!(t.contains(&("#fff", T::Color)));
        assert!(!t.iter().any(|x| x.0 == "#12345"));
        assert!(t.contains(&("title", T::Keyword)));
    }

    #[test]
    fn date_glued_forms_are_not_dates() {
        let t = toks("gantt\n2024-01-15T10 2024-1-5\n");
        assert!(!t.iter().any(|x| x.1 == T::Date));
    }

    #[test]
    fn comments_and_directives() {
        let src =
            "%%{init: {\"theme\":\"dark\"}}%%\n%% note\nflowchart LR\n    A --> B %% trailing\n";
        let t = toks(src);
        assert_eq!(t[0].1, T::Directive);
        assert_eq!(t[1], ("%% note", T::Comment));
        assert_eq!(
            t[2],
            ("flowchart", T::Header),
            "header after directive and comment"
        );
        assert!(t.contains(&("%% trailing", T::Comment)));
    }

    #[test]
    fn multiline_directive() {
        let src = "%%{\n  init: {}\n}%% \nflowchart TD\n";
        let t = toks(src);
        assert_eq!(t[0], ("%%{", T::Directive));
        assert_eq!(t[1], ("  init: {}", T::Directive));
        assert_eq!(t[2], ("}%%", T::Directive));
        assert_eq!(t[3], ("flowchart", T::Header));
    }

    #[test]
    fn frontmatter() {
        let src = "---\ntitle: T\nconfig:\n  theme: dark\n---\nflowchart TD\nA-->B\n";
        let t = toks(src);
        assert_eq!(t[0], ("---", T::Frontmatter));
        assert_eq!(t[1], ("title: T", T::Frontmatter));
        assert_eq!(t[4], ("---", T::Frontmatter));
        assert_eq!(t[5], ("flowchart", T::Header));
        // `---` after the header is an edge operator, not frontmatter
        let t = toks("flowchart TD\n---\n");
        assert_eq!(t.last(), Some(&("---", T::Operator)));
    }

    #[test]
    fn metadata_block_multiline_with_braces_in_strings() {
        let src = "flowchart\nA@{ shape: rect, label: \"a}b\" }\nB@{\n  shape: x\n  nested: { k: 1 }\n} --> C\n";
        let t = toks(src);
        assert!(
            t.contains(&("@{ shape: rect, label: \"a}b\" }", T::Metadata)),
            "{t:?}"
        );
        assert!(t.contains(&("@{", T::Metadata)));
        assert!(t.contains(&("  nested: { k: 1 }", T::Metadata)));
        assert!(t.contains(&("}", T::Metadata)));
        assert!(t.contains(&("-->", T::Operator)));
        assert!(t.contains(&("C", T::Identifier)));
    }

    #[test]
    fn accessibility_forms() {
        let src = "graph\naccTitle: My title\naccDescr: one line\naccDescr {\n  many\n  lines\n}\nA-->B\n";
        let t = toks(src);
        assert!(t.contains(&("My title", T::String)));
        assert!(t.contains(&("one line", T::String)));
        assert!(t.contains(&("many", T::String)));
        assert!(t.contains(&("lines", T::String)));
        assert_eq!(t.iter().filter(|x| x.1 == T::Keyword).count(), 3);
        assert!(t.contains(&("-->", T::Operator)));
    }

    #[test]
    fn crlf_is_handled() {
        let src = "flowchart TD\r\n  A --> B %% c\r\n";
        let t = toks(src);
        assert!(t.contains(&("%% c", T::Comment)), "{t:?}");
        for h in highlight_all(src, &CFG) {
            assert!(!src[h.span.clone()].contains('\r'));
        }
    }

    #[test]
    fn slash_comments() {
        let cfg = LexConfig {
            line_comment: LineComment::SlashSlash,
            ..CFG
        };
        let src = "// hi\nA -> B // x\n";
        let t: Vec<_> = highlight_all(src, &cfg)
            .into_iter()
            .map(|h| (&src[h.span], h.class))
            .collect();
        assert_eq!(t[0], ("// hi", T::Comment));
        assert!(t.contains(&("// x", T::Comment)));
    }

    #[test]
    fn unicode_does_not_panic() {
        let src = "graph\n日本語 --> Ünï[\"é\"] 🙂 ->>\u{200b} #é \"`\u{301}\n";
        let spans = highlight_all(src, &CFG);
        assert_wellformed(src, &spans);
        assert!(spans.iter().any(|h| &src[h.span.clone()] == "日本語"));
    }

    #[test]
    fn oversized_input_is_skipped() {
        let big = "a ".repeat(MAX_INPUT_BYTES / 2 + 1);
        assert!(highlight_all(&big, &CFG).is_empty());
    }

    #[test]
    fn linear_time_50k() {
        let unit = "A1[\"label\"] --> B2 %% c\n";
        let src = unit.repeat(50_000 / unit.len() + 1);
        let start = std::time::Instant::now();
        let spans = highlight_all(&src, &CFG);
        let el = start.elapsed();
        assert!(!spans.is_empty());
        let bound = if cfg!(debug_assertions) { 500 } else { 20 };
        assert!(el.as_millis() < bound, "took {el:?}");
        // pathological single long line and long unterminated constructs
        for s in [
            "\"".repeat(50_000),
            "@{".repeat(25_000),
            "-".repeat(50_000),
            "%%{".repeat(16_000),
            "\"`".repeat(25_000),
        ] {
            let start = std::time::Instant::now();
            let sp = highlight_all(&s, &CFG);
            assert_wellformed(&s, &sp);
            assert!(start.elapsed().as_millis() < bound * 4, "pathological slow");
        }
    }

    #[test]
    fn resuming_from_cached_state_matches_full_run() {
        let src = "---\na: 1\n---\nflowchart TD\nA@{\n x: 1\n}\nB[\"`m\nn`\"]\n%%{\nx\n}%%\naccDescr {\nq\n}\nC-->D\n";
        let full = highlight_all(src, &CFG);
        let lines: Vec<&str> = src.split_inclusive('\n').collect();
        let mut states = vec![LexState::Start];
        for l in &lines {
            let (_, s) = highlight_line(l, *states.last().unwrap(), &CFG);
            states.push(s);
        }
        for k in 0..lines.len() {
            let mut st = states[k];
            let mut base: usize = lines[..k].iter().map(|l| l.len()).sum();
            let mut out = Vec::new();
            for l in &lines[k..] {
                let (sp, nx) = highlight_line(l, st, &CFG);
                out.extend(sp.into_iter().map(|h| HighlightSpan {
                    span: h.span.start + base..h.span.end + base,
                    class: h.class,
                }));
                st = nx;
                base += l.len();
            }
            let tail: Vec<_> = full
                .iter()
                .filter(|h| h.span.start >= lines[..k].iter().map(|l| l.len()).sum::<usize>())
                .cloned()
                .collect();
            assert_eq!(out, tail, "resume at line {k}");
        }
    }

    fn arb_source() -> impl Strategy<Value = String> {
        let frag = prop_oneof![
            Just("flowchart TD".to_owned()),
            Just("---".to_owned()),
            Just("%%{".to_owned()),
            Just("}%%".to_owned()),
            Just("%% c".to_owned()),
            Just("@{".to_owned()),
            Just("}".to_owned()),
            Just("{".to_owned()),
            Just("\"`".to_owned()),
            Just("`\"".to_owned()),
            Just("\"".to_owned()),
            Just("accDescr {".to_owned()),
            Just("accTitle: t".to_owned()),
            Just("-->".to_owned()),
            Just("#ff00ff".to_owned()),
            Just("2024-01-01".to_owned()),
            Just("\r\n".to_owned()),
            Just("\n".to_owned()),
            Just(" ".to_owned()),
            "[a-zA-Z0-9_]{1,6}",
            ".{0,8}",
        ];
        proptest::collection::vec(frag, 0..40).prop_map(|v| v.concat())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        #[test]
        fn never_panics_and_spans_are_wellformed(src in ".{0,300}") {
            let spans = highlight_all(&src, &CFG);
            assert_wellformed(&src, &spans);
        }

        #[test]
        fn structured_inputs_wellformed(src in arb_source()) {
            let spans = highlight_all(&src, &CFG);
            assert_wellformed(&src, &spans);
        }

        #[test]
        fn highlight_all_equals_per_line_concatenation(src in arb_source()) {
            let mut expect = Vec::new();
            let mut st = LexState::default();
            let mut base = 0;
            for l in src.split_inclusive('\n') {
                let (sp, nx) = highlight_line(l, st, &CFG);
                expect.extend(sp.into_iter().map(|h| HighlightSpan { span: h.span.start + base..h.span.end + base, class: h.class }));
                st = nx;
                base += l.len();
            }
            prop_assert_eq!(highlight_all(&src, &CFG), expect);
        }

        #[test]
        fn line_without_terminator_equals_with_terminator(line in "[^\n\r]{0,60}", st in 0u8..8) {
            let state = match st {
                0 => LexState::Start, 1 => LexState::AwaitHeader, 2 => LexState::Normal,
                3 => LexState::Frontmatter, 4 => LexState::DirectiveOpen { header_seen: true },
                5 => LexState::AccBlock, 6 => LexState::MetaBlock { depth: 2 },
                _ => LexState::MarkdownString,
            };
            let a = highlight_line(&line, state, &CFG);
            let b = highlight_line(&format!("{line}\r\n"), state, &CFG);
            prop_assert_eq!(a, b);
        }

        #[test]
        fn arbitrary_line_any_state_never_panics(line in ".{0,200}", depth in 0u32..5) {
            for state in [
                LexState::Start, LexState::AwaitHeader, LexState::Normal, LexState::Frontmatter,
                LexState::DirectiveOpen { header_seen: false }, LexState::AccBlock,
                LexState::MetaBlock { depth }, LexState::MarkdownString,
            ] {
                let (sp, _) = highlight_line(&line, state, &CFG);
                assert_wellformed(&line, &sp);
            }
        }
    }
}

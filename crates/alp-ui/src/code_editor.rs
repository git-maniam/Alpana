//! The Mermaid code editor (spec §9.1, §9.3).
//!
//! [`CodeEditor`] wraps [`egui::TextEdit::multiline`] with a custom layouter and adds a
//! line-number gutter, current-line and matching-bracket highlights, indentation guides,
//! diagnostics (squiggles, gutter icons, hover popovers, quick-fix requests), soft tabs,
//! auto-indent and outdent, font zoom, and a folded read-only block for the `%% @alpana`
//! layout data that lives outside the edit buffer.
//!
//! Colours never appear here: token colours come from [`CodeEditorCtx::color`], the editor
//! surface, gutter and guides from the [`Theme`] of the current egui appearance, and the rest
//! from `ui.visuals()`.
//!
//! # Performance
//!
//! The highlighted [`LayoutJob`] is cached by a hash of the text, the
//! palette and the font, so a frame without edits does no highlighting and no job building.
//! egui then caches the shaped galley per paragraph (line), so typing re-shapes only the edited
//! line. See `tests/perf.rs` for the 50,000-character measurement.
//!
//! The pure text helpers ([`BlockRules`], [`matching_bracket`], [`indent_lines`], …) are public
//! so the sync engine and tests can reuse them.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use alp_core::{Completion, HoverInfo};
use alp_mermaid_common::{Diagnostic, HighlightSpan, TokenClass};
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{
    Align, Color32, Event, FontId, Frame, Galley, Id, Key, Margin, Pos2, Rect, Sense, Shape,
    Stroke, TextBuffer, TextEdit, Ui, Vec2,
};

mod quickfix_menu;

pub use crate::problems::{byte_of, line_col};
use crate::problems::{paint_severity_icon, severity_color};
use crate::theme::{Appearance, Theme};
use quickfix_menu::FixMenu;

/// Smallest font size reachable with ⌘−.
pub const MIN_FONT_SIZE: f32 = 6.0;
/// The code font size every code pane starts at (Mermaid, Python and OpenTofu share one).
pub const DEFAULT_FONT_SIZE: f32 = 12.0;
/// Largest font size reachable with ⌘+.
pub const MAX_FONT_SIZE: f32 = 48.0;
/// Text longer than this (spec: parsers cap input at 10 MB) is shown unhighlighted.
pub const MAX_HIGHLIGHT_BYTES: usize = 10 * 1024 * 1024;

/// Everything the host supplies for one frame of the editor.
pub struct CodeEditorCtx<'a> {
    /// Lexer: returns classified byte ranges of the whole source (absolute offsets).
    /// May be unsorted, overlapping or out of range; the editor sanitises it. It is only called
    /// when the text, the palette or the font changed.
    pub highlight: &'a dyn Fn(&str) -> Vec<HighlightSpan>,
    /// Maps a token class to a colour (from the brand theme).
    pub color: &'a dyn Fn(TokenClass) -> Color32,
    /// Problems to show. Spans are byte ranges into the buffer.
    pub diagnostics: &'a [Diagnostic],
    /// The `%% @alpana` layout block, kept outside the buffer. When present it is shown as one
    /// folded grey line that can be expanded read-only.
    pub folded_tail: Option<&'a str>,
    /// Block all edits (selection and copy still work).
    pub read_only: bool,
    /// Completions at a caret position (the diagram type's `complete`). `None`: no popup.
    pub complete: Option<&'a CompleteFn<'a>>,
    /// What the pointer rests on (the diagram type's `hover`).
    pub hover: Option<&'a HoverFn<'a>>,
    /// The diagram type's keywords, offered by word completion (Option+Esc, Ctrl+Space).
    pub keywords: &'a [&'a str],
}

/// Host callback: completions at a byte offset of the buffer.
pub type CompleteFn<'a> = dyn Fn(&str, usize) -> Option<Completion> + 'a;
/// Host callback: hover content at a byte offset of the buffer.
pub type HoverFn<'a> = dyn Fn(&str, usize) -> Option<HoverInfo> + 'a;

impl<'a> CodeEditorCtx<'a> {
    /// A context with no diagnostics, no folded tail, editable.
    pub fn new(
        highlight: &'a dyn Fn(&str) -> Vec<HighlightSpan>,
        color: &'a dyn Fn(TokenClass) -> Color32,
    ) -> Self {
        Self {
            highlight,
            color,
            diagnostics: &[],
            folded_tail: None,
            read_only: false,
            complete: None,
            hover: None,
            keywords: &[],
        }
    }

    /// Set the keywords that word completion offers.
    #[must_use]
    pub fn keywords(mut self, keywords: &'a [&'a str]) -> Self {
        self.keywords = keywords;
        self
    }

    /// Set the completion and hover providers.
    #[must_use]
    pub fn assist(
        mut self,
        complete: Option<&'a CompleteFn<'a>>,
        hover: Option<&'a HoverFn<'a>>,
    ) -> Self {
        self.complete = complete;
        self.hover = hover;
        self
    }

    /// Set the diagnostics.
    #[must_use]
    pub fn diagnostics(mut self, diagnostics: &'a [Diagnostic]) -> Self {
        self.diagnostics = diagnostics;
        self
    }

    /// Set the folded layout block.
    #[must_use]
    pub fn folded_tail(mut self, tail: Option<&'a str>) -> Self {
        self.folded_tail = tail;
        self
    }

    /// Set read-only mode.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

/// What happened in the editor during one frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeEditorOutput {
    /// The buffer was edited (typing, paste, Tab, auto-indent, outdent, undo).
    pub changed: bool,
    /// The caret as a byte offset into the buffer.
    pub cursor_byte: usize,
    /// The non-empty selection as a sorted byte range.
    pub selection: Option<Range<usize>>,
    /// Index into `diagnostics` of the diagnostic whose gutter icon was clicked.
    pub clicked_diagnostic: Option<usize>,
    /// A quick fix was chosen from the ⌘. menu: `(diagnostic index, fix index)`, both into
    /// `CodeEditorCtx::diagnostics`. The host applies the fix.
    pub fix_chosen: Option<(usize, usize)>,
    /// ⌘Z was pressed. The editor's own undo is off: the host flushes pending typing and steps
    /// the document history, so code and canvas share one undo stack.
    pub undo_requested: bool,
    /// ⇧⌘Z (or ⌘Y) was pressed; see `undo_requested`.
    pub redo_requested: bool,
}

// ---------------------------------------------------------------------------------------------
// Block rules, auto-indent and outdent
// ---------------------------------------------------------------------------------------------

/// Which keywords open, continue or close an indented block. Defaults cover every Mermaid
/// diagram type in the spec; hosts can extend them per diagram type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockRules {
    /// Statement keywords that open a block closed by a closer (`subgraph`, `loop`, `alt`, …).
    /// A line ending in `{` always opens a block too.
    pub openers: Vec<String>,
    /// Keywords whose next line is indented but that have no closer (`section`).
    pub indent_only: Vec<String>,
    /// Keywords that continue a block at the opener's indent (`else`, `and`, `option`).
    pub continuations: Vec<String>,
    /// Lines that end a block (`end`, `}`).
    pub closers: Vec<String>,
}

impl Default for BlockRules {
    fn default() -> Self {
        let v = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        Self {
            openers: v(&[
                "subgraph",
                "loop",
                "alt",
                "opt",
                "par",
                "critical",
                "break",
                "rect",
                "namespace",
                "block",
                "box",
                "flow",
                "systemBoundary",
            ]),
            indent_only: v(&["section"]),
            continuations: v(&["else", "and", "option"]),
            closers: v(&["end", "}"]),
        }
    }
}

/// How a line participates in block structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Opens a block that a closer ends.
    Opener,
    /// Indents the next line but has no closer.
    IndentOnly,
    /// `else`-like: continues the enclosing block.
    Continuation,
    /// `end` or `}`.
    Closer,
    /// Anything else (including blank lines and comments).
    Other,
}

/// Classify one source line (without its newline) under `rules`.
pub fn classify_line(line: &str, rules: &BlockRules) -> LineKind {
    let t = line.trim();
    if t.is_empty() || t.starts_with("%%") {
        return LineKind::Other;
    }
    let code = t.find("%%").map_or(t, |i| t[..i].trim_end());
    if code.is_empty() {
        return LineKind::Other;
    }
    if rules.closers.iter().any(|c| c == code) {
        return LineKind::Closer;
    }
    if code.ends_with('{') {
        return LineKind::Opener;
    }
    let word_end = code
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(code.len());
    let word = &code[..word_end];
    if word.is_empty() {
        return LineKind::Other;
    }
    // `alt --> b` is an edge from a node called `alt`, not a block.
    let rest = code[word_end..].trim_start();
    if rest.starts_with(['-', '=', '<', '>', '~', '.', '|']) {
        return LineKind::Other;
    }
    let is = |list: &[String]| list.iter().any(|k| k == word);
    if is(&rules.openers) {
        LineKind::Opener
    } else if is(&rules.continuations) {
        LineKind::Continuation
    } else if is(&rules.indent_only) {
        LineKind::IndentOnly
    } else {
        LineKind::Other
    }
}

fn leading_ws(line: &str) -> &str {
    let end = line
        .find(|c: char| c != ' ' && c != '\t')
        .unwrap_or(line.len());
    &line[..end]
}

/// Byte offset of the start of the line containing `byte`.
fn line_start_of(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |i| i + 1)
}

/// Byte offset of the end of the line containing `byte` (at its `\n`, or the end of the text).
fn line_end_of(text: &str, byte: usize) -> usize {
    text[byte..].find('\n').map_or(text.len(), |i| byte + i)
}

fn floor_boundary(text: &str, mut byte: usize) -> usize {
    byte = byte.min(text.len());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

/// The string to insert for Return at `cursor`: `"\n"` plus the indent of the current line,
/// plus one `tab_width` step when the text before the caret opens a block.
pub fn newline_with_indent(
    text: &str,
    cursor: usize,
    rules: &BlockRules,
    tab_width: usize,
) -> String {
    let cursor = floor_boundary(text, cursor);
    let ls = line_start_of(text, cursor);
    let before = &text[ls..cursor];
    let mut indent = leading_ws(before).to_owned();
    let after = &text[cursor..line_end_of(text, cursor)];
    let closes_here = classify_line(after, rules) == LineKind::Closer;
    if !closes_here
        && matches!(
            classify_line(before, rules),
            LineKind::Opener | LineKind::IndentOnly | LineKind::Continuation
        )
    {
        indent.push_str(&" ".repeat(tab_width));
    }
    format!("\n{indent}")
}

/// When the line holding `cursor` is a closer (`end`, `}`) or continuation (`else`) and the
/// caret sits at its end, the whitespace it should be indented with to line up with the block it
/// closes, as `(line_start..indent_end, new_indent)`. `None` when it is already aligned, is not
/// such a line, or no opener matches.
pub fn outdent_for_closer(
    text: &str,
    cursor: usize,
    rules: &BlockRules,
) -> Option<(Range<usize>, String)> {
    let cursor = floor_boundary(text, cursor);
    let ls = line_start_of(text, cursor);
    let le = line_end_of(text, cursor);
    let line = text[ls..le].trim_end_matches('\r');
    if !text[cursor..le].trim().is_empty() {
        return None;
    }
    if !matches!(
        classify_line(line, rules),
        LineKind::Closer | LineKind::Continuation
    ) {
        return None;
    }
    let mut stack: Vec<&str> = Vec::new();
    for l in text[..ls].split('\n') {
        match classify_line(l, rules) {
            LineKind::Opener => stack.push(leading_ws(l)),
            LineKind::Closer => {
                stack.pop();
            }
            _ => {}
        }
    }
    let want = *stack.last()?;
    let have = leading_ws(line);
    if want == have {
        return None;
    }
    Some((ls..ls + have.len(), want.to_owned()))
}

/// The byte range of the lines a block-indent touches: whole lines from the one containing
/// `sel.start` through the one containing `sel.end` (a selection ending at column 0 of a line
/// does not include that line).
fn region_of(text: &str, sel: &Range<usize>) -> Range<usize> {
    let first = line_start_of(text, sel.start);
    let end = if sel.end > sel.start && text.as_bytes()[sel.end - 1] == b'\n' {
        sel.end
    } else {
        line_end_of(text, sel.end)
    };
    first..end
}

fn reindent(text: &str, sel: Range<usize>, width: usize, outdent: bool) -> (String, Range<usize>) {
    let sel =
        floor_boundary(text, sel.start.min(sel.end))..floor_boundary(text, sel.end.max(sel.start));
    let region = region_of(text, &sel);
    let mut out = String::with_capacity(text.len() + 16);
    out.push_str(&text[..region.start]);
    let mut new_sel = [None, None];
    let mut delta: isize = 0;
    let mut old = region.start;
    for (n, line) in text[region.clone()].split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let new_start = out.len();
        // How much this line grows (>0) or shrinks (<0), and how many leading bytes go.
        let (add, remove) = if outdent {
            let ws = leading_ws(line);
            let r = if ws.starts_with('\t') {
                1
            } else {
                ws.bytes().take(width).take_while(|&b| b == b' ').count()
            };
            (0, r)
        } else if line.trim().is_empty() {
            (0, 0)
        } else {
            (width, 0)
        };
        out.push_str(&" ".repeat(add));
        out.push_str(&line[remove..]);
        for (k, p) in [sel.start, sel.end].into_iter().enumerate() {
            if new_sel[k].is_none() && p >= old && p <= old + line.len() {
                let off = p - old;
                let mapped = if outdent {
                    new_start + off.saturating_sub(remove)
                } else if p == sel.start && sel.start != sel.end && off == 0 {
                    new_start
                } else {
                    new_start + add + off
                };
                new_sel[k] = Some(mapped);
            }
        }
        delta += add as isize - remove as isize;
        old += line.len() + 1;
    }
    out.push_str(&text[region.end..]);
    let map =
        |p: usize, got: Option<usize>| got.unwrap_or_else(|| (p as isize + delta).max(0) as usize);
    let (s, e) = (map(sel.start, new_sel[0]), map(sel.end, new_sel[1]));
    let len = out.len();
    (out, s.min(len)..e.min(len))
}

/// Indent every non-blank line touched by `sel` by `width` spaces. Returns the new text and the
/// adjusted selection.
pub fn indent_lines(text: &str, sel: Range<usize>, width: usize) -> (String, Range<usize>) {
    reindent(text, sel, width, false)
}

/// Remove up to `width` leading spaces (or one tab) from every line touched by `sel`.
pub fn outdent_lines(text: &str, sel: Range<usize>, width: usize) -> (String, Range<usize>) {
    reindent(text, sel, width, true)
}

// ---------------------------------------------------------------------------------------------
// Brackets and diagnostics lookup
// ---------------------------------------------------------------------------------------------

/// Space between the gutter and the first column of text, in points.
const TEXT_INSET: f32 = 12.0;
/// Only look this far for a matching bracket, to keep a frame cheap on huge documents.
const BRACKET_SCAN_LIMIT: usize = 200_000;

/// The bracket (`[ ] ( ) { }`) or quote (`"`) next to the caret and its partner, as byte
/// offsets `(under_caret, partner)`. The character before the caret wins over the one after.
/// Quotes pair up in order within their line.
pub fn matching_bracket(text: &str, cursor: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let cursor = cursor.min(bytes.len());
    let candidates = [
        cursor.checked_sub(1),
        (cursor < bytes.len()).then_some(cursor),
    ];
    for p in candidates.into_iter().flatten() {
        let b = bytes[p];
        let (open, close, forward) = match b {
            b'[' => (b'[', b']', true),
            b'(' => (b'(', b')', true),
            b'{' => (b'{', b'}', true),
            b']' => (b'[', b']', false),
            b')' => (b'(', b')', false),
            b'}' => (b'{', b'}', false),
            b'"' => {
                let ls = line_start_of(text, p);
                let le = line_end_of(text, p);
                let quotes: Vec<usize> = (ls..le).filter(|&i| bytes[i] == b'"').collect();
                let idx = quotes.iter().position(|&q| q == p)?;
                if let Some(&partner) = quotes.get(idx ^ 1) {
                    return Some((p, partner));
                }
                continue;
            }
            _ => continue,
        };
        let mut depth = 0usize;
        if forward {
            let end = bytes.len().min(p.saturating_add(BRACKET_SCAN_LIMIT));
            for (i, &c) in bytes.iter().enumerate().take(end).skip(p) {
                if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((p, i));
                    }
                }
            }
        } else {
            let start = p.saturating_sub(BRACKET_SCAN_LIMIT);
            for i in (start..=p).rev() {
                let c = bytes[i];
                if c == close {
                    depth += 1;
                } else if c == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((p, i));
                    }
                }
            }
        }
    }
    None
}

/// The most severe diagnostic whose span covers `byte` (first wins on ties). With
/// `inclusive_end` a caret at the end of the span counts; with `need_fix` only diagnostics that
/// have quick fixes are considered. Empty spans match their own offset.
pub fn diagnostic_at(
    diags: &[Diagnostic],
    byte: usize,
    inclusive_end: bool,
    need_fix: bool,
) -> Option<usize> {
    diags
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            let (s, e) = (d.span.start, d.span.end);
            (!need_fix || !d.fixes.is_empty())
                && s <= byte
                && (byte < e || (inclusive_end && byte == e) || (s == e && byte == s))
        })
        .min_by_key(|(i, d)| (d.severity, *i))
        .map(|(i, _)| i)
}

// ---------------------------------------------------------------------------------------------
// Line index
// ---------------------------------------------------------------------------------------------

/// Line start offsets in bytes and in chars, for fast byte/char/line conversions. A text ending
/// in `\n` has a final empty line, like egui's galley.
#[derive(Debug, Clone, Default)]
pub struct LineIndex {
    starts: Vec<usize>,
    char_starts: Vec<usize>,
}

impl LineIndex {
    /// Index `text`.
    pub fn new(text: &str) -> Self {
        let mut starts = vec![0];
        let mut char_starts = vec![0];
        let mut chars = 0;
        for (i, c) in text.char_indices() {
            chars += 1;
            if c == '\n' {
                starts.push(i + 1);
                char_starts.push(chars);
            }
        }
        Self {
            starts,
            char_starts,
        }
    }

    /// Number of lines (at least 1).
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// The 0-based line containing `byte`.
    pub fn line_of(&self, byte: usize) -> usize {
        self.starts
            .partition_point(|&s| s <= byte)
            .saturating_sub(1)
    }

    /// The 0-based line containing char index `ch`.
    pub fn line_of_char(&self, ch: usize) -> usize {
        self.char_starts
            .partition_point(|&s| s <= ch)
            .saturating_sub(1)
    }

    /// Char index of a byte offset (clamped, snapped back to a char boundary).
    pub fn char_of(&self, text: &str, byte: usize) -> usize {
        let byte = floor_boundary(text, byte);
        let l = self.line_of(byte);
        self.char_starts[l] + text[self.starts[l]..byte].chars().count()
    }

    /// Byte offset of a char index (clamped to the text).
    pub fn byte_of_char(&self, text: &str, ch: usize) -> usize {
        let l = self.line_of_char(ch);
        let start = self.starts[l];
        let want = ch - self.char_starts[l];
        text[start..]
            .char_indices()
            .nth(want)
            .map_or(text.len(), |(i, _)| start + i)
    }

    /// Byte range of line `line` without its `\n`.
    pub fn line_range(&self, text: &str, line: usize) -> Range<usize> {
        let s = self.starts[line];
        let e = self.starts.get(line + 1).map_or(text.len(), |&n| n - 1);
        s..e
    }

    /// Char index of the start of line `line`.
    pub fn line_start_char(&self, line: usize) -> usize {
        self.char_starts[line]
    }
}

/// Indent level (in `tab_width` steps) per line; blank lines take the smaller of the levels
/// around them so guides stay continuous.
fn guide_levels(text: &str, index: &LineIndex, tab_width: usize) -> Vec<u16> {
    let tab_width = tab_width.max(1);
    let n = index.line_count();
    let mut levels: Vec<Option<u16>> = (0..n)
        .map(|l| {
            let line = &text[index.line_range(text, l)];
            if line.trim().is_empty() {
                return None;
            }
            let cols: usize = leading_ws(line)
                .chars()
                .map(|c| if c == '\t' { tab_width } else { 1 })
                .sum();
            Some(u16::try_from(cols / tab_width).unwrap_or(u16::MAX))
        })
        .collect();
    let mut next: Vec<u16> = vec![0; n + 1];
    for l in (0..n).rev() {
        next[l] = levels[l].unwrap_or(next[l + 1]);
    }
    let mut prev = 0u16;
    for l in 0..n {
        match levels[l] {
            Some(v) => prev = v,
            None => levels[l] = Some(prev.min(next[l])),
        }
    }
    levels.into_iter().map(|v| v.unwrap_or(0)).collect()
}

// ---------------------------------------------------------------------------------------------
// Layout cache
// ---------------------------------------------------------------------------------------------

fn hash_of(value: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

const ALL_CLASSES: [TokenClass; 15] = [
    TokenClass::Plain,
    TokenClass::Header,
    TokenClass::Frontmatter,
    TokenClass::Directive,
    TokenClass::Comment,
    TokenClass::Keyword,
    TokenClass::Identifier,
    TokenClass::String,
    TokenClass::MarkdownString,
    TokenClass::Operator,
    TokenClass::Number,
    TokenClass::Date,
    TokenClass::Color,
    TokenClass::Metadata,
    TokenClass::Error,
];

/// Clamp, sort and de-overlap lexer output into gap-free `(range, class)` pieces.
fn sanitize_spans(text: &str, spans: Vec<HighlightSpan>) -> Vec<(Range<usize>, TokenClass)> {
    let mut spans: Vec<(Range<usize>, TokenClass)> = spans
        .into_iter()
        .map(|s| {
            (
                floor_boundary(text, s.span.start)..floor_boundary(text, s.span.end),
                s.class,
            )
        })
        .filter(|(r, _)| r.start < r.end)
        .collect();
    spans.sort_by_key(|(r, _)| (r.start, r.end));
    let mut out = Vec::with_capacity(spans.len());
    let mut pos = 0;
    for (r, class) in spans {
        let start = r.start.max(pos);
        if r.end > start {
            out.push((start..r.end, class));
            pos = r.end;
        }
    }
    out
}

#[derive(Default)]
struct Cache {
    valid: bool,
    text_hash: u64,
    text_len: usize,
    style_hash: u64,
    job: LayoutJob,
    index: LineIndex,
    guides: Vec<u16>,
}

struct Style<'a> {
    font: &'a FontId,
    line_height: f32,
    tab_width: usize,
}

impl Cache {
    fn invalidate(&mut self) {
        self.valid = false;
    }

    /// Rebuild the job, line index and guides if anything they depend on changed.
    fn ensure(&mut self, text: &str, style: &Style<'_>, cx: &CodeEditorCtx<'_>) {
        let text_hash = hash_of(text);
        let palette: Vec<[u8; 4]> = ALL_CLASSES
            .iter()
            .map(|&c| (cx.color)(c).to_array())
            .collect();
        let style_hash = hash_of((
            palette,
            style.font.size.to_bits(),
            style.line_height.to_bits(),
            style.tab_width,
        ));
        if self.valid
            && self.text_hash == text_hash
            && self.text_len == text.len()
            && self.style_hash == style_hash
        {
            return;
        }
        let spans = if text.len() <= MAX_HIGHLIGHT_BYTES {
            sanitize_spans(text, (cx.highlight)(text))
        } else {
            Vec::new()
        };
        let fmt = |class: TokenClass| TextFormat {
            font_id: style.font.clone(),
            color: (cx.color)(class),
            line_height: Some(style.line_height),
            ..Default::default()
        };
        let mut job = LayoutJob {
            keep_trailing_whitespace: true,
            ..Default::default()
        };
        let mut pos = 0;
        for (r, class) in &spans {
            if r.start > pos {
                job.append(&text[pos..r.start], 0.0, fmt(TokenClass::Plain));
            }
            job.append(&text[r.start..r.end], 0.0, fmt(*class));
            pos = r.end;
        }
        if pos < text.len() || job.sections.is_empty() {
            job.append(&text[pos..], 0.0, fmt(TokenClass::Plain));
        }
        self.index = LineIndex::new(text);
        self.guides = guide_levels(text, &self.index, style.tab_width);
        self.job = job;
        self.text_hash = text_hash;
        self.text_len = text.len();
        self.style_hash = style_hash;
        self.valid = true;
    }
}

// ---------------------------------------------------------------------------------------------
// The widget
// ---------------------------------------------------------------------------------------------

/// A Mermaid source editor. Keep one per open document: it owns the layout cache and any pending
/// cursor/scroll requests.
pub struct CodeEditor {
    id: Id,
    font_size: f32,
    soft_wrap: bool,
    tab_width: usize,
    rules: BlockRules,
    cache: Cache,
    pending_selection: Option<Range<usize>>,
    pending_scroll: Option<usize>,
    last_len: usize,
    /// The completion popup shown in the last frame.
    popup: Option<Popup>,
    /// The caret position (hash of text and caret) where Esc or an accepted entry closed the popup.
    dismissed: Option<u64>,
    /// The last completion query and its answer, so an idle frame asks nothing.
    last_query: Option<(u64, Option<Completion>)>,
    /// The last word-completion query and its answer.
    last_words: Option<(u64, Option<Completion>)>,
    /// The ⌘. quick-fix menu, when open.
    fix_menu: Option<FixMenu>,
}

/// An open completion popup.
struct Popup {
    completion: Completion,
    sel: usize,
    /// Opened by an explicit request (Option+Esc, Ctrl+Space) rather than by the diagram type.
    explicit: bool,
}

fn query_key(text: &str, cursor: usize) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    cursor.hash(&mut h);
    h.finish()
}

/// Keys the open completion popup takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PopupKey {
    Up,
    Down,
    Close,
    Accept,
}

fn popup_key(ev: &Event) -> Option<PopupKey> {
    let Event::Key {
        key,
        pressed: true,
        modifiers: m,
        ..
    } = ev
    else {
        return None;
    };
    if m.command || m.alt || m.ctrl || m.shift {
        return None;
    }
    match key {
        Key::ArrowUp => Some(PopupKey::Up),
        Key::ArrowDown => Some(PopupKey::Down),
        Key::Escape => Some(PopupKey::Close),
        Key::Enter | Key::Tab => Some(PopupKey::Accept),
        _ => None,
    }
}

/// What the scroll-area closure hands back to the rest of `show`.
struct Shown {
    te: egui::text_edit::TextEditOutput,
    tail_row: Option<(Rect, bool)>,
    view: Rect,
    bg_slot: egui::layers::ShapeIdx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Special {
    Tab { shift: bool },
    Enter,
    FontUp,
    FontDown,
    QuickFix,
    Complete,
    Undo,
    Redo,
}

fn special_of(ev: &Event, read_only: bool) -> Option<Special> {
    let Event::Key {
        key,
        pressed: true,
        modifiers: m,
        ..
    } = ev
    else {
        return None;
    };
    let plain = !m.command && !m.alt && !m.ctrl;
    match key {
        Key::Tab if plain && !read_only => Some(Special::Tab { shift: m.shift }),
        Key::Enter if plain && !read_only => Some(Special::Enter),
        Key::Equals | Key::Plus if m.command && !m.alt => Some(Special::FontUp),
        Key::Minus if m.command && !m.alt => Some(Special::FontDown),
        Key::Period if m.command && !m.alt && !m.shift => Some(Special::QuickFix),
        Key::Escape if m.alt && !m.command && !m.ctrl && !read_only => Some(Special::Complete),
        Key::Space if m.ctrl && !m.command && !m.alt && !read_only => Some(Special::Complete),
        Key::Z if m.command && !m.alt && !read_only => Some(if m.shift {
            Special::Redo
        } else {
            Special::Undo
        }),
        Key::Y if m.command && !m.alt && !m.shift && !read_only => Some(Special::Redo),
        _ => None,
    }
}

/// `(anchor_byte, primary_byte)` of the stored selection, clamped to the text.
fn state_selection(text: &str, state: &egui::text_edit::TextEditState) -> (usize, usize) {
    match state.cursor.char_range() {
        Some(r) => {
            let at = |c: CCursor| {
                text.char_indices()
                    .nth(c.index.0)
                    .map_or(text.len(), |(i, _)| i)
            };
            (at(r.secondary), at(r.primary))
        }
        None => (0, 0),
    }
}

fn set_state_selection(
    text: &str,
    state: &mut egui::text_edit::TextEditState,
    anchor: usize,
    primary: usize,
) {
    let ch = |b: usize| text[..floor_boundary(text, b)].chars().count();
    state.cursor.set_char_range(Some(CCursorRange {
        primary: CCursor::new(ch(primary)),
        secondary: CCursor::new(ch(anchor)),
        h_pos: None,
    }));
}

fn shared_font_key() -> Id {
    Id::unique("alpana_code_font_size")
}

/// The code font size in effect for every code pane (Mermaid, Python, OpenTofu).
#[must_use]
pub fn shared_font_size(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(shared_font_key()))
        .unwrap_or(DEFAULT_FONT_SIZE)
        .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
}

/// The `[−] 10 px [+]` control of a code header. Returns the size in use.
pub fn font_size_controls(ui: &mut egui::Ui) -> f32 {
    let mut size = shared_font_size(ui.ctx());
    let step = |ui: &mut egui::Ui, glyph: &str, label: &str| {
        let r = ui.small_button(glyph);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        r.on_hover_text(label).clicked()
    };
    if step(ui, "+", "Increase code font size") {
        size = (size + 1.0).min(MAX_FONT_SIZE);
    }
    ui.label(format!("{size:.0} px"));
    if step(ui, "\u{2212}", "Decrease code font size") {
        size = (size - 1.0).max(MIN_FONT_SIZE);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(shared_font_key(), size));
    size
}

impl CodeEditor {
    /// The widget id, for focus queries.
    pub fn id(&self) -> Id {
        self.id
    }

    /// A new editor. `id` identifies it among others (any hashable value).
    pub fn new(id: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id),
            font_size: DEFAULT_FONT_SIZE,
            soft_wrap: false,
            tab_width: 4,
            rules: BlockRules::default(),
            cache: Cache::default(),
            pending_selection: None,
            pending_scroll: None,
            last_len: 0,
            popup: None,
            dismissed: None,
            last_query: None,
            last_words: None,
            fix_menu: None,
        }
    }

    /// Initial font size in points (default 12, shared by all code panes). ⌘+ and ⌘− change it at runtime.
    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self
    }

    /// Wrap long lines (default off: the editor scrolls horizontally).
    #[must_use]
    pub fn soft_wrap(mut self, soft_wrap: bool) -> Self {
        self.soft_wrap = soft_wrap;
        self
    }

    /// Spaces inserted by Tab and used for auto-indent (default 4; clamped to 1..=8).
    #[must_use]
    pub fn tab_width(mut self, width: usize) -> Self {
        self.tab_width = width.clamp(1, 8);
        self.cache.invalidate();
        self
    }

    /// Replace the block keyword lists used for auto-indent and outdent.
    #[must_use]
    pub fn block_rules(mut self, rules: BlockRules) -> Self {
        self.rules = rules;
        self
    }

    /// Toggle soft wrap on an existing editor.
    pub fn set_soft_wrap(&mut self, soft_wrap: bool) {
        self.soft_wrap = soft_wrap;
    }

    /// Replace the block rules on an existing editor (for example after the diagram type changed).
    pub fn set_block_rules(&mut self, rules: BlockRules) {
        self.rules = rules;
    }

    /// Force the highlighter to run again on the next frame (call when the lexer changed, for
    /// example after switching diagram type without editing the text).
    pub fn invalidate_highlight(&mut self) {
        self.cache.invalidate();
    }

    /// The font size currently in effect for the editor with this `id` (after ⌘+/⌘−).
    pub fn stored_font_size(ctx: &egui::Context, id: impl Hash + std::fmt::Debug) -> Option<f32> {
        ctx.data(|d| d.get_temp::<f32>(Id::unique(id).with("font_size")))
    }

    /// Put the caret at `byte`, focus the editor and scroll the caret into view on the next
    /// frame. Used for Problems-panel click-through.
    pub fn set_cursor(&mut self, byte: usize) {
        self.set_selection(byte..byte);
    }

    /// Select `range` (bytes), focus the editor and scroll to its start on the next frame.
    pub fn set_selection(&mut self, range: Range<usize>) {
        self.pending_scroll = Some(range.start);
        self.pending_selection = Some(range);
    }

    /// A caret or selection request (`set_cursor`, `set_selection`) has not been applied yet.
    pub fn has_pending_selection(&self) -> bool {
        self.pending_selection.is_some()
    }

    /// Scroll `byte` into view (centered) on the next frame without moving the caret.
    pub fn scroll_to(&mut self, byte: usize) {
        self.pending_scroll = Some(byte);
    }

    /// Show the editor filling the available space and return what happened this frame.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        text: &mut String,
        cx: &CodeEditorCtx<'_>,
    ) -> CodeEditorOutput {
        let ctx = ui.ctx().clone();
        let id = self.id;
        let font_key = id.with("font_size");
        let mut font_size = ctx
            .data(|d| d.get_temp::<f32>(shared_font_key()))
            .unwrap_or(self.font_size)
            .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let mut out = CodeEditorOutput::default();
        let mut changed = false;
        let tab_width = self.tab_width;

        // 1. Keys we own. They are removed from the input before the TextEdit sees them.
        let focused = ctx.memory(|m| m.has_focus(id));
        let mut quickfix = false;
        let mut explicit = false;
        let pending_key = id.with("deferred_events");
        // Events held back from the previous frame are replayed only if we still have focus.
        let deferred = ctx.data_mut(|d| d.remove_temp::<Vec<Event>>(pending_key));
        // The completion popup takes Up, Down, Esc, Enter and Tab while it is open.
        while (self.popup.is_some() || self.fix_menu.is_some()) && !cx.read_only {
            let Some(pos) = ctx.input(|i| i.events.iter().position(|e| popup_key(e).is_some()))
            else {
                break;
            };
            let ev = ctx.input_mut(|i| i.events.remove(pos));
            if let Some(menu) = self.fix_menu.as_mut() {
                let n = menu.len(cx.diagnostics);
                match popup_key(&ev) {
                    Some(PopupKey::Up) if n > 0 => menu.sel = (menu.sel + n - 1) % n,
                    Some(PopupKey::Down) if n > 0 => menu.sel = (menu.sel + 1) % n,
                    Some(PopupKey::Accept) => {
                        if let (Some(d), true) = (menu.diag, menu.sel < n) {
                            out.fix_chosen = Some((d, menu.sel));
                        }
                        self.fix_menu = None;
                    }
                    Some(PopupKey::Close) => {
                        self.fix_menu = None;
                        // egui drops focus on Esc; the editor keeps it.
                        ctx.memory_mut(|m| m.request_focus(id));
                    }
                    _ => {}
                }
                ctx.request_repaint();
                continue;
            }
            let n = self.popup.as_ref().map_or(0, |p| p.completion.items.len());
            match popup_key(&ev) {
                Some(PopupKey::Up) => {
                    if let Some(p) = self.popup.as_mut() {
                        p.sel = (p.sel + n.max(1) - 1) % n.max(1);
                    }
                }
                Some(PopupKey::Down) => {
                    if let Some(p) = self.popup.as_mut() {
                        p.sel = (p.sel + 1) % n.max(1);
                    }
                }
                Some(PopupKey::Close) => {
                    let st = TextEdit::load_state(&ctx, id).unwrap_or_default();
                    let (_, cur) = state_selection(text, &st);
                    self.dismissed = Some(query_key(text, cur));
                    self.popup = None;
                    // egui drops focus on Esc; the editor keeps it.
                    ctx.memory_mut(|m| m.request_focus(id));
                }
                Some(PopupKey::Accept) => {
                    if let Some(p) = self.popup.take() {
                        changed |= self.accept_completion(&ctx, text, &p.completion, p.sel);
                    }
                }
                None => {}
            }
            ctx.request_repaint();
        }
        if focused {
            if let Some(mut deferred) = deferred {
                ctx.input_mut(|i| {
                    deferred.append(&mut i.events);
                    i.events = deferred;
                });
            }
            loop {
                let first = ctx.input(|i| {
                    i.events
                        .iter()
                        .position(|e| special_of(e, cx.read_only).is_some())
                });
                match first {
                    None => break,
                    Some(0) => {
                        let ev = ctx.input_mut(|i| i.events.remove(0));
                        match special_of(&ev, cx.read_only) {
                            Some(Special::FontUp) => {
                                font_size = (font_size + 1.0).min(MAX_FONT_SIZE)
                            }
                            Some(Special::FontDown) => {
                                font_size = (font_size - 1.0).max(MIN_FONT_SIZE)
                            }
                            Some(Special::QuickFix) => quickfix = true,
                            Some(Special::Complete) => explicit = true,
                            Some(Special::Undo) => out.undo_requested = true,
                            Some(Special::Redo) => out.redo_requested = true,
                            Some(Special::Tab { shift }) => {
                                changed |= self.apply_tab(&ctx, text, shift);
                            }
                            Some(Special::Enter) => {
                                changed |= self.apply_enter(&ctx, text);
                            }
                            None => {}
                        }
                    }
                    Some(k) => {
                        // Text typed earlier in this frame must reach the buffer first.
                        let rest = ctx.input_mut(|i| i.events.split_off(k));
                        ctx.data_mut(|d| d.insert_temp(pending_key, rest));
                        ctx.request_repaint();
                        break;
                    }
                }
            }
            ctx.data_mut(|d| {
                d.insert_temp(font_key, font_size);
                d.insert_temp(shared_font_key(), font_size);
            });
        }

        // 2. Programmatic selection (Problems panel click-through).
        if let Some(range) = self.pending_selection.take() {
            let mut st = TextEdit::load_state(&ctx, id).unwrap_or_default();
            let (a, b) = (
                floor_boundary(text, range.start),
                floor_boundary(text, range.end),
            );
            set_state_selection(text, &mut st, a, b);
            TextEdit::store_state(&ctx, id, st);
            ctx.memory_mut(|m| m.request_focus(id));
        }

        if quickfix && !cx.read_only {
            let st = TextEdit::load_state(&ctx, id).unwrap_or_default();
            let (_, cur) = state_selection(text, &st);
            self.fix_menu = Some(FixMenu {
                diag: diagnostic_at(cx.diagnostics, cur, true, true),
                sel: 0,
                key: None,
            });
            self.popup = None;
            ctx.request_repaint();
        }
        if explicit {
            // An explicit request overrides an earlier Esc at this caret.
            self.dismissed = None;
            self.fix_menu = None;
        }

        // 3. Layout.
        let font_id = FontId::monospace(font_size);
        let (row_h, cw, line_h) = ui.fonts_mut(|f| {
            let rh = f.row_height(&font_id);
            (rh, f.glyph_width(&font_id, 'M'), rh)
        });
        let line_h = line_h + ui.spacing().extra_text_line_spacing;
        let style = Style {
            font: &font_id,
            line_height: line_h,
            tab_width,
        };
        self.cache.ensure(text, &style, cx);

        let total_lines = self.cache.index.line_count() + usize::from(cx.folded_tail.is_some());
        let digits = total_lines.to_string().len().max(2);
        let icon_w = 16.0;
        let gutter_w = icon_w + digits as f32 * cw + 14.0;
        let avail = ui.available_size();
        let wrap_width = (avail.x - gutter_w - TEXT_INSET - 6.0).max(40.0);
        let longest = text
            .split('\n')
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        let edit_width = if self.soft_wrap {
            wrap_width
        } else {
            (longest as f32 * cw + 40.0).max(wrap_width)
        };
        // With a folded layout block the editor is only as tall as its text (at least one row), so
        // the block sits right below the last line; otherwise it fills the viewport so a click in
        // the empty area below the text still focuses the editor.
        let rows = if cx.folded_tail.is_some() {
            self.cache.index.line_count().max(1)
        } else {
            ((avail.y / line_h).floor() as usize).max(1)
        };

        let soft_wrap = self.soft_wrap;
        let mut scroll_target = self.pending_scroll.take();
        let mut mutated_after = false;
        let rules = self.rules.clone();
        let prev_len = self.last_len;
        let cache = &mut self.cache;

        let scroll = egui::ScrollArea::both()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let view = ui.clip_rect();
                let painter = ui.painter().clone();
                let bg_slot = painter.add(Shape::Noop);

                let mut layouter = |ui: &Ui, buf: &dyn TextBuffer, wrap: f32| -> Arc<Galley> {
                    let style = Style { font: &font_id, line_height: line_h, tab_width };
                    cache.ensure(buf.as_str(), &style, cx);
                    let mut job = cache.job.clone();
                    job.wrap.max_width = if soft_wrap { wrap } else { f32::INFINITY };
                    ui.fonts_mut(|f| f.layout_job(job))
                };

                let te = ui
                    .horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(gutter_w);
                        let mut edit = |buf: &mut dyn TextBuffer, layouter: &mut dyn FnMut(&Ui, &dyn TextBuffer, f32) -> Arc<Galley>| {
                            TextEdit::multiline(buf)
                                .id(id)
                                .font(font_id.clone())
                                .frame(Frame::NONE.inner_margin(Margin { left: TEXT_INSET as i8, right: 6, top: 2, bottom: 2 }))
                                .desired_width(edit_width)
                                .desired_rows(rows)
                                .lock_focus(true)
                                .hint_text("Mermaid code")
                                .layouter(layouter)
                                .show(ui)
                        };
                        if cx.read_only {
                            let mut ro: &str = text.as_str();
                            edit(&mut ro, &mut layouter)
                        } else {
                            edit(text, &mut layouter)
                        }
                    })
                    .inner;

                alp_canvas::name_widget(&ctx, id, &alp_i18n::tr("code-a11y-editor"));
                let text_now: &str = text.as_str();
                // A read-only buffer cannot change, even though egui flags the key presses it ignored.
                let edited = te.response.changed() && !cx.read_only;
                if edited {
                    changed = true;
                }
                let cursor_range = te.state.cursor.char_range();

                // Typing the closer of a block outdents it to line up with its opener.
                if edited
                    && text_now.len() > prev_len
                    && !ctx.input(|i| {
                        i.events.iter().any(|e| {
                            matches!(e, Event::Key { key: Key::Z | Key::Y, pressed: true, modifiers, .. } if modifiers.command)
                        })
                    })
                {
                    if let Some(r) = cursor_range.filter(|r| r.primary == r.secondary) {
                        let cur = text_now.char_indices().nth(r.primary.index.0).map_or(text_now.len(), |(i, _)| i);
                        if let Some((ws, new_ws)) = outdent_for_closer(text_now, cur, &rules) {
                            let delta = new_ws.len() as isize - ws.len() as isize;
                            let new_cur = (cur as isize + delta).max(0) as usize;
                            text.replace_range(ws, &new_ws);
                            let mut st = te.state.clone();
                            set_state_selection(text, &mut st, new_cur, new_cur);
                            TextEdit::store_state(&ctx, id, st);
                            ctx.request_repaint();
                            mutated_after = true;
                        }
                    }
                }
                if mutated_after {
                    return Shown { te, tail_row: None, view, bg_slot };
                }

                // Folded `%% @alpana` block, below the text.
                let tail_row = cx.folded_tail.map(|tail| show_folded_tail(ui, id, tail, gutter_w, wrap_width));
                Shown { te, tail_row, view, bg_slot }
            });

        self.last_len = text.len();
        let Shown {
            te,
            tail_row,
            view,
            bg_slot,
        } = scroll.inner;
        out.changed = changed || mutated_after;
        let text_now: &str = text.as_str();
        let (anchor_b, primary_b) = state_selection(text_now, &te.state);
        out.cursor_byte = primary_b;
        if anchor_b != primary_b {
            out.selection = Some(anchor_b.min(primary_b)..anchor_b.max(primary_b));
        }
        if mutated_after {
            return out;
        }

        // 4. Overlays painted around the TextEdit's own galley.
        self.cache.ensure(
            text_now,
            &Style {
                font: &font_id,
                line_height: line_h,
                tab_width,
            },
            cx,
        );
        let index = &self.cache.index;
        let galley = te.galley.clone();
        let origin = te.galley_pos.to_vec2() - Vec2::new(galley.rect.left(), 0.0);
        let visuals = ui.visuals().clone();
        let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
        let top = view.top() - origin.y;
        let bottom = view.bottom() - origin.y;
        let first_vis = galley.rows.partition_point(|r| r.max_y() < top);

        // Diagnostics by line (best severity), for squiggles' gutter icons.
        let mut diag_lines: Vec<(usize, u8, usize)> = cx
            .diagnostics
            .iter()
            .enumerate()
            .take(10_000)
            .map(|(i, d)| {
                (
                    index.line_of(d.span.start.min(text_now.len())),
                    d.severity as u8,
                    i,
                )
            })
            .collect();
        diag_lines.sort_unstable();
        diag_lines.dedup_by_key(|(line, _, _)| *line); // keeps the most severe (then first) per line

        // Background, current line, guides, bracket match: into the slot reserved under the text.
        let mut bg: Vec<Shape> = Vec::new();
        bg.push(Shape::rect_filled(view, 0.0, theme.editor_bg()));
        let cur_line = index.line_of(primary_b);
        // Vertical extent of the current-line band, which the gutter repeats.
        let mut cur_band: Option<(f32, f32)> = None;
        if out.selection.is_none() {
            let r0 = galley.pos_from_cursor(CCursor::new(index.line_start_char(cur_line)));
            let line_range = index.line_range(text_now, cur_line);
            let end_char = index.char_of(text_now, line_range.end);
            let r1 = galley.pos_from_cursor(CCursor::new(end_char));
            let band = Rect::from_min_max(
                Pos2::new(view.left(), r0.min.y + origin.y),
                Pos2::new(view.right(), r1.max.y + origin.y),
            );
            cur_band = Some((band.min.y, band.max.y));
            bg.push(Shape::rect_filled(band, 0.0, theme.current_line()));
        }
        let guide_stroke = Stroke::new(1.0, theme.separator());
        let mut line_no = if first_vis < galley.rows.len() {
            let row = &galley.rows[first_vis];
            let c = galley.cursor_from_pos(Vec2::new(0.0, row.pos.y + 1.0));
            index.line_of_char(c.index.0)
        } else {
            0
        };
        let mut numbers: Vec<(usize, f32, f32)> = Vec::new(); // (line, y_top, row_height)
        for (ri, row) in galley.rows.iter().enumerate().skip(first_vis) {
            if row.min_y() > bottom {
                break;
            }
            let starts_line = ri == 0 || galley.rows[ri - 1].ends_with_newline;
            if ri > first_vis && starts_line {
                line_no += 1;
            }
            if starts_line {
                numbers.push((line_no, row.min_y() + origin.y, row.height()));
                let levels = self.cache.guides.get(line_no).copied().unwrap_or(0);
                for k in 1..=levels {
                    let x = origin.x
                        + galley.rect.left()
                        + f32::from(k - 1) * tab_width as f32 * cw
                        + 6.0;
                    bg.push(Shape::line_segment(
                        [
                            Pos2::new(x, row.min_y() + origin.y),
                            Pos2::new(x, row.max_y() + origin.y),
                        ],
                        guide_stroke,
                    ));
                }
            }
        }
        let char_rect = |ch: usize| -> Rect {
            let a = galley.pos_from_cursor(CCursor::new(ch));
            let b = galley.pos_from_cursor(CCursor::new(ch + 1));
            let w = if (a.min.y - b.min.y).abs() < 0.5 {
                b.min.x - a.min.x
            } else {
                cw
            };
            Rect::from_min_size(a.min + origin, Vec2::new(w.max(1.0), a.height()))
        };
        if let Some((p, q)) = matching_bracket(text_now, primary_b) {
            for byte in [p, q] {
                let r = char_rect(index.char_of(text_now, byte));
                bg.push(Shape::rect_filled(
                    r,
                    2.0,
                    visuals.selection.bg_fill.gamma_multiply(0.5),
                ));
                bg.push(Shape::rect_stroke(
                    r,
                    2.0,
                    Stroke::new(1.0, visuals.selection.stroke.color),
                    egui::StrokeKind::Inside,
                ));
            }
        }
        ui.painter().set(bg_slot, Shape::Vec(bg));

        // Squiggles over the text.
        let painter = ui.painter_at(view);
        for d in cx.diagnostics.iter().take(2_000) {
            let s = d.span.start.min(text_now.len());
            let e = d.span.end.min(text_now.len()).max(s);
            let (mut sc, mut ec) = (index.char_of(text_now, s), index.char_of(text_now, e));
            if ec <= sc {
                if sc > 0 && !text_now[..floor_boundary(text_now, s)].ends_with('\n') {
                    sc -= 1;
                } else {
                    ec = sc + 1;
                }
            }
            let (r0, r1) = (
                galley.pos_from_cursor(CCursor::new(sc)),
                galley.pos_from_cursor(CCursor::new(ec)),
            );
            if r1.max.y < top || r0.min.y > bottom {
                continue;
            }
            let color = severity_color(&visuals, d.severity);
            let row_lo = galley.rows.partition_point(|r| r.max_y() <= r0.min.y + 0.5);
            for row in galley.rows.iter().skip(row_lo) {
                if row.min_y() > r1.min.y + 0.5 {
                    break;
                }
                let x0 = if (row.min_y() - r0.min.y).abs() < 0.5 {
                    r0.min.x
                } else {
                    row.pos.x
                };
                let x1 = if (row.min_y() - r1.min.y).abs() < 0.5 {
                    r1.min.x
                } else {
                    row.pos.x + row.size.x
                };
                if x1 > x0 {
                    squiggle(
                        &painter,
                        x0 + origin.x,
                        x1 + origin.x,
                        row.max_y() + origin.y,
                        color,
                    );
                }
            }
        }

        // Hover popover for the diagnostic under the pointer.
        if let Some(p) = te.response.hover_pos() {
            let local = p - origin;
            if let Some(row) = galley
                .rows
                .iter()
                .skip(first_vis)
                .find(|r| r.min_y() <= local.y && local.y <= r.max_y())
            {
                if local.x <= row.pos.x + row.size.x + cw {
                    let b = index
                        .byte_of_char(text_now, galley.cursor_from_pos(local.to_vec2()).index.0);
                    let diag = diagnostic_at(cx.diagnostics, b, false, false);
                    if let (None, Some(info)) = (diag, cx.hover.and_then(|f| f(text_now, b))) {
                        let dark = theme.appearance.is_dark();
                        te.response.response.clone().on_hover_ui_at_pointer(|ui| {
                            ui.set_max_width(420.0);
                            ui.horizontal(|ui| {
                                if let Some(code) = &info.icon {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                                    let mut shapes = Vec::new();
                                    alp_canvas::paint_icon_rect(
                                        ui.ctx(),
                                        r,
                                        code,
                                        dark,
                                        alp_render::Color(128, 128, 128, 255),
                                        alp_render::Color(255, 255, 255, 255),
                                        &mut shapes,
                                    );
                                    ui.painter().extend(shapes);
                                }
                                ui.vertical(|ui| {
                                    ui.strong(info.title.as_str());
                                    for l in &info.lines {
                                        ui.weak(l.as_str());
                                    }
                                });
                            });
                        });
                    }
                    if let Some(i) = diag {
                        let d = &cx.diagnostics[i];
                        let color = severity_color(&visuals, d.severity);
                        te.response.response.clone().on_hover_ui_at_pointer(|ui| {
                            ui.set_max_width(420.0);
                            ui.colored_label(color, d.message.as_str());
                            ui.weak(d.code);
                            if !d.fixes.is_empty() {
                                ui.weak("Quick fix available (\u{2318}.)");
                            }
                        });
                    }
                }
            }
        }

        // Gutter: sticky at the left of the viewport, drawn over the text.
        let gutter_rect =
            Rect::from_min_max(view.min, Pos2::new(view.left() + gutter_w, view.bottom()));
        let gp = ui.painter_at(view);
        gp.rect_filled(gutter_rect, 0.0, theme.gutter_bg());
        if let Some((y0, y1)) = cur_band {
            let band = Rect::from_min_max(
                Pos2::new(gutter_rect.left(), y0),
                Pos2::new(gutter_rect.right(), y1),
            );
            gp.rect_filled(band, 0.0, theme.current_line());
        }
        gp.vline(
            gutter_rect.right() - 0.5,
            gutter_rect.y_range(),
            Stroke::new(1.0, theme.separator()),
        );
        let dim = theme.line_number();
        let bright = theme.text_primary();
        let num_font = FontId::monospace(font_size);
        for &(line, y, h) in &numbers {
            let color = if line == cur_line { bright } else { dim };
            gp.text(
                Pos2::new(gutter_rect.right() - 8.0, y + h * 0.5),
                egui::Align2::RIGHT_CENTER,
                (line + 1).to_string(),
                num_font.clone(),
                color,
            );
            if let Ok(k) = diag_lines.binary_search_by_key(&line, |&(l, _, _)| l) {
                let di = diag_lines[k].2;
                let d = &cx.diagnostics[di];
                let rect = Rect::from_center_size(
                    Pos2::new(gutter_rect.left() + icon_w * 0.5 + 2.0, y + h * 0.5),
                    Vec2::splat(row_h.min(14.0)),
                );
                paint_severity_icon(&gp, rect, d.severity, &visuals);
                let resp = ui.interact(
                    rect.expand(2.0),
                    id.with(("gutter_icon", line)),
                    Sense::click(),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, d.message.as_str())
                });
                if resp.clicked() {
                    out.clicked_diagnostic = Some(di);
                    self.pending_selection = Some(d.span.start..d.span.start);
                    scroll_target = None;
                    ctx.request_repaint();
                }
                resp.on_hover_text(d.message.as_str());
            }
        }
        if let Some((rect, _open)) = tail_row {
            gp.text(
                Pos2::new(gutter_rect.right() - 8.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                (index.line_count() + 1).to_string(),
                num_font,
                dim,
            );
        }

        // Scroll request (set_cursor / scroll_to).
        if let Some(b) = scroll_target {
            let c = index.char_of(text_now, b.min(text_now.len()));
            let r = galley.pos_from_cursor(CCursor::new(c)).translate(origin);
            ui.scroll_to_rect(r.expand2(Vec2::new(40.0, row_h * 2.0)), Some(Align::Center));
        }

        // The ⌘. menu: drawn at the caret, closed when the text or the caret changes.
        if self.fix_menu.is_some() {
            let key = query_key(text_now, primary_b);
            // Clicking a fix takes focus from the editor first; that must not close the menu.
            let over_menu = ctx
                .pointer_interact_pos()
                .and_then(|p| ctx.layer_id_at(p))
                .is_some_and(|l| l.id == id.with("quickfix"));
            let stale = !(over_menu || ctx.memory(|m| m.has_focus(id)))
                || self
                    .fix_menu
                    .as_ref()
                    .is_some_and(|m| m.key.is_some_and(|k| k != key));
            if stale {
                self.fix_menu = None;
            } else if let Some(menu) = self.fix_menu.as_mut() {
                menu.key = Some(key);
                let ch = index.char_of(text_now, primary_b);
                let at = galley.pos_from_cursor(CCursor::new(ch)).translate(origin);
                let pos = at.left_bottom() + Vec2::new(0.0, 2.0);
                if let (Some(i), Some(d)) = (
                    quickfix_menu::show(&ctx, id, pos, menu, cx.diagnostics, font_size),
                    menu.diag,
                ) {
                    out.fix_chosen = Some((d, i));
                    self.fix_menu = None;
                    ctx.request_repaint();
                }
            }
        }

        // Completion popup: asked for when the caret rests without a selection, drawn under the
        // token being completed. Keys are handled at the top of the next frame.
        let focused_now = ctx.memory(|m| m.has_focus(id));
        let want =
            focused_now && !cx.read_only && out.selection.is_none() && self.fix_menu.is_none();
        let auto = match cx.complete {
            Some(f) if want => {
                let key = query_key(text_now, primary_b);
                if self.dismissed == Some(key) {
                    None
                } else {
                    let cached = self.last_query.as_ref().filter(|(k, _)| *k == key);
                    match cached {
                        Some((_, c)) => c.clone(),
                        None => {
                            let c = f(text_now, primary_b).filter(|c| !c.items.is_empty());
                            self.last_query = Some((key, c.clone()));
                            c
                        }
                    }
                }
            }
            _ => None,
        };
        // Word completion, only when asked for (and while its popup stays open).
        let explicit_open = self.popup.as_ref().is_some_and(|p| p.explicit);
        let (found, is_explicit) = if auto.is_some() {
            (auto, false)
        } else if want && (explicit || explicit_open) {
            let key = query_key(text_now, primary_b);
            let c = match &self.last_words {
                Some((k, c)) if *k == key => c.clone(),
                _ => {
                    let c =
                        crate::code_complete::word_completions(text_now, primary_b, cx.keywords);
                    self.last_words = Some((key, c.clone()));
                    c
                }
            };
            (c, true)
        } else {
            (None, false)
        };
        let anchor_now = found.as_ref().map(|c| {
            let ch = index.char_of(text_now, c.replace.start.min(text_now.len()));
            galley.pos_from_cursor(CCursor::new(ch)).translate(origin)
        });
        self.popup = found.map(|completion| {
            let sel = match &self.popup {
                Some(p) if p.completion.items == completion.items => p.sel,
                _ => 0,
            };
            Popup {
                completion,
                sel,
                explicit: is_explicit,
            }
        });
        let dark = theme.appearance.is_dark();
        if let (Some(p), Some(at)) = (&self.popup, anchor_now) {
            let mut clicked = None;
            let items = &p.completion.items;
            let (win, row) = (8usize, row_h + 6.0);
            let first = if p.sel >= win { p.sel + 1 - win } else { 0 };
            let area = egui::Area::new(id.with("completion"))
                .order(egui::Order::Tooltip)
                .fixed_pos(at.left_bottom() + Vec2::new(0.0, 2.0))
                .show(&ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width(440.0);
                        for (i, it) in items.iter().enumerate().skip(first).take(win) {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), row),
                                Sense::click(),
                            );
                            if i == p.sel {
                                ui.painter()
                                    .rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    3.0,
                                    ui.visuals().widgets.hovered.bg_fill,
                                );
                            }
                            let mut x = rect.left() + 4.0;
                            if let Some(code) = &it.icon {
                                let r = Rect::from_min_size(
                                    Pos2::new(x, rect.top() + 3.0),
                                    Vec2::splat(row_h),
                                );
                                let mut shapes = Vec::new();
                                alp_canvas::paint_icon_rect(
                                    ui.ctx(),
                                    r,
                                    code,
                                    dark,
                                    alp_render::Color(128, 128, 128, 255),
                                    alp_render::Color(255, 255, 255, 255),
                                    &mut shapes,
                                );
                                ui.painter().extend(shapes);
                            }
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::ListBoxOption,
                                    true,
                                    it.label.as_str(),
                                )
                            });
                            x += row_h + 6.0;
                            let label = ui.painter().text(
                                Pos2::new(x, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &it.label,
                                FontId::monospace(font_size.min(14.0)),
                                ui.visuals().text_color(),
                            );
                            ui.painter().text(
                                Pos2::new(
                                    (label.right() + 12.0).min(rect.right() - 4.0),
                                    rect.center().y,
                                ),
                                egui::Align2::LEFT_CENTER,
                                &it.detail,
                                FontId::proportional(font_size.min(13.0)),
                                ui.visuals().weak_text_color(),
                            );
                            if resp.clicked() {
                                clicked = Some(i);
                            }
                        }
                        if items.len() > win {
                            ui.weak(format!("{} of {}", p.sel + 1, items.len()));
                        }
                    });
                });
            alp_canvas::name_widget(&ctx, area.response.id, &alp_i18n::tr("code-a11y-complete"));
            if let Some(i) = clicked {
                if let Some(p) = self.popup.take() {
                    if self.accept_completion(&ctx, text, &p.completion, i) {
                        out.changed = true;
                    }
                    ctx.request_repaint();
                }
            }
        }

        out
    }

    /// Replace the completed token with entry `i` and put the caret after it. Closes the popup
    /// until the text changes, unless the entry is a prefix (`aws:`) that leads on to codes.
    fn accept_completion(
        &mut self,
        ctx: &egui::Context,
        text: &mut String,
        completion: &Completion,
        i: usize,
    ) -> bool {
        let Some(item) = completion.items.get(i) else {
            return false;
        };
        let (start, end) = (
            floor_boundary(text, completion.replace.start),
            floor_boundary(text, completion.replace.end),
        );
        text.replace_range(start..end.max(start), &item.insert);
        let caret = start + item.insert.len();
        let mut st = TextEdit::load_state(ctx, self.id).unwrap_or_default();
        set_state_selection(text, &mut st, caret, caret);
        TextEdit::store_state(ctx, self.id, st);
        self.dismissed = (!item.insert.ends_with(':')).then(|| query_key(text, caret));
        self.last_query = None;
        true
    }

    fn selection_bytes(
        &self,
        ctx: &egui::Context,
        text: &str,
    ) -> (Range<usize>, egui::text_edit::TextEditState) {
        let st = TextEdit::load_state(ctx, self.id).unwrap_or_default();
        let (a, p) = state_selection(text, &st);
        (a.min(p)..a.max(p), st)
    }

    fn apply_tab(&mut self, ctx: &egui::Context, text: &mut String, shift: bool) -> bool {
        let (sel, mut st) = self.selection_bytes(ctx, text);
        let multi = text[sel.clone()].contains('\n');
        let (new_text, new_sel) = if shift {
            outdent_lines(text, sel, self.tab_width)
        } else if multi {
            indent_lines(text, sel, self.tab_width)
        } else {
            let mut t = text.clone();
            t.replace_range(sel.clone(), &" ".repeat(self.tab_width));
            let c = sel.start + self.tab_width;
            (t, c..c)
        };
        let changed = new_text != *text;
        *text = new_text;
        set_state_selection(text, &mut st, new_sel.start, new_sel.end);
        TextEdit::store_state(ctx, self.id, st);
        changed
    }

    fn apply_enter(&mut self, ctx: &egui::Context, text: &mut String) -> bool {
        let (sel, mut st) = self.selection_bytes(ctx, text);
        let ins = newline_with_indent(text, sel.start, &self.rules, self.tab_width);
        text.replace_range(sel.clone(), &ins);
        let c = sel.start + ins.len();
        set_state_selection(text, &mut st, c, c);
        TextEdit::store_state(ctx, self.id, st);
        true
    }
}

/// The folded `canvas layout data` line and, when expanded, its read-only contents. Returns the
/// header row's rect (for its line number) and whether it is open.
fn show_folded_tail(
    ui: &mut Ui,
    id: Id,
    tail: &str,
    gutter_w: f32,
    wrap_width: f32,
) -> (Rect, bool) {
    let key = id.with("tail_open");
    let mut open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let weak = ui.visuals().weak_text_color();
    let n = tail.lines().count();
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_space(gutter_w + TEXT_INSET);
        let (arrow, arrow_resp) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::click());
        let c = arrow.center();
        let pts = if open {
            vec![
                c + Vec2::new(-4.0, -2.0),
                c + Vec2::new(4.0, -2.0),
                c + Vec2::new(0.0, 3.0),
            ]
        } else {
            vec![
                c + Vec2::new(-2.0, -4.0),
                c + Vec2::new(-2.0, 4.0),
                c + Vec2::new(3.0, 0.0),
            ]
        };
        ui.painter()
            .add(Shape::convex_polygon(pts, weak, Stroke::NONE));
        let label = ui.add(
            egui::Label::new(
                egui::RichText::new("canvas layout data")
                    .monospace()
                    .italics()
                    .color(weak),
            )
            .sense(Sense::click()),
        );
        ui.label(
            egui::RichText::new(format!("({n} lines)"))
                .small()
                .color(weak),
        );
        if label.clicked() || arrow_resp.clicked() {
            open = !open;
        }
    });
    ui.data_mut(|d| d.insert_temp(key, open));
    if open {
        ui.horizontal(|ui| {
            ui.add_space(gutter_w + TEXT_INSET);
            let mut ro: &str = tail;
            let tail_id = id.with("tail_text");
            ui.add(
                TextEdit::multiline(&mut ro)
                    .id(tail_id)
                    .font(egui::TextStyle::Monospace)
                    .text_color(weak)
                    .frame(Frame::NONE)
                    .desired_width(wrap_width),
            );
            alp_canvas::name_widget(ui.ctx(), tail_id, &alp_i18n::tr("code-a11y-layout-data"));
        });
    }
    (row.response.rect, open)
}

/// A zigzag underline from `x0` to `x1` with its baseline at `y`.
fn squiggle(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let step = 2.0;
    let mut pts = Vec::new();
    let mut x = x0;
    let mut up = false;
    while x < x1 {
        pts.push(Pos2::new(x, if up { y - 2.0 } else { y }));
        x += step;
        up = !up;
    }
    pts.push(Pos2::new(x1, if up { y - 2.0 } else { y }));
    if pts.len() >= 2 {
        painter.add(Shape::line(pts, Stroke::new(1.2, color)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_mermaid_common::diag::QuickFix;
    use alp_mermaid_common::Severity;
    use proptest::prelude::*;

    fn rules() -> BlockRules {
        BlockRules::default()
    }

    #[test]
    fn classify() {
        let r = rules();
        assert_eq!(classify_line("    subgraph One", &r), LineKind::Opener);
        assert_eq!(classify_line("loop Every minute", &r), LineKind::Opener);
        assert_eq!(classify_line("block:group1", &r), LineKind::Opener);
        assert_eq!(classify_line("class Foo {", &r), LineKind::Opener);
        assert_eq!(classify_line("  end", &r), LineKind::Closer);
        assert_eq!(classify_line("}", &r), LineKind::Closer);
        assert_eq!(classify_line("end %% done", &r), LineKind::Closer);
        assert_eq!(classify_line("else no", &r), LineKind::Continuation);
        assert_eq!(classify_line("section Work", &r), LineKind::IndentOnly);
        assert_eq!(classify_line("alt --> b", &r), LineKind::Other);
        assert_eq!(classify_line("%% subgraph", &r), LineKind::Other);
        assert_eq!(classify_line("%%{init: {", &r), LineKind::Other);
        assert_eq!(classify_line("A --> B", &r), LineKind::Other);
        assert_eq!(classify_line("endpoint", &r), LineKind::Other);
        assert_eq!(classify_line("", &r), LineKind::Other);
    }

    #[test]
    fn newline_indent() {
        let r = rules();
        assert_eq!(newline_with_indent("flowchart TD\n", 13, &r, 4), "\n");
        assert_eq!(
            newline_with_indent("    subgraph X", 14, &r, 4),
            "\n        "
        );
        assert_eq!(newline_with_indent("    A --> B", 11, &r, 4), "\n    ");
        assert_eq!(newline_with_indent("  section Q", 11, &r, 2), "\n    ");
        // caret inside the indentation: only the part before the caret is kept
        assert_eq!(newline_with_indent("      A", 2, &r, 4), "\n  ");
        // `{|}` stays flat
        assert_eq!(newline_with_indent("foo {}", 5, &r, 4), "\n");
        assert_eq!(newline_with_indent("é subgraph", 4, &r, 4), "\n");
        assert_eq!(newline_with_indent("alt x", 5, &r, 4), "\n    ");
    }

    #[test]
    fn outdent_end() {
        let r = rules();
        let t = "flowchart TD\n  subgraph X\n    A\n    end";
        let (range, ws) = outdent_for_closer(t, t.len(), &r).unwrap();
        assert_eq!(ws, "  ");
        let mut s = t.to_owned();
        s.replace_range(range, &ws);
        assert_eq!(s, "flowchart TD\n  subgraph X\n    A\n  end");
        // already aligned / not a closer / nothing to match
        assert!(outdent_for_closer(&s, s.len(), &r).is_none());
        assert!(outdent_for_closer("    end", 7, &r).is_none());
        assert!(outdent_for_closer("a\n    A", 7, &r).is_none());
        // nested, and `}`
        let t = "namespace N {\n    class A {\n        +x\n        }";
        let (_, ws) = outdent_for_closer(t, t.len(), &r).unwrap();
        assert_eq!(ws, "    ");
        // continuation lines up with its opener
        let t = "alt ok\n    a->b: x\n    else";
        assert_eq!(outdent_for_closer(t, t.len(), &r).unwrap().1, "");
        // caret not at the end of the line: leave it alone
        assert!(outdent_for_closer("subgraph X\n    end x", 18, &r).is_none());
    }

    #[test]
    fn indent_and_outdent_selection() {
        let t = "a\n  b\n\nc";
        let (n, s) = indent_lines(t, 0..t.len(), 4);
        assert_eq!(n, "    a\n      b\n\n    c");
        assert_eq!(s, 0..n.len());
        let (back, s2) = outdent_lines(&n, s, 4);
        assert_eq!(back, t);
        assert_eq!(s2, 0..t.len());
        // selection ending at column 0 does not touch that line
        let (n, _) = indent_lines("a\nb\nc", 0..4, 2);
        assert_eq!(n, "  a\n  b\nc");
        // tab outdent and short indents
        let (n, _) = outdent_lines("\ta\n b\nc", 0..7, 4);
        assert_eq!(n, "a\nb\nc");
        // cursor-only outdent moves the cursor with the text
        let (n, s) = outdent_lines("    abc", 6..6, 4);
        assert_eq!(n, "abc");
        assert_eq!(s, 2..2);
        // indent of a cursor line moves the cursor
        let (n, s) = indent_lines("ab", 1..1, 4);
        assert_eq!((n.as_str(), s), ("    ab", 5..5));
    }

    #[test]
    fn brackets() {
        let t = "A[(x)] --> B{y}";
        assert_eq!(matching_bracket(t, 2), Some((1, 5))); // before '(' : char before is '['
        assert_eq!(matching_bracket(t, 6), Some((5, 1))); // after ']'
        assert_eq!(matching_bracket(t, 5), Some((4, 2))); // after ')'
        assert_eq!(matching_bracket(t, 13), Some((12, 14)));
        assert_eq!(matching_bracket("(((", 1), None);
        assert_eq!(matching_bracket("x", 0), None);
        let q = "A[\"a b\"] --> \"c\"";
        assert_eq!(matching_bracket(q, 3), Some((2, 6)));
        assert_eq!(matching_bracket(q, 7), Some((6, 2)));
        assert_eq!(matching_bracket("\"lonely", 1), None);
        assert_eq!(matching_bracket("é[x]", 3), Some((2, 4)));
    }

    #[test]
    fn diagnostics_lookup() {
        let mut fix = Diagnostic::new(Severity::Warning, 2..5, "w", "warn");
        fix.fixes.push(QuickFix {
            title: "f".into(),
            edits: vec![],
        });
        let ds = vec![
            Diagnostic::new(Severity::Error, 3..4, "e", "err"),
            fix,
            Diagnostic::new(Severity::Info, 9..9, "i", "i"),
        ];
        assert_eq!(diagnostic_at(&ds, 3, false, false), Some(0)); // most severe wins
        assert_eq!(diagnostic_at(&ds, 2, false, false), Some(1));
        assert_eq!(diagnostic_at(&ds, 5, false, false), None);
        assert_eq!(diagnostic_at(&ds, 5, true, false), Some(1));
        assert_eq!(diagnostic_at(&ds, 3, false, true), Some(1));
        assert_eq!(diagnostic_at(&ds, 9, false, false), Some(2)); // empty span
    }

    #[test]
    fn line_index_conversions() {
        let t = "aé\n\n日b\n";
        let ix = LineIndex::new(t);
        assert_eq!(ix.line_count(), 4);
        assert_eq!(ix.line_of(0), 0);
        assert_eq!(ix.line_of(4), 1);
        assert_eq!(ix.line_of(5), 2);
        assert_eq!(ix.char_of(t, 5), 4);
        assert_eq!(ix.byte_of_char(t, 4), 5);
        assert_eq!(ix.byte_of_char(t, 99), t.len());
        assert_eq!(ix.line_range(t, 2), 5..9);
        assert_eq!(ix.line_of_char(4), 2);
        assert_eq!(&t[ix.line_range(t, 3)], "");
    }

    #[test]
    fn guides_continue_over_blank_lines() {
        let t = "a\n    b\n\n    c\nd";
        let ix = LineIndex::new(t);
        assert_eq!(guide_levels(t, &ix, 4), vec![0, 1, 1, 1, 0]);
        let t = "    a\n\nb";
        let ix = LineIndex::new(t);
        assert_eq!(guide_levels(t, &ix, 4), vec![1, 0, 0]);
    }

    #[test]
    fn sanitize_overlaps_and_ranges() {
        let t = "héllo world";
        let hs = |a: usize, b: usize, c| HighlightSpan {
            span: a..b,
            class: c,
        };
        let out = sanitize_spans(
            t,
            vec![
                hs(7, 100, TokenClass::Keyword),
                hs(0, 3, TokenClass::Header), // ends inside 'é'? 'é' is bytes 1..3, boundary OK
                hs(2, 8, TokenClass::String), // starts inside 'é'
                hs(5, 5, TokenClass::Error),
            ],
        );
        for (r, _) in &out {
            assert!(t.is_char_boundary(r.start) && t.is_char_boundary(r.end) && r.start < r.end);
        }
        for w in out.windows(2) {
            assert!(w[0].0.end <= w[1].0.start);
        }
    }

    proptest! {
        #[test]
        fn helpers_never_panic(
            t in "[ a-z\\t\\n\\r{}\\[\\]()\"éalt end subgraph else]{0,80}",
            a in 0usize..100, b in 0usize..100,
        ) {
            let r = rules();
            let a = floor_boundary(&t, a);
            let b = floor_boundary(&t, b);
            let _ = newline_with_indent(&t, a, &r, 4);
            let _ = outdent_for_closer(&t, a, &r);
            let _ = matching_bracket(&t, a);
            let (n, s) = indent_lines(&t, a..b, 4);
            prop_assert!(s.end <= n.len() && n.is_char_boundary(s.start) && n.is_char_boundary(s.end));
            let (n2, s2) = outdent_lines(&t, a..b, 4);
            prop_assert!(s2.end <= n2.len() && n2.is_char_boundary(s2.start) && n2.is_char_boundary(s2.end));
            let ix = LineIndex::new(&t);
            let c = ix.char_of(&t, a);
            prop_assert_eq!(ix.byte_of_char(&t, c), a);
            let _ = guide_levels(&t, &ix, 4);
        }

        #[test]
        fn indent_then_outdent_restores(t in "[ a-z\\n]{0,60}", a in 0usize..70, b in 0usize..70) {
            // Only text with no leading whitespace on non-blank lines round-trips exactly.
            let t: String = t.split('\n').map(str::trim_start).collect::<Vec<_>>().join("\n");
            let (a, b) = (a.min(t.len()), b.min(t.len()));
            let sel = a.min(b)..a.max(b);
            let (n, s) = indent_lines(&t, sel, 4);
            let (back, _) = outdent_lines(&n, s, 4);
            let lines_touched = |x: &str| x.split('\n').map(|l| l.trim_end().to_owned()).collect::<Vec<_>>();
            prop_assert_eq!(lines_touched(&back), lines_touched(&t));
        }
    }
}

//! Indentation outline of body lines, for the grammars where nesting is written as
//! indentation (Kanban, Timeline, User Journey sections; M6's Mindmap and Treemap reuse it).
//!
//! # Rules
//!
//! - Blank lines and `%%` comment lines are not outline lines. They stay in the source and
//!   never change the outline, so an edit can leave them where they are.
//! - The **width** of a line is the number of leading whitespace characters, a space or a tab
//!   counting 1 each. This is what Mermaid's own lexers do (`level = indent.length`), so a tab
//!   is not "four spaces". [`OutlineLine::mixed`] is set when a line's indentation holds both
//!   tabs and spaces, so a parser can warn about it.
//! - **Depth** comes from widths alone: a line is a child of the nearest earlier line whose
//!   width is strictly smaller. Widths need not be multiples of anything.
//! - Lines come in source order. The outline never recurses and is capped at
//!   [`MAX_DEPTH`] levels; a deeper line is flagged [`OutlineLine::too_deep`] and attached to
//!   the deepest kept level.

use crate::diag::Span;
use crate::scan::MAX_DEPTH;

/// One non-blank, non-comment line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineLine {
    /// Zero-based line number in the source.
    pub line_no: usize,
    /// The whole line without its terminator (`\n` or `\r\n`).
    pub line: Span,
    /// The line with its terminator, for deleting or moving it. The last line may have none.
    pub full: Span,
    /// The text after the indentation, trailing whitespace trimmed.
    pub content: Span,
    /// Leading whitespace characters.
    pub width: usize,
    /// Nesting depth, 0 for top-level lines (see the module rules).
    pub depth: usize,
    /// Index into [`Outline::lines`] of the parent line, if any.
    pub parent: Option<usize>,
    /// The indentation mixes tabs and spaces.
    pub mixed: bool,
    /// The line is nested deeper than [`MAX_DEPTH`].
    pub too_deep: bool,
}

/// The outline of a range of lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    /// The lines in source order.
    pub lines: Vec<OutlineLine>,
}

/// The leading whitespace of `line`: its width (which is also its byte length, since only ASCII
/// space and tab count) and whether it mixes tabs and spaces.
pub fn leading_indent(line: &str) -> (usize, bool) {
    let (mut tabs, mut spaces) = (false, false);
    let mut n = 0;
    for b in line.bytes() {
        match b {
            b' ' => spaces = true,
            b'\t' => tabs = true,
            _ => break,
        }
        n += 1;
    }
    (n, tabs && spaces)
}

/// Build the outline of `src[range]`. A range that is out of bounds or not on character
/// boundaries is clamped (to the end, then forward to a boundary) rather than rejected. The
/// range should start at the beginning of a line.
pub fn outline(src: &str, range: Span) -> Outline {
    let mut end = range.end.min(src.len());
    while !src.is_char_boundary(end) {
        end += 1;
    }
    let mut start = range.start.min(end);
    while !src.is_char_boundary(start) {
        start += 1;
    }
    let first_line_no = src.as_bytes()[..start]
        .iter()
        .filter(|&&b| b == b'\n')
        .count();

    let mut lines: Vec<OutlineLine> = Vec::new();
    // Indices into `lines` of the open ancestors, widths strictly increasing.
    let mut stack: Vec<usize> = Vec::new();
    let mut pos = start;
    let mut line_no = first_line_no;
    while pos < end {
        let eol = src[pos..end].find('\n').map(|i| pos + i);
        let full_end = eol.map_or(end, |i| i + 1);
        let mut line_end = eol.unwrap_or(end);
        if line_end > pos && src.as_bytes()[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        let text = &src[pos..line_end];
        let (width, mixed) = leading_indent(text);
        let ind = width;
        let content_text = text[ind..].trim_end();
        if !content_text.is_empty() && !content_text.starts_with("%%") {
            while let Some(&top) = stack.last() {
                if lines[top].width >= width {
                    stack.pop();
                } else {
                    break;
                }
            }
            let parent = stack.last().copied();
            let depth = stack.len();
            let too_deep = depth >= MAX_DEPTH;
            lines.push(OutlineLine {
                line_no,
                line: pos..line_end,
                full: pos..full_end,
                content: pos + ind..pos + ind + content_text.len(),
                width,
                depth: depth.min(MAX_DEPTH),
                parent,
                mixed,
                too_deep,
            });
            if !too_deep {
                stack.push(lines.len() - 1);
            }
        }
        pos = full_end;
        line_no += 1;
    }
    Outline { lines }
}

impl Outline {
    /// Indices of the direct children of line `i`.
    pub fn children(&self, i: usize) -> Vec<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.parent == Some(i))
            .map(|(j, _)| j)
            .collect()
    }

    /// Indices of the top-level lines (no parent).
    pub fn roots(&self) -> Vec<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.parent.is_none())
            .map(|(j, _)| j)
            .collect()
    }

    /// The indices of line `i` and everything nested under it, as a range. Empty for an
    /// out-of-range `i`.
    pub fn subtree(&self, i: usize) -> std::ops::Range<usize> {
        let Some(l) = self.lines.get(i) else {
            return 0..0;
        };
        let after = self.lines[i + 1..]
            .iter()
            .position(|n| n.width <= l.width)
            .map_or(self.lines.len(), |p| i + 1 + p);
        i..after
    }

    /// The source bytes from the start of line `i` to the end of its last descendant,
    /// including every blank or comment line in between and the terminator of the last line.
    pub fn subtree_span(&self, i: usize) -> Span {
        let r = self.subtree(i);
        match (
            self.lines.get(r.start),
            r.end.checked_sub(1).and_then(|e| self.lines.get(e)),
        ) {
            (Some(a), Some(b)) => a.full.start..b.full.end,
            _ => 0..0,
        }
    }

    /// The source text of the content of line `i`.
    pub fn text<'a>(&self, src: &'a str, i: usize) -> &'a str {
        self.lines
            .get(i)
            .and_then(|l| src.get(l.content.clone()))
            .unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(src: &str) -> Vec<(usize, usize, Option<usize>, String)> {
        let o = outline(src, 0..src.len());
        o.lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.depth, l.width, l.parent, o.text(src, i).to_string()))
            .collect()
    }

    #[test]
    fn depth_from_widths() {
        let src = "kanban\n  todo\n    a\n    b\n  done\n    c\n";
        let o = outline(src, 7..src.len());
        let d: Vec<_> = o.lines.iter().map(|l| (l.depth, l.parent)).collect();
        assert_eq!(
            d,
            vec![
                (0, None),
                (1, Some(0)),
                (1, Some(0)),
                (0, None),
                (1, Some(3))
            ]
        );
        assert_eq!(o.children(0), vec![1, 2]);
        assert_eq!(o.roots(), vec![0, 3]);
        assert_eq!(o.subtree(0), 0..3);
        assert_eq!(&src[o.subtree_span(0)], "  todo\n    a\n    b\n");
    }

    #[test]
    fn irregular_widths_and_dedent_between_levels() {
        let s = shape("a\n      b\n   c\n d\n");
        // c is shallower than b but deeper than a: sibling of b; d sits between a and c.
        assert_eq!(
            s.iter().map(|x| (x.0, x.2)).collect::<Vec<_>>(),
            vec![(0, None), (1, Some(0)), (1, Some(0)), (1, Some(0))]
        );
    }

    #[test]
    fn blanks_and_comments_are_not_lines() {
        let src = "a\n\n  %% note\n  b\n   \t\n";
        let o = outline(src, 0..src.len());
        assert_eq!(o.lines.len(), 2);
        assert_eq!(o.lines[1].line_no, 3);
        assert_eq!(o.lines[1].parent, Some(0));
        // The subtree of `a` swallows the blank and comment lines between.
        assert_eq!(o.subtree_span(0), 0..src.len() - "   \t\n".len());
    }

    #[test]
    fn tabs_count_one_and_mixed_is_flagged() {
        let src = "a\n\tb\n \tc\n  d\n";
        let o = outline(src, 0..src.len());
        let w: Vec<_> = o.lines.iter().map(|l| (l.width, l.mixed)).collect();
        assert_eq!(w, vec![(0, false), (1, false), (2, true), (2, false)]);
        // c (width 2, mixed) and d (width 2) are siblings under b.
        assert_eq!(o.lines[2].parent, Some(1));
        assert_eq!(o.lines[3].parent, Some(1));
    }

    #[test]
    fn crlf_and_missing_final_newline() {
        let src = "a\r\n  b";
        let o = outline(src, 0..src.len());
        assert_eq!(&src[o.lines[0].line.clone()], "a");
        assert_eq!(&src[o.lines[0].full.clone()], "a\r\n");
        assert_eq!(&src[o.lines[1].full.clone()], "  b");
        assert_eq!(o.text(src, 1), "b");
    }

    #[test]
    fn content_is_trimmed_and_multibyte_safe() {
        let src = "  é caf\u{e9}  \n";
        let o = outline(src, 0..src.len());
        assert_eq!(o.text(src, 0), "é café");
    }

    #[test]
    fn clamps_bad_ranges() {
        let src = "a\n  é\n";
        assert!(outline(src, 0..9999).lines.len() == 2);
        // Inside the two-byte é: moves forward to the next boundary.
        let o = outline(src, 5..src.len());
        assert!(o.lines.len() <= 1);
        let reversed = std::ops::Range { start: 9, end: 3 };
        assert!(outline(src, reversed).lines.is_empty());
        assert_eq!(Outline::default().subtree(3), 0..0);
        assert_eq!(Outline::default().subtree_span(0), 0..0);
    }

    #[test]
    fn depth_is_capped_without_recursion() {
        let mut src = String::new();
        for i in 0..(MAX_DEPTH + 50) {
            src.push_str(&" ".repeat(i));
            src.push_str("x\n");
        }
        let o = outline(&src, 0..src.len());
        assert_eq!(o.lines.len(), MAX_DEPTH + 50);
        assert!(o.lines.iter().all(|l| l.depth <= MAX_DEPTH));
        assert!(o.lines[MAX_DEPTH + 10].too_deep);
        assert!(!o.lines[MAX_DEPTH - 1].too_deep);
    }
}

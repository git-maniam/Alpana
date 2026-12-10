//! Diagnostics shared by every parser, the sync engine and the UI.

/// A byte range into the source text (UTF-8 offsets, `start..end`).
pub type Span = std::ops::Range<usize>;

/// How serious a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Mermaid will refuse the diagram, or the app cannot read it.
    Error,
    /// Works, but is ignored, deprecated or newer than the target Mermaid version.
    Warning,
    /// Informational.
    Info,
}

/// Replace `range` of the source with `new_text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    /// The bytes to replace.
    pub range: Span,
    /// The replacement.
    pub new_text: String,
}

/// A one-click fix offered with a diagnostic (the lightbulb, ⌘.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickFix {
    /// Menu title, for example "Convert directives to frontmatter".
    pub title: String,
    /// Non-overlapping edits against the source the diagnostic was produced from.
    pub edits: Vec<TextEdit>,
}

/// One problem found in a Mermaid source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Error, warning or info.
    pub severity: Severity,
    /// Where it is. Empty ranges are allowed and mean "at this position".
    pub span: Span,
    /// Actionable text: what was expected and what was found.
    pub message: String,
    /// Stable machine-readable code, for example `secure-key-ignored`.
    pub code: &'static str,
    /// Quick fixes, possibly none.
    pub fixes: Vec<QuickFix>,
}

impl Diagnostic {
    /// A diagnostic without quick fixes.
    pub fn new(
        severity: Severity,
        span: Span,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            span,
            message: message.into(),
            code,
            fixes: Vec::new(),
        }
    }
}

/// Apply non-overlapping edits to `src`. Edits may be given in any order. Overlapping or
/// out-of-range edits return `None`.
pub fn apply_edits(src: &str, edits: &[TextEdit]) -> Option<String> {
    let mut sorted: Vec<&TextEdit> = edits.iter().collect();
    sorted.sort_by_key(|e| (e.range.start, e.range.end));
    let mut out = String::with_capacity(src.len());
    let mut pos = 0;
    for e in sorted {
        if e.range.start < pos || e.range.end < e.range.start || e.range.end > src.len() {
            return None;
        }
        if !src.is_char_boundary(e.range.start) || !src.is_char_boundary(e.range.end) {
            return None;
        }
        out.push_str(&src[pos..e.range.start]);
        out.push_str(&e.new_text);
        pos = e.range.end;
    }
    out.push_str(&src[pos..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(r: Span, t: &str) -> TextEdit {
        TextEdit {
            range: r,
            new_text: t.into(),
        }
    }

    #[test]
    fn applies_in_any_order() {
        assert_eq!(
            apply_edits("abcdef", &[e(4..5, "X"), e(0..1, "YY")]).as_deref(),
            Some("YYbcdXf")
        );
    }

    #[test]
    fn rejects_overlap_and_range() {
        assert_eq!(apply_edits("abc", &[e(0..2, "x"), e(1..3, "y")]), None);
        assert_eq!(apply_edits("abc", &[e(2..9, "x")]), None);
        assert_eq!(apply_edits("é", &[e(1..2, "x")]), None);
    }
}

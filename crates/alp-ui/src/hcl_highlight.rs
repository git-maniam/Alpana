//! Syntax highlighting for the OpenTofu side of the Code tab (CR-010, `docs/OPENTOFU.md` §5).
//!
//! A small forgiving lexer: it never fails and never evaluates anything. It reuses the token
//! classes and layout cache of the other code panes.

use crate::python_highlight::PythonLayouter as Layouter;
use alp_mermaid_common::highlight::TokenClass;
use std::ops::Range;

/// Longer texts are drawn plain.
const MAX_BYTES: usize = 1024 * 1024;

const BLOCK_TYPES: &[&str] = &[
    "check",
    "data",
    "ephemeral",
    "import",
    "locals",
    "module",
    "moved",
    "output",
    "provider",
    "removed",
    "resource",
    "terraform",
    "variable",
];

const HCL_WORDS: &[&str] = &[
    "any",
    "bool",
    "boolean",
    "dynamic",
    "float",
    "int",
    "list",
    "map",
    "number",
    "object",
    "set",
    "string",
    "tuple",
    "for",
    "in",
    "if",
    "else",
    "each",
    "self",
    "count",
    "var",
    "local",
    "module",
    "path",
    "terraform",
    "provider",
    "data",
    "resource",
    "output",
    "variable",
    "true",
    "false",
    "null",
];

fn is_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// The end of the quoted string starting at `start`, or of its line if it is not closed.
fn string_end(text: &str, start: usize) -> usize {
    let mut chars = text[start + 1..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '"' => return start + 1 + i + 1,
            '\n' => return start + 1 + i,
            _ => {}
        }
    }
    text.len()
}

/// Spans of `text` in order, without overlaps, on character boundaries.
#[must_use]
pub fn spans(text: &str) -> Vec<(Range<usize>, TokenClass)> {
    let mut out = Vec::new();
    if text.len() > MAX_BYTES {
        return out;
    }
    let line_end = |from: usize| text[from..].find('\n').map_or(text.len(), |n| from + n);
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or(' ');
        let (end, class) = if c == '#' || rest.starts_with("//") {
            (line_end(i), Some(TokenClass::Comment))
        } else if let Some(body) = rest.strip_prefix("/*") {
            let end = body.find("*/").map_or(text.len(), |n| i + n + 4);
            (end, Some(TokenClass::Comment))
        } else if c == '"' {
            (string_end(text, i), Some(TokenClass::String))
        } else if c.is_alphabetic() || c == '_' {
            let end = rest.find(|ch| !is_part(ch)).map_or(text.len(), |n| i + n);
            let word = &text[i..end];
            let starts_line = text[..i]
                .rsplit('\n')
                .next()
                .is_some_and(|l| l.trim().is_empty());
            let keyword = HCL_WORDS.contains(&word) || (starts_line && BLOCK_TYPES.contains(&word));
            let class = if keyword {
                Some(TokenClass::Keyword)
            } else {
                // A nested block header: a name followed by a brace.
                text[end..]
                    .trim_start_matches(' ')
                    .starts_with('{')
                    .then_some(TokenClass::Identifier)
            };
            (end, class)
        } else if c.is_ascii_digit() {
            let end = rest
                .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '.'))
                .map_or(text.len(), |n| i + n);
            (end, Some(TokenClass::Number))
        } else if c == '=' {
            (i + 1, Some(TokenClass::Operator))
        } else {
            (i + c.len_utf8(), None)
        };
        if let Some(class) = class {
            out.push((i..end, class));
        }
        i = end;
    }
    out
}

/// A read-only, selectable box of coloured code, as tall as its text.
pub fn view(
    ui: &mut egui::Ui,
    mut text: &str,
    cache: &mut Layouter,
    theme: &crate::theme::Theme,
) -> egui::Response {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let color = |c: TokenClass| theme.syntax_color(c);
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        cache.layout_with(spans, ui, buf.as_str(), &font, wrap, &color)
    };
    ui.add(
        egui::TextEdit::multiline(&mut text)
            .code_editor()
            .desired_rows(1)
            .desired_width(f32::INFINITY)
            .layouter(&mut layouter),
    )
}

/// An editable, syntax-highlighted HCL box that fills the available space.
pub fn text_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    cache: &mut Layouter,
    theme: &crate::theme::Theme,
) -> egui::Response {
    crate::python_highlight::text_edit_with(ui, text, cache, theme, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resource_is_coloured_by_part() {
        let text = "# note\nresource \"aws_vpc\" \"main\" {\n  cidr_block = \"10.0.0.0/16\"\n  tags {\n    on = true\n  }\n}\n";
        let got: Vec<(&str, TokenClass)> = spans(text)
            .into_iter()
            .map(|(r, c)| (&text[r], c))
            .collect();
        for want in [
            ("# note", TokenClass::Comment),
            ("resource", TokenClass::Keyword),
            ("\"aws_vpc\"", TokenClass::String),
            ("=", TokenClass::Operator),
            ("tags", TokenClass::Identifier),
            ("true", TokenClass::Keyword),
        ] {
            assert!(got.contains(&want), "{want:?} missing in {got:?}");
        }
    }

    #[test]
    fn any_text_gives_ordered_spans_on_character_boundaries() {
        for t in ["", "é = \"ü", "/* open", "x = \"\\", "日本 {", "//", "1.5e"] {
            let mut end = 0;
            for (r, _) in spans(t) {
                assert!(r.start >= end && t.is_char_boundary(r.start), "{t:?}");
                assert!(t.is_char_boundary(r.end), "{t:?}");
                end = r.end;
            }
            assert!(end <= t.len());
        }
    }

    #[test]
    fn hcl_types_functions_and_traversals_are_coloured() {
        let text = "variable \"tags\" {\n  type = map(string)\n}\nresource \"aws_vpc\" \"main\" {\n  cidr_block = var.cidr\n  enabled = true\n}\n";
        let got: Vec<(&str, TokenClass)> = spans(text)
            .into_iter()
            .map(|(r, c)| (&text[r], c))
            .collect();
        for want in [
            ("map", TokenClass::Keyword),
            ("string", TokenClass::Keyword),
            ("var", TokenClass::Keyword),
            ("true", TokenClass::Keyword),
            ("var", TokenClass::Keyword),
        ] {
            assert!(got.contains(&want), "{want:?} missing in {got:?}");
        }
    }
}

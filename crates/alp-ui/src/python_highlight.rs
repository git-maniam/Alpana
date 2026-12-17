//! Syntax highlighting for the Python side of the Code tab (spec §7.6, §9.8).
//!
//! A small forgiving lexer: it never fails, never executes anything and works on text that is
//! half typed. It reuses the token classes of the Mermaid editor, so both sides of the toggle use
//! the same palette and the same contrast rules: comments, keywords, strings, numbers, operators
//! (`>>`, `<<`, `-`, `=`), and names that are called or defined.

use alp_mermaid_common::highlight::TokenClass;
use egui::text::{LayoutJob, TextFormat};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

/// Longer texts are drawn plain: the lexer is linear, but a layout job per frame is not free.
const MAX_BYTES: usize = 1024 * 1024;

const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

fn is_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The end of a string literal that starts at `start` (at its first quote), or of the line or text
/// if it is not closed.
fn string_end(text: &str, start: usize) -> usize {
    let rest = &text[start..];
    let quote = rest.chars().next().unwrap_or('"');
    let triple = rest.starts_with(&quote.to_string().repeat(3));
    let body = start + if triple { 3 } else { 1 };
    let mut chars = text[body..].char_indices();
    while let Some((i, c)) = chars.next() {
        let at = body + i;
        match c {
            '\\' => {
                chars.next();
            }
            c if c == quote => {
                if !triple {
                    return at + 1;
                }
                if text[at..].starts_with(&quote.to_string().repeat(3)) {
                    return at + 3;
                }
            }
            '\n' if !triple => return at,
            _ => {}
        }
    }
    text.len()
}

/// Spans of `text` in order, without overlaps, on character boundaries. Plain text between spans
/// is left out.
#[must_use]
pub fn spans(text: &str) -> Vec<(Range<usize>, TokenClass)> {
    let mut out: Vec<(Range<usize>, TokenClass)> = Vec::new();
    if text.len() > MAX_BYTES {
        return out;
    }
    let mut i = 0;
    // After `def` or `class` the next name is the one being defined.
    let mut defining = false;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap_or(' ');
        let start = i;
        if c == '#' {
            let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
            out.push((start..end, TokenClass::Comment));
            i = end;
        } else if c == '"' || c == '\'' {
            let end = string_end(text, i);
            out.push((start..end, TokenClass::String));
            i = end;
        } else if is_start(c) {
            let end = text[i..]
                .char_indices()
                .find(|(_, ch)| !is_part(*ch))
                .map_or(text.len(), |(n, _)| i + n);
            let word = &text[i..end];
            // A string prefix (`r"..."`, `f'...'`, `rb"..."`).
            let quote_next = text[end..].starts_with(['"', '\'']);
            if quote_next && word.len() <= 2 && word.chars().all(|ch| "rRbBfFuU".contains(ch)) {
                let close = string_end(text, end);
                out.push((start..close, TokenClass::String));
                i = close;
                continue;
            }
            let class = if KEYWORDS.contains(&word) {
                defining = word == "def" || word == "class";
                Some(TokenClass::Keyword)
            } else if defining || text[end..].starts_with('(') {
                defining = false;
                Some(TokenClass::Identifier)
            } else {
                None
            };
            if let Some(class) = class {
                out.push((start..end, class));
            }
            i = end;
        } else if c.is_ascii_digit() {
            let end = text[i..]
                .char_indices()
                .find(|(_, ch)| !(ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '.'))
                .map_or(text.len(), |(n, _)| i + n);
            out.push((start..end, TokenClass::Number));
            i = end;
        } else if c == '@'
            && text[..i]
                .rsplit('\n')
                .next()
                .is_some_and(|l| l.trim().is_empty())
        {
            let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
            out.push((start..end, TokenClass::Metadata));
            i = end;
        } else if ">-<=+*/%&|^~!:".contains(c) {
            let end = text[i..]
                .char_indices()
                .find(|(_, ch)| !">-<=+*/%&|^~!:".contains(*ch))
                .map_or(text.len(), |(n, _)| i + n);
            // A lone `:` ends a block header; it is not an operator worth colouring.
            if &text[i..end] != ":" {
                out.push((start..end, TokenClass::Operator));
            }
            i = end;
        } else {
            i += c.len_utf8();
        }
    }
    out
}

/// The spans of a text, in order.
pub(crate) type Lexer = fn(&str) -> Vec<(Range<usize>, TokenClass)>;

/// The coloured text of the Python pane, cached by text and palette.
#[derive(Default)]
pub struct PythonLayouter {
    key: Option<u64>,
    job: LayoutJob,
}

fn hash_of<T: Hash>(v: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

impl PythonLayouter {
    /// The laid-out text for the pane. `color` is the theme's colour for a token class.
    pub fn layout(
        &mut self,
        ui: &egui::Ui,
        text: &str,
        font: &egui::FontId,
        wrap: f32,
        color: &dyn Fn(TokenClass) -> egui::Color32,
    ) -> Arc<egui::Galley> {
        self.layout_with(spans, ui, text, font, wrap, color)
    }

    /// [`Self::layout`] with another language's lexer. One cache serves one language.
    pub(crate) fn layout_with(
        &mut self,
        lex: Lexer,
        ui: &egui::Ui,
        text: &str,
        font: &egui::FontId,
        wrap: f32,
        color: &dyn Fn(TokenClass) -> egui::Color32,
    ) -> Arc<egui::Galley> {
        let plain = color(TokenClass::Plain);
        let key = hash_of(&(text, font.size.to_bits(), plain.to_array(), {
            [
                TokenClass::Comment,
                TokenClass::Keyword,
                TokenClass::Identifier,
                TokenClass::String,
                TokenClass::Number,
                TokenClass::Operator,
                TokenClass::Metadata,
            ]
            .map(|c| color(c).to_array())
        }));
        if self.key != Some(key) {
            let fmt = |class| TextFormat {
                font_id: font.clone(),
                color: color(class),
                ..Default::default()
            };
            let mut job = LayoutJob {
                keep_trailing_whitespace: true,
                ..Default::default()
            };
            let mut pos = 0;
            for (r, class) in lex(text) {
                if r.start > pos {
                    job.append(&text[pos..r.start], 0.0, fmt(TokenClass::Plain));
                }
                job.append(&text[r.start..r.end], 0.0, fmt(class));
                pos = r.end;
            }
            if pos < text.len() || job.sections.is_empty() {
                job.append(&text[pos..], 0.0, fmt(TokenClass::Plain));
            }
            self.job = job;
            self.key = Some(key);
        }
        let mut job = self.job.clone();
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    }
}

/// The Python pane: a code editor box that fills the space, with `cache` colouring the text.
pub fn text_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    cache: &mut PythonLayouter,
    theme: &crate::theme::Theme,
) -> egui::Response {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let color = |c: TokenClass| theme.syntax_color(c);
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        cache.layout(ui, buf.as_str(), &font, wrap, &color)
    };
    ui.add_sized(
        ui.available_size(),
        egui::TextEdit::multiline(text)
            .code_editor()
            .desired_width(f32::INFINITY)
            .layouter(&mut layouter),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(text: &str) -> Vec<(&str, TokenClass)> {
        spans(text)
            .into_iter()
            .map(|(r, c)| (&text[r], c))
            .collect()
    }

    #[test]
    fn a_diagrams_program_is_coloured_by_part() {
        let got = classes(
            "from diagrams import Diagram  # top\nwith Diagram(\"a\", direction=\"LR\"):\n    n0 = EC2(\"x\")\n    n0 >> Edge(label='y') >> n1\n",
        );
        for want in [
            ("from", TokenClass::Keyword),
            ("import", TokenClass::Keyword),
            ("# top", TokenClass::Comment),
            ("with", TokenClass::Keyword),
            ("Diagram", TokenClass::Identifier),
            ("\"a\"", TokenClass::String),
            ("EC2", TokenClass::Identifier),
            (">>", TokenClass::Operator),
            ("'y'", TokenClass::String),
        ] {
            assert!(got.contains(&want), "{want:?} missing in {got:?}");
        }
    }

    #[test]
    fn strings_cover_prefixes_escapes_and_triple_quotes() {
        let t = "a = r\"x\\\"y\" + '''p\nq''' + 'open\nnext = 1";
        let got = classes(t);
        assert!(
            got.contains(&("r\"x\\\"y\"", TokenClass::String)),
            "{got:?}"
        );
        assert!(got.contains(&("'''p\nq'''", TokenClass::String)), "{got:?}");
        // An unclosed string stops at the end of its line.
        assert!(got.contains(&("'open", TokenClass::String)), "{got:?}");
        assert!(got.contains(&("1", TokenClass::Number)), "{got:?}");
    }

    #[test]
    fn def_and_class_names_decorators_and_numbers() {
        let got = classes("@deco(1)\ndef run(x=0x1F, y=2.5): pass\nclass Foo: pass\n");
        for want in [
            ("@deco(1)", TokenClass::Metadata),
            ("def", TokenClass::Keyword),
            ("run", TokenClass::Identifier),
            ("0x1F", TokenClass::Number),
            ("2.5", TokenClass::Number),
            ("Foo", TokenClass::Identifier),
        ] {
            assert!(got.contains(&want), "{want:?} missing in {got:?}");
        }
    }

    #[test]
    fn spans_are_ordered_on_char_boundaries_for_any_text() {
        for t in [
            "",
            "é = 'ü' # ñ",
            "\"unterminated",
            "'''never closed\n\n",
            "x = (",
            "日本語 = \"日本\" >> 変数",
            "\\",
            "r'",
        ] {
            let mut end = 0;
            for (r, _) in spans(t) {
                assert!(r.start >= end && r.end >= r.start, "{t:?}");
                assert!(
                    t.is_char_boundary(r.start) && t.is_char_boundary(r.end),
                    "{t:?}"
                );
                end = r.end;
            }
            assert!(end <= t.len());
        }
    }

    #[test]
    fn a_huge_text_is_left_plain() {
        assert!(spans(&"x = 1\n".repeat(300_000)).is_empty());
    }
}

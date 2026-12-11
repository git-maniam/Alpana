//! The styling statements shared by Class, State, ER, Requirement, Use Case and Block:
//! `classDef a,b css`, `class a,b cls`, `cssClass "a,b" cls`, `style id css` and the inline
//! `id:::a:::b` marks. The grammar matches Flowchart's.
//!
//! Every name and value carries an absolute span, so planners can rewrite just that range.
//! Kinds in which `class` is also a declaration (Class diagrams) must try their own grammar
//! before this one: here `class` is always a styling statement.

use crate::diag::{Diagnostic, Severity, Span};
use crate::scan::Scanner;

/// Longest accepted name, in bytes.
pub const MAX_NAME_LEN: usize = 4096;

/// Which statement a [`StyleStmt`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    /// `classDef a,b css`: `names` are class names, `value` the CSS.
    ClassDef,
    /// `class a,b cls`: `names` are targets, `value` the class name.
    Class,
    /// `cssClass "a,b" cls`: `names` are targets, `value` the class name.
    CssClass,
    /// `style id css`: `names` holds the one target, `value` the CSS.
    Style,
}

/// A name with its absolute span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The text.
    pub text: String,
    /// Where it is in the source.
    pub span: Span,
}

/// One parsed styling statement. The statement ends at a `;` or a `%%` comment, whichever
/// comes first, and trailing blanks are not part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleStmt {
    /// The statement kind.
    pub kind: StyleKind,
    /// The whole statement, keyword included (leading blanks excluded).
    pub span: Span,
    /// The keyword.
    pub keyword: Span,
    /// Class names or targets, see [`StyleKind`].
    pub names: Vec<Name>,
    /// The CSS or the class name, see [`StyleKind`].
    pub value: Name,
}

fn is_name_char(c: char) -> bool {
    !c.is_whitespace() && !matches!(c, ',' | ';' | '"')
}

fn shift(r: Span, at: usize) -> Span {
    r.start + at..r.end + at
}

fn err(at_span: Span, code: &'static str, msg: &str) -> Diagnostic {
    Diagnostic::new(Severity::Error, at_span, code, msg)
}

/// The end of the statement text in `line`: before the first `;` or `%%`, minus trailing blanks.
fn text_end(line: &str, from: usize) -> usize {
    let mut e = line.len();
    for (i, c) in line[from..].char_indices() {
        if c == ';' || line[from + i..].starts_with("%%") {
            e = from + i;
            break;
        }
    }
    while e > from && line.as_bytes()[e - 1].is_ascii_whitespace() {
        e -= 1;
    }
    e
}

/// Split `list` (starting at relative offset `base`) at commas into names, trimming blanks
/// around each. Every name must be non-empty, free of blanks and quotes, and at most
/// [`MAX_NAME_LEN`] long.
fn name_list(
    list: &str,
    base: usize,
    at: usize,
    code: &'static str,
) -> Result<Vec<Name>, Diagnostic> {
    let mut out = Vec::new();
    let mut start = 0;
    for part in list.split(',') {
        let lead = part.len() - part.trim_start().len();
        let text = part.trim();
        let span = shift(base + start + lead..base + start + lead + text.len(), at);
        if text.is_empty() {
            return Err(err(span, code, "Expected a name here."));
        }
        if text.len() > MAX_NAME_LEN || !text.chars().all(is_name_char) {
            return Err(err(span, code, "This is not a valid name."));
        }
        out.push(Name {
            text: text.to_string(),
            span,
        });
        start += part.len() + 1;
    }
    Ok(out)
}

fn single_name(text: &str, base: usize, at: usize, code: &'static str) -> Result<Name, Diagnostic> {
    let mut v = name_list(text, base, at, code)?;
    if v.len() != 1 {
        return Err(err(
            shift(base..base + text.len(), at),
            code,
            "Expected a single name here.",
        ));
    }
    Ok(v.remove(0))
}

/// Parse a styling statement from `line`, whose first byte is at absolute offset `at`.
///
/// `None` means `line` does not start with `classDef`, `cssClass`, `class` or `style`.
/// `Some(Err(_))` is a statement with a problem; the diagnostic's span points at it.
pub fn parse_style_statement(line: &str, at: usize) -> Option<Result<StyleStmt, Diagnostic>> {
    let mut sc = Scanner::new(line, 0);
    let lead = sc.skip_spaces();
    let (kind, keyword, code) = [
        ("classDef", StyleKind::ClassDef, "bad-classdef"),
        ("cssClass", StyleKind::CssClass, "bad-cssclass"),
        ("class", StyleKind::Class, "bad-class"),
        ("style", StyleKind::Style, "bad-style"),
    ]
    .into_iter()
    .find_map(|(kw, kind, code)| sc.eat_keyword(kw).map(|k| (kind, k, code)))?;
    let end = text_end(line, sc.pos());
    let body_start = {
        sc.skip_spaces();
        sc.pos().min(end)
    };
    let stmt = lead.end + at..end.max(keyword.end) + at;
    let keyword_abs = shift(keyword.clone(), at);
    let body = &line[body_start..end];
    let parsed = match kind {
        StyleKind::ClassDef | StyleKind::Style => name_then_css(body, body_start, at, code, kind),
        StyleKind::Class => targets_then_class(body, body_start, at, code),
        StyleKind::CssClass => quoted_targets_then_class(body, body_start, at, code),
    };
    Some(parsed.map(|(names, value)| StyleStmt {
        kind,
        span: stmt,
        keyword: keyword_abs,
        names,
        value,
    }))
}

type Parts = (Vec<Name>, Name);

/// `names css` where `names` is one blank-free token (a comma list for `classDef`).
fn name_then_css(
    body: &str,
    base: usize,
    at: usize,
    code: &'static str,
    kind: StyleKind,
) -> Result<Parts, Diagnostic> {
    let here = shift(base..base + body.len(), at);
    let split = body.find(char::is_whitespace).unwrap_or(body.len());
    if body.is_empty() {
        return Err(err(here, code, "Expected a name after the keyword."));
    }
    let token = &body[..split];
    let names = if kind == StyleKind::Style {
        vec![single_name(token, base, at, code)?]
    } else {
        name_list(token, base, at, code)?
    };
    let css_rel = split + (body[split..].len() - body[split..].trim_start().len());
    let css = &body[css_rel..];
    if css.is_empty() {
        let msg = if kind == StyleKind::Style {
            "Expected styles after the id, for example `style a fill:#f9f`."
        } else {
            "Expected styles after the class name, for example `classDef a fill:#f9f`."
        };
        return Err(err(shift(base + split..base + split, at), code, msg));
    }
    let value = Name {
        text: css.to_string(),
        span: shift(base + css_rel..base + body.len(), at),
    };
    Ok((names, value))
}

/// `a,b cls`: the class name is the last blank-delimited token, the targets are the rest.
fn targets_then_class(
    body: &str,
    base: usize,
    at: usize,
    code: &'static str,
) -> Result<Parts, Diagnostic> {
    let Some(sp) = body.rfind(char::is_whitespace) else {
        return Err(err(
            shift(base..base + body.len(), at),
            code,
            "Expected `class A,B name`.",
        ));
    };
    let cls_rel = sp + body[sp..].len() - body[sp..].trim_start().len();
    let targets = name_list(&body[..sp], base, at, code)?;
    let value = single_name(&body[cls_rel..], base + cls_rel, at, code)?;
    Ok((targets, value))
}

/// `"a,b" cls` (the quotes are optional): the target list, then the class name.
fn quoted_targets_then_class(
    body: &str,
    base: usize,
    at: usize,
    code: &'static str,
) -> Result<Parts, Diagnostic> {
    let mut sc = Scanner::new(body, 0);
    let (list_rel, rest_from) = match sc.quoted() {
        Some((whole, inner)) => (inner, whole.end),
        None => {
            let t = sc.until(char::is_whitespace);
            (t.clone(), t.end)
        }
    };
    let rest = &body[rest_from..];
    let cls_rel = rest_from + (rest.len() - rest.trim_start().len());
    if list_rel.is_empty() || cls_rel >= body.len() {
        return Err(err(
            shift(base..base + body.len(), at),
            code,
            "Expected `cssClass \"A,B\" name`.",
        ));
    }
    let targets = name_list(&body[list_rel.clone()], base + list_rel.start, at, code)?;
    let value = single_name(&body[cls_rel..], base + cls_rel, at, code)?;
    Ok((targets, value))
}

/// Split `id:::a:::b` (starting at absolute offset `at`) into the id span and the class spans.
/// Without `:::` the whole text is the id and the list is empty. A class span is empty when the
/// name is missing (`id:::`), so the caller can report it.
pub fn split_class_marks(s: &str, at: usize) -> (Span, Vec<Span>) {
    let Some(first) = s.find(":::") else {
        return (at..at + s.len(), Vec::new());
    };
    let mut marks = Vec::new();
    let mut start = first + 3;
    loop {
        let end = s[start..].find(":::").map_or(s.len(), |i| start + i);
        marks.push(at + start..at + end);
        if end >= s.len() {
            break;
        }
        start = end + 3;
    }
    (at..at + first, marks)
}

/// `classDef a,b css`
pub fn write_class_def(names: &[&str], css: &str) -> String {
    format!("classDef {} {css}", names.join(","))
}

/// `class a,b cls`
pub fn write_class(targets: &[&str], class: &str) -> String {
    format!("class {} {class}", targets.join(","))
}

/// `cssClass "a,b" cls`
pub fn write_css_class(targets: &[&str], class: &str) -> String {
    format!("cssClass \"{}\" {class}", targets.join(","))
}

/// `style id css`
pub fn write_style(target: &str, css: &str) -> String {
    format!("style {target} {css}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(line: &str, at: usize) -> StyleStmt {
        parse_style_statement(line, at)
            .unwrap_or_else(|| panic!("not a styling statement: {line:?}"))
            .unwrap_or_else(|d| panic!("{line:?}: {}", d.message))
    }

    fn texts(v: &[Name]) -> Vec<&str> {
        v.iter().map(|n| n.text.as_str()).collect()
    }

    #[test]
    fn classdef_names_and_css() {
        let s = ok("classDef a,b fill:#f9f,stroke:#333", 100);
        assert_eq!(s.kind, StyleKind::ClassDef);
        assert_eq!(texts(&s.names), ["a", "b"]);
        assert_eq!(s.names[1].span, 111..112);
        assert_eq!(s.value.text, "fill:#f9f,stroke:#333");
        assert_eq!(s.value.span, 113..134);
        assert_eq!(s.keyword, 100..108);
        assert_eq!(s.span, 100..134);
    }

    #[test]
    fn class_statement() {
        let s = ok("  class a, b hot", 0);
        assert_eq!(s.kind, StyleKind::Class);
        assert_eq!(texts(&s.names), ["a", "b"]);
        assert_eq!(s.value.text, "hot");
        assert_eq!(s.value.span, 13..16);
        assert_eq!(s.keyword, 2..7);
        assert_eq!(s.span, 2..16);
    }

    #[test]
    fn css_class_with_and_without_quotes() {
        let s = ok("cssClass \"Animal,Duck\" big", 10);
        assert_eq!(s.kind, StyleKind::CssClass);
        assert_eq!(texts(&s.names), ["Animal", "Duck"]);
        assert_eq!(s.names[0].span, 20..26);
        assert_eq!(s.value.text, "big");
        let s = ok("cssClass Animal big", 0);
        assert_eq!(texts(&s.names), ["Animal"]);
    }

    #[test]
    fn style_statement_and_terminators() {
        let s = ok("style n1 fill:#f00; %% red", 0);
        assert_eq!(s.kind, StyleKind::Style);
        assert_eq!(texts(&s.names), ["n1"]);
        assert_eq!(s.value.text, "fill:#f00");
        assert_eq!(s.span, 0..18);
        let s = ok("classDef a fill:#fff %% c", 0);
        assert_eq!(s.value.text, "fill:#fff");
    }

    #[test]
    fn non_styling_lines_are_none() {
        for l in [
            "",
            "classDiagram",
            "classes a",
            "styles x",
            "A --> B",
            "%% class a b",
            "  subgraph x",
        ] {
            assert!(parse_style_statement(l, 0).is_none(), "{l:?}");
        }
    }

    #[test]
    fn errors_point_at_the_problem() {
        let cases = [
            ("classDef", "bad-classdef"),
            ("classDef a", "bad-classdef"),
            ("classDef ,a fill:red", "bad-classdef"),
            ("class a", "bad-class"),
            ("class a,,b cls", "bad-class"),
            ("class a b c", "bad-class"),
            ("style a", "bad-style"),
            ("style a,b fill:red", "bad-style"),
            ("cssClass \"a\"", "bad-cssclass"),
            ("cssClass \"\" x", "bad-cssclass"),
        ];
        for (line, code) in cases {
            let d = parse_style_statement(line, 7).unwrap().unwrap_err();
            assert_eq!(d.code, code, "{line:?}");
            assert!(
                d.span.start >= 7 && d.span.end <= 7 + line.len(),
                "{line:?} {:?}",
                d.span
            );
        }
        let long = format!("class {} x", "n".repeat(MAX_NAME_LEN + 1));
        assert!(parse_style_statement(&long, 0).unwrap().is_err());
    }

    #[test]
    fn class_marks() {
        let one = |a: usize, b: usize| std::iter::once(a..b).collect::<Vec<Span>>();
        assert_eq!(split_class_marks("A", 5), (5..6, vec![]));
        assert_eq!(split_class_marks("A:::x", 5), (5..6, one(9, 10)));
        assert_eq!(
            split_class_marks("A:::x:::yy", 0),
            (0..1, vec![4..5, 8..10])
        );
        assert_eq!(split_class_marks("A:::", 0), (0..1, one(4, 4)));
        assert_eq!(split_class_marks("é:::é", 0), (0..2, one(5, 7)));
    }

    #[test]
    fn writers_round_trip() {
        let table = [
            write_class_def(&["a", "b"], "fill:#f9f,stroke:#333"),
            write_class(&["a", "b"], "hot"),
            write_css_class(&["Animal", "Duck"], "big"),
            write_style("n1", "fill:#f00"),
        ];
        let want = [
            (StyleKind::ClassDef, vec!["a", "b"], "fill:#f9f,stroke:#333"),
            (StyleKind::Class, vec!["a", "b"], "hot"),
            (StyleKind::CssClass, vec!["Animal", "Duck"], "big"),
            (StyleKind::Style, vec!["n1"], "fill:#f00"),
        ];
        for (line, (kind, names, value)) in table.iter().zip(want) {
            let s = ok(line, 0);
            assert_eq!(
                (s.kind, texts(&s.names), s.value.text.as_str()),
                (kind, names, value),
                "{line}"
            );
            assert_eq!(s.span, 0..line.len());
        }
        assert_eq!(table[0], "classDef a,b fill:#f9f,stroke:#333");
    }

    #[test]
    fn spans_index_the_source() {
        let src = "xx classDef  é,b  fill:red ;";
        let s = ok(&src[3..], 3);
        for n in s.names.iter().chain([&s.value]) {
            assert_eq!(&src[n.span.clone()], n.text);
        }
    }
}

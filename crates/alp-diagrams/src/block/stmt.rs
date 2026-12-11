//! Statement scanners of the Block grammar: block mentions (with shape, arrow and span), links,
//! `columns`, `space` and the three styling statements. Pure functions over a [`Scanner`]; the
//! parser decides what the pieces mean.

use super::model::{ArrowSite, ShapeSite};
use super::syntax::{
    closers, is_id_char, is_word, link_opener, link_token, openers, parse_dirs,
    shape_of, ArrowDir, Cols, LinkStyle,
};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::Scanner;
use alp_mermaid_common::{Diagnostic, Severity};

type Res<T> = Result<T, Diagnostic>;

fn err(span: Span, code: &'static str, msg: &str) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

/// One scanned block mention.
#[derive(Debug, Clone)]
pub struct MentionP {
    /// The whole mention.
    pub span: Span,
    /// The id token.
    pub id: Span,
    /// The id text.
    pub id_text: String,
    /// Shape delimiters, shape key and label.
    pub shape: Option<(ShapeSite, &'static str, String)>,
    /// Arrow decoration, label and directions.
    pub arrow: Option<(ArrowSite, String, Vec<ArrowDir>)>,
    /// `:n` span and value.
    pub colon: Option<(Span, u32)>,
}

/// One scanned link.
#[derive(Debug, Clone)]
pub struct LinkP {
    /// Line and heads.
    pub style: LinkStyle,
    /// The label text.
    pub label: Option<String>,
    /// The quoted label with its quotes.
    pub label_span: Option<Span>,
    /// From the first character of the link to its last.
    pub op: Span,
}

/// A scanned statement of mentions joined by links.
#[derive(Debug, Clone, Default)]
pub struct Nodes {
    /// The mentions, in order.
    pub mentions: Vec<MentionP>,
    /// `links[i]` joins `mentions[i]` and `mentions[i + 1]`.
    pub links: Vec<LinkP>,
}

/// Skip every kind of whitespace, line breaks included.
pub fn ws_all(sc: &mut Scanner<'_>) {
    sc.until(|c| !c.is_whitespace());
}

fn next_char_span(sc: &Scanner<'_>) -> Span {
    let n = sc.rest().chars().next().map_or(0, char::len_utf8);
    sc.pos()..sc.pos() + n.max(1)
}

/// Consume the first `n` bytes of the rest (the caller guarantees a character boundary).
fn take(sc: &mut Scanner<'_>, n: usize) -> Span {
    let s = sc.rest().get(..n).unwrap_or("").to_owned();
    sc.eat(&s).unwrap_or(sc.pos()..sc.pos())
}

fn scan_shape(sc: &mut Scanner<'_>, open: &'static str) -> Res<(ShapeSite, &'static str, String)> {
    let o = sc.eat(open).unwrap_or(sc.pos()..sc.pos());
    let Some((q, inner)) = sc.quoted() else {
        return Err(err(
            o,
            "bad-label",
            "A block label must be in double quotes right after the bracket, for example `a[\"text\"]`.",
        ));
    };
    let text = sc.text(&inner).to_owned();
    if text.starts_with('`') {
        return Err(err(
            q,
            "bad-label",
            "Mermaid does not accept markdown labels in a Block diagram.",
        ));
    }
    let Some(c) = closers(open)
        .iter()
        .find_map(|c| sc.eat(c).map(|s| (s, *c)))
    else {
        return Err(err(
            next_char_span(sc),
            "bad-label",
            "Expected the closing bracket of the shape here.",
        ));
    };
    let Some(key) = shape_of(open, c.1) else {
        return Err(err(o, "bad-label", "This shape is not supported."));
    };
    Ok((
        ShapeSite {
            open: o,
            quoted: q,
            close: c.0,
        },
        key,
        text,
    ))
}

fn scan_arrow(sc: &mut Scanner<'_>) -> Res<(ArrowSite, String, Vec<ArrowDir>)> {
    let o = sc.eat("<[").unwrap_or(sc.pos()..sc.pos());
    let Some((q, inner)) = sc.quoted() else {
        return Err(err(
            o,
            "bad-arrow",
            "A block arrow is `id<[\"label\"]>(direction)`.",
        ));
    };
    let text = sc.text(&inner).to_owned();
    let Some(t0) = sc.eat("]>") else {
        return Err(err(
            next_char_span(sc),
            "bad-arrow",
            "Expected `]>(direction)` here.",
        ));
    };
    sc.skip_spaces();
    if sc.eat("(").is_none() {
        return Err(err(
            next_char_span(sc),
            "bad-arrow",
            "Expected `(` and a direction: right, left, up, down, x or y.",
        ));
    }
    let dirs = sc.until(|c| c == ')' || c == '\n');
    let Some(close) = sc.eat(")") else {
        return Err(err(dirs, "bad-arrow", "Expected `)` after the directions."));
    };
    let Some(parsed) = parse_dirs(sc.text(&dirs)) else {
        return Err(err(
            dirs,
            "bad-arrow",
            "Directions are right, left, up, down, x and y, separated by commas.",
        ));
    };
    Ok((
        ArrowSite {
            open: o,
            quoted: q,
            tail: t0.start..close.end,
            dirs,
        },
        text,
        parsed,
    ))
}

/// One block mention: `id`, `id["x"]`, `id<["x"]>(right)`, each with an optional `:n`.
pub fn scan_mention(sc: &mut Scanner<'_>) -> Res<MentionP> {
    let start = sc.pos();
    let Some(id) = sc.ident(is_id_char) else {
        return Err(err(
            next_char_span(sc),
            "bad-statement",
            "Expected a block id here.",
        ));
    };
    let id_text = sc.text(&id).to_owned();
    let mut end = id.end;
    let (mut shape, mut arrow) = (None, None);
    let before = sc.clone();
    sc.skip_spaces();
    if sc.rest().starts_with("<[") {
        arrow = Some(scan_arrow(sc)?);
        end = sc.pos();
    } else if let Some(open) = openers().iter().find(|o| sc.rest().starts_with(**o)) {
        shape = Some(scan_shape(sc, open)?);
        end = sc.pos();
    } else {
        *sc = before;
    }
    let mut colon = None;
    let mut p = sc.clone();
    p.skip_spaces();
    if p.rest().starts_with(':') {
        let digits = p.rest()[1..].bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            let whole = take(&mut p, digits + 1);
            let n = p
                .text(&whole)
                .trim_start_matches(':')
                .parse::<u32>()
                .unwrap_or(u32::MAX);
            end = whole.end;
            colon = Some((whole, n));
            *sc = p;
        }
    }
    Ok(MentionP {
        span: start..end,
        id,
        id_text,
        shape,
        arrow,
        colon,
    })
}

/// A link at the scanner, if one starts there; consumes it and the whitespace after it.
fn scan_link(sc: &mut Scanner<'_>) -> Res<Option<LinkP>> {
    let start = sc.pos();
    if let Some((n, st)) = link_token(sc.rest(), false) {
        take(sc, n);
        let op = start..sc.pos();
        ws_all(sc);
        return Ok(Some(LinkP {
            style: st,
            label: None,
            label_span: None,
            op,
        }));
    }
    let Some((n, opener)) = link_opener(sc.rest()) else {
        return Ok(None);
    };
    let mut q = sc.clone();
    take(&mut q, n);
    ws_all(&mut q);
    if !q.rest().starts_with('"') {
        return Ok(None);
    }
    let Some((quoted, inner)) = q.quoted() else {
        return Err(err(
            start..start + n,
            "bad-link",
            "This link label has no closing quote.",
        ));
    };
    let label = q.text(&inner).to_owned();
    ws_all(&mut q);
    let Some((cn, closer)) = link_token(q.rest(), true) else {
        return Err(err(
            next_char_span(&q),
            "bad-link",
            "Expected the end of the link here, for example `-->`.",
        ));
    };
    take(&mut q, cn);
    let op = start..q.pos();
    ws_all(&mut q);
    *sc = q;
    Ok(Some(LinkP {
        style: LinkStyle {
            start_arrow: opener.start_arrow,
            line: opener.line,
            end: closer.end,
        },
        label: Some(label),
        label_span: Some(quoted),
        op,
    }))
}

/// A statement of mentions joined by links.
pub fn scan_nodes(sc: &mut Scanner<'_>) -> Res<Nodes> {
    let mut out = Nodes::default();
    out.mentions.push(scan_mention(sc)?);
    loop {
        let mut p = sc.clone();
        ws_all(&mut p);
        let Some(link) = scan_link(&mut p)? else { break };
        let op = link.op.clone();
        let m = scan_mention(&mut p).map_err(|mut d| {
            d.span = op;
            d.message = "Expected a block after the link.".to_owned();
            d
        })?;
        out.links.push(link);
        out.mentions.push(m);
        *sc = p;
    }
    Ok(out)
}

/// `columns n` or `columns auto` at the scanner: the statement, the value token and the value.
/// `None` when the text is not a columns statement (then `columns` is an ordinary id).
pub fn scan_columns(sc: &mut Scanner<'_>) -> Option<Res<(Span, Span, Cols)>> {
    let mut p = sc.clone();
    let kw = p.eat_keyword("columns")?;
    if !p.rest().starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    ws_all(&mut p);
    let (value, cols) = if let Some(v) = p.eat_keyword("auto") {
        (v, Cols::Auto)
    } else {
        let digits = p.rest().bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let v = take(&mut p, digits);
        let n = p.text(&v).parse::<u32>().unwrap_or(u32::MAX);
        if n == 0 {
            *sc = p;
            return Some(Err(err(
                v,
                "bad-columns",
                "Columns must be an integer greater than 0.",
            )));
        }
        (v, Cols::N(n))
    };
    let stmt = kw.start..value.end;
    *sc = p;
    Some(Ok((stmt, value, cols)))
}

/// `space` or `space:n` at the scanner: the token and the span.
pub fn scan_space(sc: &mut Scanner<'_>) -> Option<(Span, Option<u32>)> {
    let after = sc.rest().strip_prefix("space")?;
    if let Some(d) = after.strip_prefix(':') {
        let digits = d.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let n = d[..digits].parse::<u32>().unwrap_or(u32::MAX);
        return Some((take(sc, 6 + digits), Some(n)));
    }
    if after.chars().next().is_some_and(is_word) {
        return None;
    }
    Some((take(sc, 5), None))
}

/// A parsed `classDef`, `class` or `style` statement.
#[derive(Debug, Clone)]
pub enum Styling {
    /// `classDef name css`.
    ClassDef {
        /// Class name.
        name: String,
        /// CSS text, trimmed.
        css: String,
        /// CSS span.
        css_span: Span,
        /// Statement.
        span: Span,
    },
    /// `class a,b name`.
    Class {
        /// Targets.
        targets: Vec<(String, Span)>,
        /// Class name.
        class: String,
        /// Statement.
        span: Span,
    },
    /// `style a,b css`.
    Style {
        /// Targets.
        targets: Vec<(String, Span)>,
        /// CSS text, trimmed (may be empty).
        css: String,
        /// CSS span.
        css_span: Span,
        /// Statement.
        span: Span,
    },
}

fn word_end(s: &str, from: usize) -> usize {
    from + s[from..]
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count()
}

fn blank_end(s: &str, from: usize) -> usize {
    from + s[from..]
        .bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

type Targets = Vec<(String, Span)>;

fn id_list(line: &str, at: usize, from: usize, code: &'static str) -> Res<(Targets, usize)> {
    let mut out = Vec::new();
    let mut i = from;
    loop {
        let e = word_end(line, i);
        if e == i {
            return Err(err(at + i..at + i + 1, code, "Expected a block id here."));
        }
        out.push((line[i..e].to_owned(), at + i..at + e));
        i = e;
        if line[i..].starts_with(',') {
            i = blank_end(line, i + 1);
        } else {
            return Ok((out, i));
        }
    }
}

/// Parse a styling statement at the start of `line` (whose first byte is at `at`). `None` when
/// the line does not start with one of the keywords followed by a blank.
pub fn scan_styling(line: &str, at: usize) -> Option<Res<Styling>> {
    let end = line.trim_end().len();
    let kw = ["classDef", "class", "style"].into_iter().find(|k| {
        line.strip_prefix(k)
            .is_some_and(|r| r.starts_with([' ', '\t']))
    })?;
    let i = blank_end(line, kw.len());
    let span = at..at + end;
    let rest_from = |j: usize| {
        let j = blank_end(line, j).min(end);
        (line[j..end].to_owned(), at + j..at + end)
    };
    Some(match kw {
        "classDef" => {
            let e = word_end(line, i);
            if e == i {
                return Some(Err(err(
                    span,
                    "bad-classdef",
                    "Expected `classDef name styles`.",
                )));
            }
            let (css, css_span) = rest_from(e);
            Ok(Styling::ClassDef {
                name: line[i..e].to_owned(),
                css,
                css_span,
                span,
            })
        }
        "class" => id_list(line, at, i, "bad-class").and_then(|(targets, e)| {
            let (class, _) = rest_from(e);
            if class.is_empty() {
                return Err(err(span.clone(), "bad-class", "Expected `class a,b name`."));
            }
            Ok(Styling::Class {
                targets,
                class,
                span,
            })
        }),
        _ => id_list(line, at, i, "bad-style").map(|(targets, e)| {
            let (css, css_span) = rest_from(e);
            Styling::Style {
                targets,
                css,
                css_span,
                span,
            }
        }),
    })
}

//! Lossless line parser shared by the line-oriented kinds.

use super::{Grammar, LineModel, LineParse};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::{CstBuilder, NodeKind as CstKind, TokKind};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};

const NK_HEADER: CstKind = CstKind(1);
const NK_STMT: CstKind = CstKind(2);
const NK_DIRECTIVE: CstKind = CstKind(3);

fn emit_to(b: &mut CstBuilder, src: &str, to: usize) {
    let to = to.min(src.len());
    while b.pos() < to {
        let p = b.pos();
        let rest = &src[p..to];
        let Some(c) = rest.chars().next() else { break };
        let (kind, len) = if rest.starts_with("\r\n") {
            (TokKind::Newline, 2)
        } else if c == '\n' {
            (TokKind::Newline, 1)
        } else if c == ' ' || c == '\t' || c == '\r' {
            let n = rest
                .bytes()
                .take_while(|ch| matches!(ch, b' ' | b'\t' | b'\r'))
                .count();
            (TokKind::Whitespace, n.max(1))
        } else if rest.starts_with("%%") {
            (
                TokKind::Comment,
                rest.find(['\r', '\n']).unwrap_or(rest.len()),
            )
        } else if c.is_alphanumeric() || c == '_' || c == '-' {
            let n: usize = rest
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '-')
                .map(char::len_utf8)
                .sum();
            (TokKind::Word, n.max(1))
        } else {
            (TokKind::Punct, c.len_utf8())
        };
        b.token(kind, len);
    }
}

fn leading_ws(s: &str) -> usize {
    s.bytes().take_while(|b| *b == b' ' || *b == b'\t').count()
}

/// Width of the indentation, a tab counting as 4.
fn indent_width(s: &str) -> usize {
    s.bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .map(|b| if b == b'\t' { 4 } else { 1 })
        .sum()
}

pub(super) fn parse<G: Grammar>(input: &ParseInput<'_>) -> ParseOutcome {
    let src = input.src;
    if src.len() > MAX_INPUT {
        return ParseOutcome::Parsed(ParseOutput {
            model: None,
            cst: None,
            diagnostics: vec![Diagnostic::new(
                Severity::Error,
                0..0,
                "input-too-large",
                format!(
                    "The diagram is larger than the {} MB limit.",
                    MAX_INPUT >> 20
                ),
            )],
            passthrough: Vec::new(),
        });
    }
    let mut body = input.body_start.min(src.len());
    while !src.is_char_boundary(body) {
        body -= 1;
    }

    let mut m = LineModel::<G>::new();
    let mut b = CstBuilder::new(src);
    let mut diags = Vec::new();
    let mut passthrough = Vec::new();
    let mut header_seen = false;
    let mut in_acc_block = false;
    let mut indents: Vec<usize> = Vec::new();

    emit_to(&mut b, src, body);
    let mut pos = body;
    while pos < src.len() {
        let line_start = pos;
        let line_end = src[pos..].find('\n').map_or(src.len(), |r| pos + r + 1);
        let raw = &src[line_start..line_end];
        let text_end = raw.trim_end_matches(['\r', '\n']);
        let trimmed = text_end.trim();
        pos = line_end;

        if in_acc_block {
            emit_to(&mut b, src, line_end);
            if trimmed.contains('}') {
                in_acc_block = false;
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            emit_to(&mut b, src, line_end);
            continue;
        }
        let lead = leading_ws(text_end);
        let stmt_start = line_start + lead;
        let stmt_end = line_start + text_end.trim_end().len();
        if header_seen && (trimmed.starts_with("accTitle") || trimmed.starts_with("accDescr")) {
            emit_to(&mut b, src, stmt_start);
            b.start_node(NK_DIRECTIVE);
            emit_to(&mut b, src, stmt_end);
            b.finish_node();
            passthrough.push(stmt_start..stmt_end);
            if trimmed.starts_with("accDescr") && trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_block = true;
            }
            emit_to(&mut b, src, line_end);
            continue;
        }

        if !header_seen {
            emit_to(&mut b, src, stmt_start);
            if let Some(h) = G::parse_header(trimmed) {
                header_seen = true;
                m.set_header(h, line_start..stmt_end);
                b.start_node(NK_HEADER);
                emit_to(&mut b, src, stmt_end);
                b.finish_node();
            } else {
                b.start_node(CstKind::ERROR);
                emit_to(&mut b, src, stmt_end);
                b.finish_node();
                diags.push(Diagnostic::new(
                    Severity::Error,
                    stmt_start..stmt_end,
                    "expected-header",
                    format!("Expected the `{}` header.", G::header_keywords()[0]),
                ));
            }
            emit_to(&mut b, src, line_end);
            continue;
        }

        // A statement that continues on the next lines (a multi-line markdown string).
        let (mut line_end, mut text_end, mut stmt_end) = (line_end, text_end, stmt_end);
        while G::needs_more(&src[stmt_start..stmt_end]) && line_end < src.len() {
            line_end = src[line_end..]
                .find('\n')
                .map_or(src.len(), |r| line_end + r + 1);
            text_end = src[line_start..line_end].trim_end_matches(['\r', '\n']);
            stmt_end = line_start + text_end.trim_end().len();
        }
        pos = line_end;
        let trimmed = src[stmt_start..stmt_end].trim();

        // Indentation level from a stack of widths.
        let w = indent_width(text_end);
        while indents.last().is_some_and(|&t| t > w) {
            indents.pop();
        }
        if indents.last().is_none_or(|&t| t < w) {
            indents.push(w);
        }
        let raw_depth = indents.len() - 1;

        emit_to(&mut b, src, stmt_start);
        match G::parse_line(trimmed, raw_depth, &m.entries) {
            LineParse::Item(item) => {
                let depth = G::normalize_depth(&item, raw_depth, &m.entries);
                b.start_node(NK_STMT);
                emit_to(&mut b, src, stmt_end);
                b.finish_node();
                m.push_parsed(item, depth, line_start..stmt_end);
            }
            LineParse::Skip => {
                b.start_node(NK_DIRECTIVE);
                emit_to(&mut b, src, stmt_end);
                b.finish_node();
                passthrough.push(stmt_start..stmt_end);
            }
            LineParse::Error(msg) => {
                b.start_node(CstKind::ERROR);
                emit_to(&mut b, src, stmt_end);
                b.finish_node();
                diags.push(Diagnostic::new(
                    Severity::Error,
                    stmt_start..stmt_end,
                    "invalid-statement",
                    msg,
                ));
            }
        }
        emit_to(&mut b, src, line_end);
    }
    emit_to(&mut b, src, src.len());
    if !header_seen {
        diags.push(Diagnostic::new(
            Severity::Error,
            0..0,
            "expected-header",
            format!("Expected the `{}` header.", G::header_keywords()[0]),
        ));
    }
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = b.finish();
    m.rebuild_spans();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough,
    })
}

/// Canonical text of `text` parsed as this kind; `None` on errors or no model.
pub(super) fn canonical_of<G: Grammar>(text: &str) -> Option<String> {
    use alp_core::model::SerializeStyle;
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &G::defaults(),
    );
    let input = ParseInput {
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(out) = parse::<G>(&input) else {
        return None;
    };
    if out
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
    {
        return None;
    }
    out.model.map(|m| m.serialize(&SerializeStyle::default()))
}

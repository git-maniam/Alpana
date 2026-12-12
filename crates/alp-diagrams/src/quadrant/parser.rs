//! Lossless CST parser for Quadrant Chart (`quadrantChart`, spec §12.11).

use super::model::{AxisDef, ClassDef, PointDef, QuadrantChart, QuadrantLabel, TitleDef};
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind as CstKind, TokKind};
use alp_mermaid_common::diag::Span;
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
        } else if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            let n = rest
                .bytes()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == b'_' || *ch == b'-')
                .count();
            (TokKind::Word, n.max(1))
        } else {
            (TokKind::Punct, c.len_utf8())
        };
        b.token(kind, len);
    }
}

/// Entry point used by `DiagramKind::parse`.
pub(super) fn parse(input: &ParseInput<'_>) -> ParseOutcome {
    let src = input.src;
    if src.len() > MAX_INPUT {
        return ParseOutcome::Parsed(ParseOutput {
            model: None,
            cst: None,
            diagnostics: vec![Diagnostic::new(
                Severity::Error,
                0..0,
                "input-too-large",
                format!("The diagram is larger than the {} MB limit.", MAX_INPUT >> 20),
            )],
            passthrough: Vec::new(),
        });
    }

    let mut body = input.body_start.min(src.len());
    while !src.is_char_boundary(body) {
        body -= 1;
    }

    let mut m = QuadrantChart::new();
    read_config(&mut m, input);

    let mut b = CstBuilder::new(src);
    let mut diags = Vec::new();
    let mut passthrough = Vec::new();
    let mut header_seen = false;
    let mut in_acc_descr_block = false;

    emit_to(&mut b, src, body);

    let mut pos = body;
    while pos < src.len() {
        let line_start = pos;
        let line_end = match src[pos..].find('\n') {
            Some(rel) => pos + rel + 1,
            None => src.len(),
        };
        let raw_line = &src[line_start..line_end];
        let trimmed_end = raw_line.trim_end_matches(['\r', '\n']);
        let trimmed = trimmed_end.trim();

        if in_acc_descr_block {
            emit_to(&mut b, src, line_end);
            if trimmed.contains('}') {
                in_acc_descr_block = false;
            }
            pos = line_end;
            continue;
        }

        if trimmed.is_empty() || trimmed.starts_with("%%") {
            emit_to(&mut b, src, line_end);
            pos = line_end;
            continue;
        }

        // Accessibility statements (kept verbatim as passthrough).
        if trimmed.starts_with("accTitle") || trimmed.starts_with("accDescr") {
            let lead = leading_ws(trimmed_end);
            emit_to(&mut b, src, line_start + lead);
            b.start_node(NK_DIRECTIVE);
            emit_to(&mut b, src, line_start + trimmed_end.len());
            b.finish_node();
            passthrough.push(line_start..line_start + trimmed_end.len());
            if trimmed.starts_with("accDescr") && trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr_block = true;
            }
            emit_to(&mut b, src, line_end);
            pos = line_end;
            continue;
        }

        let lead = leading_ws(trimmed_end);
        let stmt_start = line_start + lead;
        let (code_part, _comment) = split_inline_comment(trimmed);
        let code_trimmed = code_part.trim_end();
        let stmt_end = stmt_start + code_trimmed.len();

        if !header_seen {
            if let Some(kw) = parse_header(code_trimmed) {
                header_seen = true;
                m.header = kw.to_owned();
                m.header_span = stmt_start..stmt_end;
                emit_to(&mut b, src, stmt_start);
                b.start_node(NK_HEADER);
                b.token(TokKind::Word, stmt_end - stmt_start);
                b.finish_node();
                emit_to(&mut b, src, line_end);
                pos = line_end;
                continue;
            } else {
                emit_to(&mut b, src, stmt_start);
                b.start_node(CstKind::ERROR);
                emit_to(&mut b, src, stmt_end);
                b.finish_node();
                diags.push(Diagnostic::new(
                    Severity::Error,
                    stmt_start..stmt_end,
                    "expected-header",
                    "Expected `quadrantChart` header.",
                ));
                emit_to(&mut b, src, line_end);
                pos = line_end;
                continue;
            }
        }

        emit_to(&mut b, src, stmt_start);
        b.start_node(NK_STMT);
        emit_to(&mut b, src, stmt_end);
        b.finish_node();

        parse_statement(
            code_trimmed,
            stmt_start,
            line_start..line_start + trimmed_end.len(),
            &mut m,
            &mut diags,
        );

        emit_to(&mut b, src, line_end);
        pos = line_end;
    }

    emit_to(&mut b, src, src.len());
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = b.finish();
    m.assign_ids();

    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough,
    })
}

fn read_config(m: &mut QuadrantChart, input: &ParseInput<'_>) {
    let cfg = input.config;
    if let Some(w) = cfg
        .get(&["quadrantChart", "chartWidth"])
        .and_then(|v| v.as_f64())
        .filter(|w| *w >= 100.0 && *w <= 4000.0)
    {
        m.chart_width = w;
    }
    if let Some(h) = cfg
        .get(&["quadrantChart", "chartHeight"])
        .and_then(|v| v.as_f64())
        .filter(|h| *h >= 100.0 && *h <= 4000.0)
    {
        m.chart_height = h;
    }
    if let Some(r) = cfg
        .get(&["quadrantChart", "pointRadius"])
        .and_then(|v| v.as_f64())
        .filter(|r| *r >= 1.0 && *r <= 50.0)
    {
        m.default_point_radius = r;
    }
}

fn leading_ws(s: &str) -> usize {
    s.bytes().take_while(|b| *b == b' ' || *b == b'\t').count()
}

fn split_inline_comment(s: &str) -> (&str, Option<&str>) {
    let mut in_sq = false;
    let mut in_dq = false;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if !in_dq => in_sq = !in_sq,
            b'"' if !in_sq => in_dq = !in_dq,
            b'%' if !in_sq && !in_dq && i + 1 < bytes.len() && bytes[i + 1] == b'%' => {
                return (&s[..i], Some(&s[i..]));
            }
            _ => {}
        }
        i += 1;
    }
    (s, None)
}

fn parse_header(code: &str) -> Option<&str> {
    if code == "quadrantChart" {
        return Some("quadrantChart");
    }
    if let Some(rest) = code.strip_prefix("quadrantChart") {
        if rest.starts_with(|c: char| c.is_whitespace() || c == ':') {
            return Some(&code[.."quadrantChart".len()]);
        }
    }
    None
}

fn parse_statement(
    code: &str,
    base: usize,
    stmt_span: Span,
    m: &mut QuadrantChart,
    diags: &mut Vec<Diagnostic>,
) {
    // title <text>
    if let Some(rest) = strip_kw(code, "title") {
        let ws = leading_ws(rest);
        let text = rest[ws..].trim();
        let t_start = base + "title".len() + (code.len() - "title".len() - rest.len()) + ws;
        let t_end = t_start + text.len();
        m.title = Some(TitleDef {
            text: unquote(text),
            id: ElementId(0),
            stmt_span,
            text_span: t_start..t_end,
        });
        return;
    }

    // quadrant-1..4 <text>
    for (idx, slot) in m.quadrants.iter_mut().enumerate() {
        let kw = format!("quadrant-{}", idx + 1);
        if let Some(rest) = strip_kw(code, &kw) {
            let ws = leading_ws(rest);
            let text = rest[ws..].trim();
            let t_start = base + (code.len() - rest.len()) + ws;
            let t_end = t_start + text.len();
            *slot = Some(QuadrantLabel {
                index: idx + 1,
                text: unquote(text),
                id: ElementId(0),
                stmt_span,
                text_span: t_start..t_end,
            });
            return;
        }
    }

    // x-axis / y-axis
    if let Some(rest) = strip_kw(code, "x-axis") {
        let offset = base + (code.len() - rest.len());
        m.x_axis = Some(parse_axis(rest, offset, stmt_span));
        return;
    }
    if let Some(rest) = strip_kw(code, "y-axis") {
        let offset = base + (code.len() - rest.len());
        m.y_axis = Some(parse_axis(rest, offset, stmt_span));
        return;
    }

    // classDef <name> <attrs>
    if let Some(rest) = strip_kw(code, "classDef") {
        let trimmed = rest.trim();
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace());
        let name = parts.next().unwrap_or("").trim();
        let attrs = parts.next().unwrap_or("").trim();
        if name.is_empty() {
            diags.push(Diagnostic::new(
                Severity::Error,
                stmt_span,
                "bad-classdef",
                "Expected class name after `classDef`.",
            ));
            return;
        }
        let parsed = parse_style_attrs(attrs);
        let cd = ClassDef {
            name: name.to_owned(),
            radius: parsed.radius,
            color: parsed.color,
            stroke_color: parsed.stroke_color,
            stroke_width: parsed.stroke_width,
            raw_attrs: attrs.to_owned(),
            stmt_span,
        };
        if let Some(existing) = m.class_defs.iter_mut().find(|c| c.name == name) {
            *existing = cd;
        } else {
            m.class_defs.push(cd);
        }
        return;
    }

    // Data point: Name[:::class]: [x, y] [attrs]
    let diagnostics_before_point = diags.len();
    if let Some(pt) = parse_point(code, base, stmt_span.clone(), diags) {
        m.points.push(pt);
        return;
    }
    if diags.len() > diagnostics_before_point {
        return;
    }

    diags.push(Diagnostic::new(
        Severity::Error,
        stmt_span,
        "bad-statement",
        format!("Unrecognised quadrantChart statement: `{code}`."),
    ));
}

fn strip_kw<'a>(code: &'a str, kw: &str) -> Option<&'a str> {
    let rest = code.strip_prefix(kw)?;
    if rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace()) {
        Some(rest)
    } else {
        None
    }
}

fn parse_axis(rest: &str, offset: usize, stmt_span: Span) -> AxisDef {
    let ws = leading_ws(rest);
    let body = &rest[ws..];
    let body_off = offset + ws;

    if let Some(arrow_idx) = find_outside_quotes(body, "-->") {
        let left_raw = &body[..arrow_idx];
        let left_trim = left_raw.trim();
        let l_ws = leading_ws(left_raw);
        let first_span = (body_off + l_ws)..(body_off + l_ws + left_trim.len());

        let right_raw = &body[arrow_idx + 3..];
        let right_trim = right_raw.trim();
        let r_ws = leading_ws(right_raw);
        let r_start = body_off + arrow_idx + 3 + r_ws;
        let second_span = r_start..(r_start + right_trim.len());

        AxisDef {
            first: unquote(left_trim),
            second: Some(unquote(right_trim)),
            first_id: ElementId(0),
            second_id: None,
            stmt_span,
            first_span,
            second_span: Some(second_span),
        }
    } else {
        let trimmed = body.trim();
        let first_span = body_off..(body_off + trimmed.len());
        AxisDef {
            first: unquote(trimmed),
            second: None,
            first_id: ElementId(0),
            second_id: None,
            stmt_span,
            first_span,
            second_span: None,
        }
    }
}

fn find_outside_quotes(s: &str, needle: &str) -> Option<usize> {
    let mut in_sq = false;
    let mut in_dq = false;
    let bytes = s.as_bytes();
    let nb = needle.as_bytes();
    let mut i = 0;
    while i + nb.len() <= bytes.len() {
        match bytes[i] {
            b'\'' if !in_dq => in_sq = !in_sq,
            b'"' if !in_sq => in_dq = !in_dq,
            _ if !in_sq && !in_dq && &bytes[i..i + nb.len()] == nb => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn parse_point(
    code: &str,
    base: usize,
    stmt_span: Span,
    diags: &mut Vec<Diagnostic>,
) -> Option<PointDef> {
    // Find `:` outside quotes that is followed by `[x, y]`.
    let colon_idx = find_point_colon(code)?;
    let head = code[..colon_idx].trim_end();
    let after_colon = &code[colon_idx + 1..];

    let (raw_name, class_name) = if let Some(cls_idx) = find_outside_quotes(head, ":::") {
        (head[..cls_idx].trim_end(), Some(head[cls_idx + 3..].trim().to_owned()))
    } else {
        (head, None)
    };

    if raw_name.is_empty() {
        return None;
    }

    let quoted = (raw_name.starts_with('"') && raw_name.ends_with('"') && raw_name.len() >= 2)
        || (raw_name.starts_with('\'') && raw_name.ends_with('\'') && raw_name.len() >= 2);
    let name = unquote(raw_name);
    let name_span = base..(base + raw_name.len());

    let ws_after = leading_ws(after_colon);
    let bracket_part = &after_colon[ws_after..];
    if !bracket_part.starts_with('[') {
        return None;
    }
    let close_idx = bracket_part.find(']')?;
    let coords_start = base + colon_idx + 1 + ws_after;
    let coords_end = coords_start + close_idx + 1;
    let coords_span = coords_start..coords_end;

    let inner = &bracket_part[1..close_idx];
    let Some((xs, ys)) = inner.split_once(',') else {
        diags.push(Diagnostic::new(
            Severity::Error,
            coords_span,
            "bad-coords",
            "Point coordinates must be `[x, y]`.",
        ));
        return None;
    };

    let (Ok(x), Ok(y)) = (xs.trim().parse::<f64>(), ys.trim().parse::<f64>()) else {
        diags.push(Diagnostic::new(
            Severity::Error,
            coords_span,
            "bad-coords",
            "Point coordinates must be valid numbers.",
        ));
        return None;
    };

    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) || !x.is_finite() || !y.is_finite() {
        diags.push(Diagnostic::new(
            Severity::Error,
            coords_span,
            "bad-coords",
            "Point coordinates must be between 0.0 and 1.0.",
        ));
        return None;
    }

    let rest = bracket_part[close_idx + 1..].trim();
    let style_span = if rest.is_empty() {
        None
    } else {
        let s_off = coords_end + leading_ws(&bracket_part[close_idx + 1..]);
        Some(s_off..(s_off + rest.len()))
    };
    let parsed_style = parse_style_attrs(rest);

    Some(PointDef {
        id: ElementId(0),
        name,
        quoted,
        class_name,
        x,
        y,
        radius: parsed_style.radius,
        color: parsed_style.color,
        stroke_color: parsed_style.stroke_color,
        stroke_width: parsed_style.stroke_width,
        stmt_span,
        name_span,
        coords_span,
        style_span,
    })
}

fn find_point_colon(code: &str) -> Option<usize> {
    let mut in_sq = false;
    let mut in_dq = false;
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if !in_dq => in_sq = !in_sq,
            b'"' if !in_sq => in_dq = !in_dq,
            b':' if !in_sq && !in_dq => {
                // Skip `:::` class separator
                if bytes.get(i..i + 3) == Some(b":::") {
                    i += 3;
                    continue;
                }
                let rest = code[i + 1..].trim_start();
                if rest.starts_with('[') {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[derive(Default)]
struct StyleAttrs {
    radius: Option<f64>,
    color: Option<String>,
    stroke_color: Option<String>,
    stroke_width: Option<String>,
}

fn parse_style_attrs(attrs: &str) -> StyleAttrs {
    let mut out = StyleAttrs::default();
    for pair in attrs.split(',') {
        let Some((k, v)) = pair.split_once(':') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        if v.is_empty() {
            continue;
        }
        match k {
            "radius" => {
                if let Ok(r) = v.trim_end_matches("px").trim().parse::<f64>() {
                    if r.is_finite() && r > 0.0 {
                        out.radius = Some(r);
                    }
                }
            }
            "color" => out.color = Some(v.to_owned()),
            "stroke-color" => out.stroke_color = Some(v.to_owned()),
            "stroke-width" => out.stroke_width = Some(v.to_owned()),
            _ => {}
        }
    }
    out
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        t[1..t.len() - 1].replace("\\\"", "\"")
    } else {
        t.to_owned()
    }
}

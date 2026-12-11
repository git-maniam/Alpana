//! Minimal CST-based text edit planner for Quadrant Chart.

use super::model::{nk, Located, QuadrantChart};
use super::parser;
use super::serialize::{format_axis_label, format_point_line};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;

/// Plans minimal [`TextEdit`]s for `cmd` against `before` and `cst`.
pub(super) fn plan(
    before: &dyn DiagramModel,
    cst: &Cst,
    cmd: &ModelCommand,
) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<QuadrantChart>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let edits = plan_inner(m, &after, &cst.text, cmd)?;
    if edits.is_empty() {
        return None;
    }
    checked_plan(&cst.text, edits, &expected, canonical_of)
}

fn canonical_of(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(out) = parser::parse(&input) else {
        return None;
    };
    if out
        .diagnostics
        .iter()
        .any(|d| d.severity == alp_mermaid_common::Severity::Error)
    {
        return None;
    }
    out.model
        .map(|m| m.serialize(&SerializeStyle::default()))
}

fn plan_inner(
    m: &QuadrantChart,
    after: &QuadrantChart,
    src: &str,
    cmd: &ModelCommand,
) -> Option<Vec<TextEdit>> {
    let indent = detect_indent(m, src);

    match cmd {
        ModelCommand::AddElement { kind, .. } => match kind.0.as_str() {
            nk::POINT => {
                let pt = after.points.last()?;
                let line = format!("{indent}{}", format_point_line(pt));
                let pos = insert_point_pos(m, src);
                Some(vec![insert_line(src, pos, &line)])
            }
            nk::TITLE => {
                let t = after.title.as_ref()?;
                if let Some(old) = &m.title {
                    Some(vec![TextEdit {
                        range: old.text_span.clone(),
                        new_text: t.text.clone(),
                    }])
                } else {
                    let pos = line_end_after(src, m.header_span.end);
                    Some(vec![insert_line(src, pos, &format!("{indent}title {}", t.text))])
                }
            }
            nk::QUADRANT_LABEL => {
                for i in 0..4 {
                    if after.quadrants[i] != m.quadrants[i] {
                        let new_q = after.quadrants[i].as_ref()?;
                        if let Some(old_q) = &m.quadrants[i] {
                            return Some(vec![TextEdit {
                                range: old_q.text_span.clone(),
                                new_text: new_q.text.clone(),
                            }]);
                        }
                        let pos = insert_quadrant_pos(m, src);
                        let line = format!("{indent}quadrant-{} {}", i + 1, new_q.text);
                        return Some(vec![insert_line(src, pos, &line)]);
                    }
                }
                None
            }
            nk::AXIS_LABEL => {
                if after.x_axis != m.x_axis {
                    let ax = after.x_axis.as_ref()?;
                    if let Some(old_ax) = &m.x_axis {
                        let indent_line = line_indent(src, old_ax.stmt_span.start);
                        let line = format_axis_line(
                            &indent_line,
                            "x-axis",
                            &ax.first,
                            ax.second.as_deref(),
                        );
                        return Some(vec![TextEdit {
                            range: old_ax.stmt_span.clone(),
                            new_text: line,
                        }]);
                    }
                    let pos = insert_axis_pos(m, src);
                    let line = format_axis_line(&indent, "x-axis", &ax.first, ax.second.as_deref());
                    return Some(vec![insert_line(src, pos, &line)]);
                }
                if after.y_axis != m.y_axis {
                    let ay = after.y_axis.as_ref()?;
                    if let Some(old_ay) = &m.y_axis {
                        let indent_line = line_indent(src, old_ay.stmt_span.start);
                        let line = format_axis_line(
                            &indent_line,
                            "y-axis",
                            &ay.first,
                            ay.second.as_deref(),
                        );
                        return Some(vec![TextEdit {
                            range: old_ay.stmt_span.clone(),
                            new_text: line,
                        }]);
                    }
                    let pos = insert_axis_pos(m, src);
                    let line = format_axis_line(&indent, "y-axis", &ay.first, ay.second.as_deref());
                    return Some(vec![insert_line(src, pos, &line)]);
                }
                None
            }
            "grid" => {
                let mut lines = Vec::new();
                if m.x_axis.is_none() {
                    if let Some(ax) = &after.x_axis {
                        lines.push(format_axis_line(
                            &indent,
                            "x-axis",
                            &ax.first,
                            ax.second.as_deref(),
                        ));
                    }
                }
                if m.y_axis.is_none() {
                    if let Some(ay) = &after.y_axis {
                        lines.push(format_axis_line(
                            &indent,
                            "y-axis",
                            &ay.first,
                            ay.second.as_deref(),
                        ));
                    }
                }
                for (i, q) in after.quadrants.iter().enumerate() {
                    if m.quadrants[i].is_none() {
                        if let Some(ql) = q {
                            lines.push(format!("{indent}quadrant-{} {}", i + 1, ql.text));
                        }
                    }
                }
                if lines.is_empty() {
                    return None;
                }
                let pos = insert_quadrant_pos(m, src);
                Some(vec![insert_line(src, pos, &lines.join("\n"))])
            }
            _ => None,
        },

        ModelCommand::RemoveElements { ids, .. } => {
            let mut edits: Vec<TextEdit> = Vec::new();
            let mut delete_spans: Vec<Span> = Vec::new();

            if m.x_axis.is_some() && after.x_axis.is_some() && m.x_axis != after.x_axis {
                let old_ax = m.x_axis.as_ref()?;
                let new_ax = after.x_axis.as_ref()?;
                let lead = line_indent(src, old_ax.stmt_span.start);
                edits.push(TextEdit {
                    range: old_ax.stmt_span.clone(),
                    new_text: format_axis_line(&lead, "x-axis", &new_ax.first, new_ax.second.as_deref()),
                });
            }
            if m.y_axis.is_some() && after.y_axis.is_some() && m.y_axis != after.y_axis {
                let old_ay = m.y_axis.as_ref()?;
                let new_ay = after.y_axis.as_ref()?;
                let lead = line_indent(src, old_ay.stmt_span.start);
                edits.push(TextEdit {
                    range: old_ay.stmt_span.clone(),
                    new_text: format_axis_line(&lead, "y-axis", &new_ay.first, new_ay.second.as_deref()),
                });
            }

            for &id in ids {
                match m.locate(id) {
                    Some(Located::XFirst | Located::XSecond) if after.x_axis.is_some() => continue,
                    Some(Located::YFirst | Located::YSecond) if after.y_axis.is_some() => continue,
                    _ => {}
                }
                if let Some(span) = stmt_span_of(m, id) {
                    let full = full_line_span(src, &span);
                    if !delete_spans.contains(&full) {
                        delete_spans.push(full);
                    }
                }
            }
            delete_spans.sort_by_key(|s| s.start);
            let mut merged: Vec<Span> = Vec::new();
            for s in delete_spans {
                if let Some(last) = merged.last_mut() {
                    if s.start <= last.end {
                        last.end = last.end.max(s.end);
                        continue;
                    }
                }
                merged.push(s);
            }
            for range in merged {
                edits.push(TextEdit {
                    range,
                    new_text: String::new(),
                });
            }
            edits.sort_by_key(|e| e.range.start);
            Some(edits)
        }

        ModelCommand::SetProperty { ids, .. } if ids.len() == 1 => {
            rewrite_single_element(m, after, src, ids[0])
        }

        ModelCommand::Batch(cmds) => {
            let target_id = single_target_id(cmds)?;
            rewrite_single_element(m, after, src, target_id)
        }

        _ => None,
    }
}

fn single_target_id(cmds: &[ModelCommand]) -> Option<alp_core::ElementId> {
    let mut found = None;
    for c in cmds {
        match c {
            ModelCommand::SetProperty { ids, .. } if ids.len() == 1 => {
                if let Some(prev) = found {
                    if prev != ids[0] {
                        return None;
                    }
                } else {
                    found = Some(ids[0]);
                }
            }
            _ => return None,
        }
    }
    found
}

fn rewrite_single_element(
    m: &QuadrantChart,
    after: &QuadrantChart,
    src: &str,
    id: alp_core::ElementId,
) -> Option<Vec<TextEdit>> {
    match m.locate(id)? {
        Located::Title => {
            let old = m.title.as_ref()?;
            let new = after.title.as_ref()?;
            Some(vec![TextEdit {
                range: old.text_span.clone(),
                new_text: new.text.clone(),
            }])
        }
        Located::XFirst => {
            let old = m.x_axis.as_ref()?;
            let new = after.x_axis.as_ref()?;
            Some(vec![TextEdit {
                range: old.first_span.clone(),
                new_text: format_axis_label(&new.first),
            }])
        }
        Located::XSecond => {
            let old = m.x_axis.as_ref()?;
            let new = after.x_axis.as_ref()?;
            Some(vec![TextEdit {
                range: old.second_span.clone()?,
                new_text: format_axis_label(new.second.as_deref()?),
            }])
        }
        Located::YFirst => {
            let old = m.y_axis.as_ref()?;
            let new = after.y_axis.as_ref()?;
            Some(vec![TextEdit {
                range: old.first_span.clone(),
                new_text: format_axis_label(&new.first),
            }])
        }
        Located::YSecond => {
            let old = m.y_axis.as_ref()?;
            let new = after.y_axis.as_ref()?;
            Some(vec![TextEdit {
                range: old.second_span.clone()?,
                new_text: format_axis_label(new.second.as_deref()?),
            }])
        }
        Located::Quadrant(i) => {
            let old = m.quadrants[i].as_ref()?;
            let new = after.quadrants[i].as_ref()?;
            Some(vec![TextEdit {
                range: old.text_span.clone(),
                new_text: new.text.clone(),
            }])
        }
        Located::Point(idx) => {
            let old_pt = &m.points[idx];
            let new_pt = &after.points[idx];
            let lead = line_indent(src, old_pt.stmt_span.start);
            let new_text = format!("{lead}{}", format_point_line(new_pt));
            Some(vec![TextEdit {
                range: old_pt.stmt_span.clone(),
                new_text,
            }])
        }
    }
}

fn stmt_span_of(m: &QuadrantChart, id: alp_core::ElementId) -> Option<Span> {
    match m.locate(id)? {
        Located::Title => m.title.as_ref().map(|t| t.stmt_span.clone()),
        Located::XFirst | Located::XSecond => m.x_axis.as_ref().map(|a| a.stmt_span.clone()),
        Located::YFirst | Located::YSecond => m.y_axis.as_ref().map(|a| a.stmt_span.clone()),
        Located::Quadrant(i) => m.quadrants[i].as_ref().map(|q| q.stmt_span.clone()),
        Located::Point(idx) => Some(m.points[idx].stmt_span.clone()),
    }
}

fn full_line_span(src: &str, span: &Span) -> Span {
    let start = src[..span.start].rfind('\n').map_or(0, |i| i + 1);
    let end = src[span.end..]
        .find('\n')
        .map_or(src.len(), |rel| span.end + rel + 1);
    start..end
}

fn line_indent(src: &str, pos: usize) -> String {
    let line_start = src[..pos].rfind('\n').map_or(0, |i| i + 1);
    let ws_end = src[line_start..]
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    src[line_start..line_start + ws_end].to_owned()
}

fn detect_indent(m: &QuadrantChart, src: &str) -> String {
    if let Some(p) = m.points.first() {
        let ind = line_indent(src, p.stmt_span.start);
        if !ind.is_empty() {
            return ind;
        }
    }
    for q in m.quadrants.iter().flatten() {
        let ind = line_indent(src, q.stmt_span.start);
        if !ind.is_empty() {
            return ind;
        }
    }
    if let Some(ax) = &m.x_axis {
        let ind = line_indent(src, ax.stmt_span.start);
        if !ind.is_empty() {
            return ind;
        }
    }
    "    ".to_owned()
}

fn line_end_after(src: &str, pos: usize) -> usize {
    src[pos..]
        .find('\n')
        .map_or(src.len(), |rel| pos + rel + 1)
}

fn insert_axis_pos(m: &QuadrantChart, src: &str) -> usize {
    let anchor = m
        .y_axis
        .as_ref()
        .map(|a| a.stmt_span.end)
        .or_else(|| m.x_axis.as_ref().map(|a| a.stmt_span.end))
        .or_else(|| m.title.as_ref().map(|t| t.stmt_span.end))
        .unwrap_or(m.header_span.end);
    line_end_after(src, anchor)
}

fn insert_quadrant_pos(m: &QuadrantChart, src: &str) -> usize {
    let anchor = m
        .quadrants
        .iter()
        .flatten()
        .map(|q| q.stmt_span.end)
        .max()
        .or_else(|| m.y_axis.as_ref().map(|a| a.stmt_span.end))
        .or_else(|| m.x_axis.as_ref().map(|a| a.stmt_span.end))
        .or_else(|| m.title.as_ref().map(|t| t.stmt_span.end))
        .unwrap_or(m.header_span.end);
    line_end_after(src, anchor)
}

fn insert_point_pos(m: &QuadrantChart, src: &str) -> usize {
    let anchor = m
        .points
        .last()
        .map(|p| p.stmt_span.end)
        .or_else(|| m.quadrants.iter().flatten().map(|q| q.stmt_span.end).max())
        .or_else(|| m.y_axis.as_ref().map(|a| a.stmt_span.end))
        .or_else(|| m.x_axis.as_ref().map(|a| a.stmt_span.end))
        .or_else(|| m.title.as_ref().map(|t| t.stmt_span.end))
        .unwrap_or(m.header_span.end);
    line_end_after(src, anchor)
}

fn insert_line(src: &str, pos: usize, line: &str) -> TextEdit {
    let needs_leading_nl = pos > 0 && !src[..pos].ends_with('\n');
    let new_text = if needs_leading_nl {
        format!("\n{line}\n")
    } else {
        format!("{line}\n")
    };
    TextEdit {
        range: pos..pos,
        new_text,
    }
}

fn format_axis_line(indent: &str, kw: &str, first: &str, second: Option<&str>) -> String {
    if let Some(sec) = second {
        format!(
            "{indent}{kw} {} --> {}",
            format_axis_label(first),
            format_axis_label(sec)
        )
    } else {
        format!("{indent}{kw} {}", format_axis_label(first))
    }
}

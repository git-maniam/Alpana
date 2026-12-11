//! Planning of moves: a task to another place or section, a section to another position. The
//! moved lines are cut and written again at the target, a task re-indented to its new section.
//! Only the cut lines and the insertion point change; every other line stays as written.
//!
//! The drag that changes the order and the score at once passes the score edit as `inner`: the
//! edits that lie inside the moved line are applied to the text that is moved.

use super::model::Loc;
use super::plan::Cx;
use alp_core::model::ModelCommand;
use alp_core::ElementId;
use alp_mermaid_common::diag::{Span, TextEdit};

/// The edits for a `Reorder` or a single-task `Reparent`, and the source span of the moved
/// line when `inner` edits were folded into it; `None` for anything else.
pub(super) fn moves(
    cx: &Cx<'_>,
    cmd: &ModelCommand,
    inner: &[TextEdit],
) -> Option<(Vec<TextEdit>, Option<Span>)> {
    let id = match cmd {
        ModelCommand::Reorder { id, .. } => *id,
        ModelCommand::Reparent { ids, .. } if ids.len() == 1 => ids[0],
        _ => return None,
    };
    match (cx.m.locate(id)?, cx.after.locate(id)?) {
        (Loc::Section(from), Loc::Section(to)) => Some((move_section(cx, id, from, to)?, None)),
        (
            Loc::Lead(_) | Loc::Task(..),
            Loc::Lead(_) | Loc::Task(..),
        ) => move_task(cx, id, inner),
        _ => None,
    }
}

fn cut_text(cx: &Cx<'_>, start: usize, end: usize) -> String {
    let mut s = cx.text.get(start..end).unwrap_or("").to_owned();
    if !s.ends_with('\n') {
        s.push_str(cx.eol);
    }
    s
}

/// `text[start..end]` with `edits` (whose ranges lie inside it) applied.
fn cut_with(cx: &Cx<'_>, start: usize, end: usize, edits: &[TextEdit]) -> Option<String> {
    let mut inside: Vec<&TextEdit> = edits
        .iter()
        .filter(|e| e.range.start >= start && e.range.end <= end)
        .collect();
    inside.sort_by_key(|e| (e.range.start, e.range.end));
    let mut out = String::new();
    let mut at = start;
    for e in inside {
        if e.range.start < at {
            return None;
        }
        out.push_str(cx.text.get(at..e.range.start)?);
        out.push_str(&e.new_text);
        at = e.range.end;
    }
    out.push_str(cx.text.get(at..end)?);
    if !out.ends_with('\n') {
        out.push_str(cx.eol);
    }
    Some(out)
}

/// Write `moved` before the line that starts at `at`, or (`after_line`) after the line that ends
/// there.
fn place(cx: &Cx<'_>, at: usize, after_line: bool, moved: String) -> TextEdit {
    if after_line && !cx.ends_with_newline(at) && at > 0 {
        return TextEdit {
            range: at..at,
            new_text: format!("{}{}", cx.eol, moved.trim_end_matches(['\r', '\n'])),
        };
    }
    TextEdit {
        range: at..at,
        new_text: moved,
    }
}

fn move_section(cx: &Cx<'_>, id: ElementId, from: usize, to: usize) -> Option<Vec<TextEdit>> {
    if from == to {
        return Some(Vec::new());
    }
    let block = cx.m.block_span(from)?;
    let moved = cut_text(cx, block.start, block.end);
    // The section after the moved one in the new order, or the end.
    let next = cx.after.sections.get(to + 1).map(|s| s.eid);
    let insert = match next.and_then(|e| cx.m.locate(e)) {
        Some(Loc::Section(si)) => {
            let at = cx.m.sections.get(si)?.spans.full.start;
            place(cx, at, false, moved)
        }
        _ => {
            let last = cx
                .m
                .sections
                .iter()
                .enumerate()
                .rev()
                .find(|(_, s)| s.eid != id)?
                .0;
            place(cx, cx.m.block_span(last)?.end, true, moved)
        }
    };
    Some(vec![cx.delete_span(&block), insert])
}

fn move_task(
    cx: &Cx<'_>,
    id: ElementId,
    inner: &[TextEdit],
) -> Option<(Vec<TextEdit>, Option<Span>)> {
    let node = cx.m.task(id)?;
    let from = (cx.m.group_of(id)?, cx.m.group_tasks(cx.m.group_of(id)?).iter().position(|t| t.eid == id)?);
    let dest_group = cx.after.group_of(id)?;
    let dest_idx = cx
        .after
        .group_tasks(dest_group)
        .iter()
        .position(|t| t.eid == id)?;
    if from == (dest_group, dest_idx) {
        return Some((Vec::new(), None));
    }
    let body_start = node.spans.full.start + node.spans.indent.len();
    let indent = cx.task_indent(dest_group, Some(id));
    let body = cut_with(cx, body_start, node.spans.full.end, inner)?;
    let moved = format!("{indent}{body}");
    let next = cx
        .after
        .group_tasks(dest_group)
        .get(dest_idx + 1)
        .map(|t| t.eid);
    let insert = match next.and_then(|e| cx.m.task(e)) {
        Some(t) => place(cx, t.spans.full.start, false, moved),
        None => {
            let (at, after_line) = cx.group_end(dest_group, Some(id));
            place(cx, at, after_line, moved)
        }
    };
    Some((
        vec![cx.delete_span(&node.spans.full), insert],
        Some(node.spans.full.clone()),
    ))
}

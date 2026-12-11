//! Planning of moves: a card to another place or column, a column to another position. The
//! moved lines are cut and written again at the target, a card re-indented to its new column.
//! Only the cut lines and the insertion point change; every other line stays as written.

use super::model::Loc;
use super::plan::Cx;
use alp_core::model::ModelCommand;
use alp_core::ElementId;
use alp_mermaid_common::diag::TextEdit;

/// The edits for a `Reorder` or a single-card `Reparent`; `None` for anything else.
pub(super) fn moves(cx: &Cx<'_>, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let id = match cmd {
        ModelCommand::Reorder { id, .. } => *id,
        ModelCommand::Reparent { ids, .. } if ids.len() == 1 => ids[0],
        _ => return None,
    };
    match (cx.m.locate(id)?, cx.after.locate(id)?) {
        (Loc::Column(from), Loc::Column(to)) => move_column(cx, id, from, to),
        (Loc::Task(fc, ft), Loc::Task(tc, tt)) => move_task(cx, id, (fc, ft), (tc, tt)),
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

fn move_column(cx: &Cx<'_>, id: ElementId, from: usize, to: usize) -> Option<Vec<TextEdit>> {
    if from == to {
        return Some(Vec::new());
    }
    let block = cx.m.block_span(from)?;
    let moved = cut_text(cx, block.start, block.end);
    // The column after the moved one in the new order, or the end.
    let next = cx.after.columns.get(to + 1).map(|c| c.node.eid);
    let insert = match next.and_then(|e| cx.m.locate(e)) {
        Some(Loc::Column(ci)) => {
            let at = cx.m.columns.get(ci)?.node.spans.full.start;
            TextEdit {
                range: at..at,
                new_text: moved,
            }
        }
        _ => {
            let last = cx
                .m
                .columns
                .iter()
                .enumerate()
                .rev()
                .find(|(_, c)| c.node.eid != id)?
                .0;
            let end = cx.m.block_span(last)?.end;
            let text = if cx.ends_with_newline(end) {
                moved
            } else {
                format!("{}{}", cx.eol, moved.trim_end_matches(['\r', '\n']))
            };
            TextEdit {
                range: end..end,
                new_text: text,
            }
        }
    };
    Some(vec![cx.delete_span(&block), insert])
}

fn move_task(
    cx: &Cx<'_>,
    id: ElementId,
    from: (usize, usize),
    to: (usize, usize),
) -> Option<Vec<TextEdit>> {
    if from == to {
        return Some(Vec::new());
    }
    let node = cx.m.columns.get(from.0)?.tasks.get(from.1)?;
    let indent_len = node.spans.indent.len();
    let body_start = node.spans.full.start + indent_len;
    let indent = cx.task_indent(to.0, Some(id));
    let moved = format!(
        "{indent}{}",
        cut_text(cx, body_start, node.spans.full.end)
    );
    let dest = cx.m.columns.get(to.0)?;
    let next = cx
        .after
        .columns
        .get(to.0)?
        .tasks
        .get(to.1 + 1)
        .map(|t| t.eid);
    let insert = match next.and_then(|e| cx.m.locate(e)) {
        Some(Loc::Task(c, t)) => {
            let at = cx.m.columns.get(c)?.tasks.get(t)?.spans.full.start;
            TextEdit {
                range: at..at,
                new_text: moved,
            }
        }
        _ => {
            let end = dest
                .tasks
                .iter()
                .rev()
                .find(|t| t.eid != id)
                .map_or(dest.node.spans.full.end, |t| t.spans.full.end);
            let text = if cx.ends_with_newline(end) {
                moved
            } else {
                format!("{}{}", cx.eol, moved.trim_end_matches(['\r', '\n']))
            };
            TextEdit {
                range: end..end,
                new_text: text,
            }
        }
    };
    Some(vec![cx.delete_span(&node.spans.full), insert])
}

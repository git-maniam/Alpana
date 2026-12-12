//! Drag-and-drop for indented trees: where a dropped row goes.

use super::{Entry, Grammar, LineModel};
use alp_core::model::ModelCommand;
use alp_core::ElementId;
use kurbo::{Point, Rect};
use std::collections::HashMap;

/// The command for dropping element `id` with its centre at `at`: into the row under the point
/// when `accepts` says that row can hold children, otherwise in front of it (taking its
/// depth). `None` when nothing would change or nothing is under the point.
pub fn drop_command<G: Grammar>(
    doc: &LineModel<G>,
    rects: &HashMap<ElementId, Rect>,
    id: ElementId,
    at: Point,
    accepts: impl Fn(&Entry<G::Item>) -> bool,
) -> Option<ModelCommand> {
    let i = doc.index_of(id)?;
    let own_end = doc.subtree_end(i);
    // The innermost row under the point: nested containers also contain the point.
    let (ti, target) = doc
        .entries
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(j, e)| {
            e.id != id
                && !(*j >= i && *j < own_end)
                && rects.get(&e.id).is_some_and(|r| r.contains(at))
        })
        .min_by(|a, b| {
            let area = |e: &Entry<G::Item>| rects.get(&e.id).map_or(f64::MAX, Rect::area);
            area(a.1).total_cmp(&area(b.1))
        })?;
    if accepts(target) {
        let parent_now = doc.parent_of(i).map(|k| doc.entries[k].id);
        if parent_now == Some(target.id) {
            return None;
        }
        return Some(ModelCommand::Reparent {
            ids: vec![id],
            parent: Some(target.id),
        });
    }
    // Already directly in front of the target at the same depth: nothing to do.
    if own_end == ti && doc.entries[i].depth == target.depth {
        return None;
    }
    Some(ModelCommand::Reorder {
        id,
        before: Some(target.id),
    })
}

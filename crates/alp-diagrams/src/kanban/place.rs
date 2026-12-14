//! Canvas gestures for Kanban: where a dragged card or column lands (`placement_command`), where
//! a palette drop or connector release lands (`slot_command`), the drop indicator, and how each
//! element may be dragged.
//!
//! A card moves freely; a column only sideways; nothing resizes. The target column is the one
//! under the pointer (nearest when between columns); the position within it is read from the
//! card rectangles of the geometry the user saw.

use super::layout::{add_slot, header_height, CARD_GAP, GAP, HEADER_MIN, INSET};
use super::model::{Board, Loc};
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, ResizeEdges};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// How `id` may be dragged and resized.
pub fn behaviour(b: &Board, id: ElementId) -> ElementBehaviour {
    match b.locate(id) {
        Some(Loc::Column(_)) => ElementBehaviour {
            drag: DragAxis::Horizontal,
            resize: ResizeEdges::NONE,
        },
        Some(Loc::Task(..)) => ElementBehaviour {
            drag: DragAxis::Free,
            resize: ResizeEdges::NONE,
        },
        None => ElementBehaviour::NODE,
    }
}

/// The columns that have a rectangle, as (column index, rectangle).
fn column_rects(b: &Board, g: &Geometry) -> Vec<(usize, Rect)> {
    b.columns
        .iter()
        .enumerate()
        .filter_map(|(i, c)| g.rects.get(&c.node.eid).map(|r| (i, *r)))
        .collect()
}

/// The column under `x`, or the nearest one.
fn pick_column(cols: &[(usize, Rect)], x: f64) -> Option<usize> {
    if let Some((i, _)) = cols
        .iter()
        .find(|(_, r)| x >= r.x0 - GAP / 2.0 && x < r.x1 + GAP / 2.0)
    {
        return Some(*i);
    }
    cols.iter()
        .min_by(|a, b| {
            let da = (a.1.center().x - x).abs();
            let db = (b.1.center().x - x).abs();
            da.total_cmp(&db)
        })
        .map(|(i, _)| *i)
}

/// In column `ci`, the cards (not in `skip`) that have a rectangle, in order.
fn others(b: &Board, g: &Geometry, ci: usize, skip: &[ElementId]) -> Vec<(ElementId, Rect)> {
    b.columns.get(ci).map_or_else(Vec::new, |c| {
        c.tasks
            .iter()
            .filter(|t| !skip.contains(&t.eid))
            .filter_map(|t| g.rects.get(&t.eid).map(|r| (t.eid, *r)))
            .collect()
    })
}

/// The first card of `list` whose centre is below `y`.
fn before_y(list: &[(ElementId, Rect)], y: f64) -> Option<ElementId> {
    list.iter().find(|(_, r)| r.center().y > y).map(|(e, _)| *e)
}

/// The command for a drag that ended with `moved`; `None` when nothing changes.
pub fn placement(b: &Board, g: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    if let Some((id, rect)) = moved
        .iter()
        .find(|(id, _)| matches!(b.locate(*id), Some(Loc::Column(_))))
    {
        return move_column(b, g, *id, *rect);
    }
    let cols = column_rects(b, g);
    let mut tasks: Vec<(ElementId, Rect)> = moved
        .iter()
        .filter(|(id, _)| matches!(b.locate(*id), Some(Loc::Task(..))))
        .copied()
        .collect();
    tasks.sort_by(|a, c| a.1.center().y.total_cmp(&c.1.center().y));
    let skip: Vec<ElementId> = tasks.iter().map(|(i, _)| *i).collect();
    let mut cmds = Vec::new();
    for (id, rect) in &tasks {
        let own = b.column_of(*id)?;
        let ci = pick_column(&cols, rect.center().x)?;
        let list = others(b, g, ci, &skip);
        let before = before_y(&list, rect.center().y);
        if ci == own {
            let Some(Loc::Task(_, ti)) = b.locate(*id) else {
                continue;
            };
            let next = b.columns[ci].tasks[ti + 1..]
                .iter()
                .find(|t| !skip.contains(&t.eid))
                .map(|t| t.eid);
            if next == before {
                continue;
            }
            cmds.push(ModelCommand::Reorder { id: *id, before });
        } else if before.is_some() {
            cmds.push(ModelCommand::Reorder { id: *id, before });
        } else {
            cmds.push(ModelCommand::Reparent {
                ids: vec![*id],
                parent: Some(b.columns[ci].node.eid),
            });
        }
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

fn move_column(b: &Board, g: &Geometry, id: ElementId, rect: Rect) -> Option<ModelCommand> {
    let ci = b.column_of(id)?;
    let before = column_before(b, g, Some(id), rect.center().x);
    let next = b.columns.get(ci + 1).map(|c| c.node.eid);
    (before != next).then_some(ModelCommand::Reorder { id, before })
}

/// The column (other than `skip`) a column dropped at `x` goes before; `None` for the end.
fn column_before(b: &Board, g: &Geometry, skip: Option<ElementId>, x: f64) -> Option<ElementId> {
    b.columns
        .iter()
        .filter(|c| Some(c.node.eid) != skip)
        .find(|c| g.rects.get(&c.node.eid).is_some_and(|r| r.center().x > x))
        .map(|c| c.node.eid)
}

/// Rewrite an add command made at `at` so it carries the slot: the column and the index.
pub fn slot(b: &Board, g: &Geometry, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    let ModelCommand::AddElement {
        kind,
        id_hint,
        props,
        parent,
    } = cmd
    else {
        return None;
    };
    let mut props = props.clone();
    props.retain(|(k, _)| k != "index");
    let cols = column_rects(b, g);
    match kind.0.as_str() {
        "column" => {
            let index = b
                .columns
                .iter()
                .filter(|c| g.rects.get(&c.node.eid).is_some_and(|r| r.center().x < at.x))
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            Some(ModelCommand::AddElement {
                kind: ElementKind::new("column"),
                id_hint: id_hint.clone(),
                props,
                parent: None,
            })
        }
        "task" => {
            let ci = match parent.and_then(|p| b.locate(p)) {
                Some(Loc::Column(c)) => Some(c),
                _ => pick_column(&cols, at.x),
            };
            // Without a column the command is left as it is and `apply` refuses it.
            let Some(ci) = ci else { return Some(cmd.clone()) };
            let index = others(b, g, ci, &[])
                .iter()
                .filter(|(_, r)| r.center().y < at.y)
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props,
                parent: Some(b.columns[ci].node.eid),
            })
        }
        _ => None,
    }
}

/// The palette item the "+ Add task" slot at `at` stands for. The slot sits below the last card
/// of each column; an empty column's slot sits under a header whose height is estimated (the
/// geometry does not keep it), which is close enough for a click target.
pub fn slot_button(b: &Board, g: &Geometry, at: Point) -> Option<&'static str> {
    let head = header_height(b, &alp_render::text::ApproxMeasurer);
    b.columns.iter().find_map(|c| {
        let col = *g.rects.get(&c.node.eid)?;
        let bottom = c.tasks.last().and_then(|t| g.rects.get(&t.eid)).map(|r| r.y1);
        add_slot(col, bottom, col.y0 + head)
            .contains(at)
            .then_some("task:plain")
    })
}

/// The line where `moving` (or a new card) would land if released at `at`.
pub fn indicator(
    b: &Board,
    g: &Geometry,
    moving: Option<ElementId>,
    at: Point,
) -> Option<(Point, Point)> {
    let cols = column_rects(b, g);
    if let Some(id) = moving.filter(|m| matches!(b.locate(*m), Some(Loc::Column(_)))) {
        let before = column_before(b, g, Some(id), at.x);
        let x = match before.and_then(|e| g.rects.get(&e)) {
            Some(r) => r.x0 - GAP / 2.0,
            None => b
                .columns
                .iter()
                .rev()
                .filter(|c| c.node.eid != id)
                .find_map(|c| g.rects.get(&c.node.eid))
                .map(|r| r.x1 + GAP / 2.0)?,
        };
        let h = cols.first().map(|(_, r)| r.y1)?;
        return Some((Point::new(x, 0.0), Point::new(x, h)));
    }
    let ci = pick_column(&cols, at.x)?;
    let col = cols.iter().find(|(i, _)| *i == ci)?.1;
    let skip: Vec<ElementId> = moving.into_iter().collect();
    let list = others(b, g, ci, &skip);
    let y = match before_y(&list, at.y).and_then(|e| g.rects.get(&e)) {
        Some(r) => r.y0 - CARD_GAP / 2.0,
        None => list
            .last()
            .map_or(col.y0 + HEADER_MIN + CARD_GAP / 2.0, |(_, r)| r.y1 + CARD_GAP / 2.0),
    };
    Some((
        Point::new(col.x0 + INSET, y),
        Point::new(col.x1 - INSET, y),
    ))
}

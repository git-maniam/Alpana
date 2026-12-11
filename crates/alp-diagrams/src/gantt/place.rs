//! Canvas gestures of the Gantt kind: what a drop, a drag or a resize stands for.
//!
//! - `element_behaviour`: bars move freely (horizontal = start, vertical = reorder) and resize on
//!   the east edge only (milestones and markers do not resize, markers move horizontally),
//!   sections move vertically, rule chips are fixed.
//! - `slot_command`: a palette drop becomes the same `AddElement` with `before`/`start` slot props.
//! - `placement_command`: a finished drag becomes `SetProperty drag_start` / `drag_end` (the
//!   model refuses them with a reason when the start is `after X`), `Reorder` or `Reparent`.
//! - `slot_indicator`: the horizontal line where the item would land.

use super::layout::{Layout, PLOT_W};
use super::model::{Gantt, Item};
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, ResizeEdges};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// Where a new or moved item lands between the rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// The task or section it goes in front of; `None` is the end of the diagram.
    pub before: Option<ElementId>,
    /// An empty section that receives it.
    pub parent: Option<ElementId>,
    /// Y of the insertion line.
    pub y: f64,
}

/// How the canvas treats element `id`.
pub fn behaviour(g: &Gantt, id: ElementId) -> ElementBehaviour {
    let Some(i) = g.index_of(id) else { return ElementBehaviour::NODE };
    match &g.items[i] {
        Item::Task(t) if t.has_tag("vert") => ElementBehaviour { drag: DragAxis::Horizontal, resize: ResizeEdges::NONE },
        Item::Task(t) if t.has_tag("milestone") => ElementBehaviour { drag: DragAxis::Free, resize: ResizeEdges::NONE },
        Item::Task(_) => ElementBehaviour { drag: DragAxis::Free, resize: ResizeEdges::E },
        Item::Section(_) => ElementBehaviour { drag: DragAxis::Vertical, resize: ResizeEdges::NONE },
        _ => ElementBehaviour { drag: DragAxis::Locked, resize: ResizeEdges::NONE },
    }
}

fn eid_at(g: &Gantt, item: usize) -> Option<ElementId> {
    g.items.get(item).and_then(Gantt::eid_of)
}

/// The slot between rows nearest to `y` for a new item.
pub fn slot_at(g: &Gantt, lay: &Layout, y: f64) -> Slot {
    let n = lay.rows.len();
    let f = (y - lay.top) / lay.gap;
    let i = if f.is_finite() { (f.round().max(0.0) as usize).min(n) } else { n };
    boundary(g, lay, i, y)
}

/// The slot at row boundary `i`; `y` decides between the end of the section above and the top of
/// the section below.
fn boundary(g: &Gantt, lay: &Layout, i: usize, y: f64) -> Slot {
    let line = lay.row_y(i);
    let Some(row) = lay.rows.get(i) else { return Slot { before: None, parent: None, y: line } };
    match row.task {
        None => Slot { before: None, parent: row.section.and_then(|s| eid_at(g, s)), y: line },
        Some(t) => {
            let first = row.section.is_some() && (i == 0 || lay.rows[i - 1].section != row.section);
            if first && y < line {
                Slot { before: row.section.and_then(|s| eid_at(g, s)), parent: None, y: line }
            } else {
                Slot { before: eid_at(g, t), parent: None, y: line }
            }
        }
    }
}

/// The boundary in front of the section nearest to `y`, ignoring section `moving`.
fn section_slot(g: &Gantt, lay: &Layout, y: f64, moving: Option<usize>) -> Slot {
    let mut best: Option<Slot> = None;
    let mut best_d = f64::MAX;
    let starts = g.items.iter().enumerate().filter_map(|(i, it)| match it {
        Item::Section(_) if Some(i) != moving => lay.section_rows.get(&i).map(|(a, _)| (*a, eid_at(g, i))),
        _ => None,
    });
    for (row, before) in starts.chain(std::iter::once((lay.rows.len(), None))) {
        let ly = lay.row_y(row);
        if (ly - y).abs() < best_d {
            best_d = (ly - y).abs();
            best = Some(Slot { before, parent: None, y: ly });
        }
    }
    best.unwrap_or(Slot { before: None, parent: None, y })
}

/// Rewrite a palette drop or connector release at `at` into the slot under it.
pub fn slot_command(g: &Gantt, lay: &Layout, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    let ModelCommand::AddElement { kind, id_hint, props, parent } = cmd else { return None };
    let mut props = props.clone();
    let mut parent = *parent;
    match kind.0.as_str() {
        "task" => {
            let slot = slot_at(g, lay, at.y);
            props.retain(|(k, _)| k != "before" && k != "start");
            if let Some(b) = slot.before {
                props.push(("before".to_owned(), PropValue::Int(b.0 as i64)));
            }
            parent = parent.or(slot.parent);
            if let Some(t) = lay.t_at(at.x).map(|t| super::layout::snap(t, super::layout::granularity(&g.date_format()))) {
                if let Some(text) = super::layout::date_text(g, t) {
                    props.push(("start".to_owned(), PropValue::Str(text)));
                }
            }
        }
        "section" => {
            let slot = section_slot(g, lay, at.y, None);
            props.retain(|(k, _)| k != "before");
            if let Some(b) = slot.before {
                props.push(("before".to_owned(), PropValue::Int(b.0 as i64)));
            }
        }
        _ => return None,
    }
    Some(ModelCommand::AddElement { kind: ElementKind(kind.0.clone()), id_hint: id_hint.clone(), props, parent })
}

/// The insertion line for `moving` (or a new item) released at `at`.
pub fn slot_indicator(g: &Gantt, lay: &Layout, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
    let is_section = moving.and_then(|m| g.index_of(m)).is_some_and(|i| matches!(g.items[i], Item::Section(_)));
    let y = if is_section {
        section_slot(g, lay, at.y, moving.and_then(|m| g.index_of(m))).y
    } else {
        slot_at(g, lay, at.y).y
    };
    Some((Point::new(0.0, y), Point::new(lay.width, y)))
}

/// The item after `i` that a `Reorder` can name (a task or a section).
fn next_sibling(g: &Gantt, i: usize, within: std::ops::Range<usize>) -> Option<ElementId> {
    g.items[i + 1..within.end.min(g.items.len())]
        .iter()
        .find(|it| matches!(it, Item::Task(_) | Item::Section(_)))
        .and_then(Gantt::eid_of)
}

/// The model change a finished drag or resize of `moved` stands for.
pub fn placement(g: &Gantt, lay: &Layout, geometry: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    let (id, new) = moved.iter().copied().find(|(id, _)| g.index_of(*id).is_some())?;
    let old = *geometry.rects.get(&id)?;
    let i = g.index_of(id)?;
    match &g.items[i] {
        Item::Task(t) => {
            let (dx0, dx1, dy) = (new.x0 - old.x0, new.x1 - old.x1, new.y0 - old.y0);
            let vert = t.has_tag("vert");
            if (dx1 - dx0).abs() > 1.5 && dx0.abs() <= 1.5 {
                return Some(drag_prop(id, "drag_end", lay, dx1));
            }
            if dx0.abs() > 1.0 && (dx0.abs() >= dy.abs() || vert) {
                return Some(drag_prop(id, "drag_start", lay, dx0));
            }
            if vert || dy.abs() <= 1.0 {
                return None;
            }
            move_task(g, lay, i, id, new)
        }
        Item::Section(_) => {
            let slot = section_slot(g, lay, new.y0, Some(i));
            let block = g.section_block(i);
            let next = g.items.get(block.end).and_then(|it| matches!(it, Item::Section(_)).then(|| Gantt::eid_of(it)).flatten());
            if slot.before == next {
                return None;
            }
            Some(ModelCommand::Reorder { id, before: slot.before })
        }
        _ => None,
    }
}

/// A `SetProperty` whose value is the time shift (signed milliseconds, as text) that `dx`
/// pixels stand for; the model turns it into a new start or end (or refuses with a reason).
fn drag_prop(id: ElementId, key: &str, lay: &Layout, dx: f64) -> ModelCommand {
    let span = lay.domain.map_or(0.0, |(lo, hi)| (hi - lo) as f64);
    let dt = (dx / PLOT_W * span).round() as i64;
    ModelCommand::SetProperty { ids: vec![id], key: key.to_owned(), value: PropValue::Str(dt.to_string()) }
}

fn move_task(g: &Gantt, lay: &Layout, item: usize, id: ElementId, new: Rect) -> Option<ModelCommand> {
    let n = lay.rows.len();
    let cur = lay.task_row.get(&item).copied()?;
    let tr = ((new.y0 - lay.top) / lay.gap).round().max(0.0) as usize;
    let tr = tr.min(n);
    if tr >= n {
        return reorder_unless_noop(g, item, id, None);
    }
    let row = lay.rows[tr];
    let my_section = g.section_of(item);
    if row.task.is_none() {
        let sec = row.section.and_then(|s| eid_at(g, s))?;
        return Some(ModelCommand::Reparent { ids: vec![id], parent: Some(sec) });
    }
    let slot = if row.section != my_section || tr <= cur {
        Slot { before: row.task.and_then(|t| eid_at(g, t)), parent: None, y: 0.0 }
    } else {
        boundary(g, lay, tr + 1, f64::MIN)
    };
    match slot.parent {
        Some(p) => Some(ModelCommand::Reparent { ids: vec![id], parent: Some(p) }),
        None => reorder_unless_noop(g, item, id, slot.before),
    }
}

fn reorder_unless_noop(g: &Gantt, item: usize, id: ElementId, before: Option<ElementId>) -> Option<ModelCommand> {
    let end = g.items.len();
    let next = next_sibling(g, item, 0..end);
    if before == Some(id) || before == next {
        return None;
    }
    Some(ModelCommand::Reorder { id, before })
}

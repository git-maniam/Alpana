//! What the canvas gestures mean for a ZenUML diagram: where a drop lands (`slot_command`), what
//! a finished drag changes (`placement_command`), which way an element may be dragged
//! (`element_behaviour`) and the insertion bar (`slot_indicator`).
//!
//! Positions are read from the geometry the user saw. A row is one statement that takes
//! vertical room; the gap before a row is where a new statement goes. A gap inside the block of
//! a message is inside that message's block, so a message drawn there is nested in it.

use super::model::{ItemKind, Zenuml};
use super::model_impl::kinds;
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, ResizeEdges};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// A statement that takes a row.
#[derive(Debug, Clone, Copy)]
struct Row {
    /// Item index.
    item: usize,
    /// Top edge.
    top: f64,
    /// Middle (what a drop point is compared with).
    mid: f64,
}

/// The rows in source order. The `}` of a block is a row at the bottom of its contents.
fn rows(m: &Zenuml, g: &Geometry) -> Vec<Row> {
    let mut out = Vec::new();
    let mut open: Vec<Option<Rect>> = Vec::new();
    let mut bottom = 0.0f64;
    for (i, it) in m.items.iter().enumerate() {
        let r = g.rects.get(&it.eid).copied();
        if let Some(r) = r {
            bottom = bottom.max(r.y1);
        }
        match &it.kind {
            ItemKind::Close => match open.pop() {
                Some(Some(r)) => out.push(Row { item: i, top: r.y1 - 8.0, mid: r.y1 - 6.0 }),
                Some(None) => out.push(Row { item: i, top: bottom, mid: bottom + 4.0 }),
                None => {}
            },
            ItemKind::Branch(_) => {
                if let Some(r) = r {
                    out.push(Row { item: i, top: r.y0, mid: r.y0 + 13.0 });
                }
            }
            _ if it.is_element() => {
                if let Some(r) = r {
                    let fragment = matches!(it.kind, ItemKind::Open(_));
                    let mid = if fragment { r.y0 + 14.0 } else { (r.y0 + r.y1) / 2.0 };
                    out.push(Row { item: i, top: r.y0, mid });
                    if it.opens() {
                        open.push(if fragment { Some(r) } else { None });
                    }
                } else if it.opens() {
                    open.push(None);
                }
            }
            _ => {}
        }
    }
    out
}

/// The item index a statement dropped at height `y` goes before. Rows of the items in `skip`
/// (a block that is being moved) do not count. Never inside the participant head.
fn gap_at(m: &Zenuml, g: &Geometry, y: f64, skip: Option<std::ops::RangeInclusive<usize>>) -> usize {
    let mut idx = m.items.len();
    for r in rows(m, g) {
        if skip.as_ref().is_some_and(|s| s.contains(&r.item)) {
            continue;
        }
        if r.mid > y {
            idx = r.item;
            break;
        }
    }
    idx.max(m.head_end())
}

/// The lifelines' x, in layout order, without the implicit caller.
fn lifelines(m: &Zenuml, g: &Geometry) -> Vec<(usize, f64)> {
    m.participants
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.is_starter())
        .filter_map(|(i, p)| g.rects.get(&p.eid).map(|r| (i, r.center().x)))
        .collect()
}

/// How many participants (other than `except`) lie left of `x`: the slot among them.
fn participant_slot(m: &Zenuml, g: &Geometry, x: f64) -> usize {
    lifelines(m, g).into_iter().filter(|(_, cx)| *cx < x).count()
}

fn with_prop(props: &[(String, PropValue)], key: &str, v: PropValue) -> Vec<(String, PropValue)> {
    let mut out: Vec<_> = props.iter().filter(|(k, _)| k != key).cloned().collect();
    out.push((key.to_owned(), v));
    out
}

fn int(i: usize) -> PropValue {
    PropValue::Int(i64::try_from(i).unwrap_or(i64::MAX))
}

/// Rewrite a command made at `at` so it lands in the slot under that point.
pub fn slot_command(m: &Zenuml, g: &Geometry, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    match cmd {
        ModelCommand::AddElement { kind, id_hint, props, parent } => {
            let props = match kind.0.as_str() {
                kinds::PARTICIPANT => with_prop(props, "index", int(participant_slot(m, g, at.x))),
                kinds::FRAGMENT | kinds::MESSAGE => with_prop(props, "index", int(gap_at(m, g, at.y, None))),
                kinds::BRANCH => with_prop(props, "index", int(branch_gap(m, g, at)?)),
                _ => return None,
            };
            Some(ModelCommand::AddElement {
                kind: ElementKind::new(&kind.0),
                id_hint: id_hint.clone(),
                props,
                parent: *parent,
            })
        }
        ModelCommand::Connect { from, to, props } => Some(ModelCommand::Connect {
            from: *from,
            to: *to,
            props: with_prop(props, "index", int(gap_at(m, g, at.y, None))),
        }),
        _ => None,
    }
}

/// Where a branch dropped at `at` goes: at the end of the innermost `if` or `try` block whose
/// frame holds the point.
fn branch_gap(m: &Zenuml, g: &Geometry, at: Point) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, it) in m.items.iter().enumerate() {
        let (ItemKind::Open(f), Some(r)) = (&it.kind, g.rects.get(&it.eid)) else {
            continue;
        };
        if !matches!(f.kw.as_str(), "if" | "try") || !r.contains(at) {
            continue;
        }
        let area = r.area();
        if best.is_none_or(|(_, a)| area < a) {
            best = Some((i, area));
        }
    }
    let (open, _) = best?;
    let close = m.close_of(open)?;
    let idx = gap_at(m, g, at.y, None).clamp(open + 1, close);
    // A gap inside a nested block belongs to that block: step out to this fragment's own level.
    let mut depth = 0i32;
    for (k, it) in m.items.iter().enumerate().take(close).skip(open + 1) {
        let level0 = depth == 0;
        if it.opens() {
            depth += 1;
        } else if matches!(it.kind, ItemKind::Close) {
            depth -= 1;
        }
        if k >= idx && level0 && !matches!(it.kind, ItemKind::Close) {
            return Some(k);
        }
    }
    Some(close)
}

/// The command a finished drag stands for.
pub fn placement_command(m: &Zenuml, g: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    // A dragged container carries its descendants: act on the outermost moved element.
    let (id, rect) = moved
        .iter()
        .filter_map(|(id, r)| m.item_by_eid(*id).map(|i| (i, *id, *r)))
        .min_by_key(|(i, _, _)| *i)
        .map(|(_, id, r)| (id, r))?;
    let old = *g.rects.get(&id)?;
    let i = m.item_by_eid(id)?;
    let (dy, anchor) = match &m.items[i].kind {
        ItemKind::Open(_) => (rect.y0 - old.y0, rect.y0 + 14.0),
        k if k_is_message(k) => (rect.center().y - old.center().y, rect.center().y),
        _ => return None,
    };
    if dy.abs() <= 1.0 {
        return None;
    }
    let last = m.block_last(i);
    let gap = gap_at(m, g, anchor, Some(i..=last));
    Some(ModelCommand::SetProperty { ids: vec![id], key: "slot".to_owned(), value: int(gap) })
}

fn k_is_message(k: &ItemKind) -> bool {
    matches!(k, ItemKind::Sync(_) | ItemKind::Async(_) | ItemKind::Create(_) | ItemKind::Return(_))
}

/// How the canvas lets the user drag and resize an element.
pub fn behaviour(m: &Zenuml, id: ElementId) -> ElementBehaviour {
    match m.item_by_eid(id).map(|i| &m.items[i].kind) {
        Some(k) if k_is_message(k) || matches!(k, ItemKind::Open(_)) => {
            ElementBehaviour { drag: DragAxis::Vertical, resize: ResizeEdges::NONE }
        }
        _ => ElementBehaviour { drag: DragAxis::Locked, resize: ResizeEdges::NONE },
    }
}

/// The insertion bar for a drop or drag at `at`.
pub fn indicator(m: &Zenuml, g: &Geometry, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
    let bounds = g.bounds()?;
    let header_bottom = m
        .participants
        .iter()
        .filter_map(|p| g.rects.get(&p.eid))
        .map(|r| r.y1)
        .fold(0.0, f64::max);
    if moving.is_none() && at.y < header_bottom {
        let xs: Vec<f64> = lifelines(m, g).into_iter().map(|(_, x)| x).collect();
        let slot = participant_slot(m, g, at.x);
        let x = match (slot.checked_sub(1).and_then(|k| xs.get(k)), xs.get(slot)) {
            (Some(a), Some(b)) => (a + b) / 2.0,
            (Some(a), None) => a + 70.0,
            (None, Some(b)) => b - 70.0,
            (None, None) => at.x,
        };
        return Some((Point::new(x, bounds.y0), Point::new(x, bounds.y1)));
    }
    let skip = moving.and_then(|id| m.item_by_eid(id)).map(|i| i..=m.block_last(i));
    let idx = gap_at(m, g, at.y, skip);
    let all = rows(m, g);
    let y = match all.iter().find(|r| r.item >= idx) {
        Some(r) => r.top - 5.0,
        None => all.last().map_or(bounds.y1, |r| r.mid) + 24.0,
    };
    Some((Point::new(bounds.x0.min(0.0), y), Point::new(bounds.x1, y)))
}

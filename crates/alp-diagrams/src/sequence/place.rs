//! What the canvas gestures mean for a Sequence diagram: where a drop lands (`slot_command`),
//! what a finished drag changes (`placement_command`), which way an element may be dragged
//! (`element_behaviour`) and the insertion bar (`slot_indicator`).
//!
//! Positions are read from the geometry the user saw. A row is one statement that takes
//! vertical room; the gap before a row is where a new statement goes.

use super::model::{ItemKind, Place, Sequence};
use super::model_impl::kinds;
use alp_core::layout::{ElementBehaviour, DragAxis, Geometry, ResizeEdges};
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

/// The rows in source order. A fragment's `end` is a row at the bottom of its frame.
fn rows(m: &Sequence, g: &Geometry) -> Vec<Row> {
    let mut out = Vec::new();
    let mut open: Vec<Option<Rect>> = Vec::new();
    for (i, it) in m.items.iter().enumerate() {
        let r = g.rects.get(&it.eid).copied();
        match &it.kind {
            ItemKind::Message(_) | ItemKind::Note(_) => {
                if let Some(r) = r {
                    out.push(Row { item: i, top: r.y0, mid: (r.y0 + r.y1) / 2.0 });
                }
            }
            ItemKind::Open(_) => {
                if let Some(r) = r {
                    out.push(Row { item: i, top: r.y0, mid: r.y0 + 14.0 });
                }
                open.push(r);
            }
            ItemKind::Branch(_) => {
                if let Some(r) = r {
                    out.push(Row { item: i, top: r.y0, mid: r.y0 + 13.0 });
                }
            }
            ItemKind::Close => {
                if let Some(Some(r)) = open.pop() {
                    out.push(Row { item: i, top: r.y1 - 8.0, mid: r.y1 - 6.0 });
                }
            }
            ItemKind::BoxOpen(_) => open.push(None),
            ItemKind::BoxClose => {
                open.pop();
            }
            _ => {}
        }
    }
    out
}

/// The item index a statement dropped at height `y` goes before. Rows of the items in `skip`
/// (a block that is being moved) do not count. The gap never separates a `create` or `destroy`
/// from its message.
fn gap_at(m: &Sequence, g: &Geometry, y: f64, skip: Option<std::ops::RangeInclusive<usize>>) -> usize {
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
    while idx > 0 && m.splits_pair(idx) {
        idx -= 1;
    }
    idx
}

/// The participants' lifeline x, in layout order.
fn lifelines(m: &Sequence, g: &Geometry) -> Vec<(usize, f64)> {
    m.order
        .iter()
        .filter_map(|&p| g.rects.get(&m.participants[p].eid).map(|r| (p, r.center().x)))
        .collect()
}

/// The participant whose lifeline is nearest to `x`.
fn nearest(m: &Sequence, g: &Geometry, x: f64) -> Option<usize> {
    lifelines(m, g)
        .into_iter()
        .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        .map(|(p, _)| p)
}

/// How many participants (other than `except`) lie left of `x`: the slot among them.
fn participant_slot(m: &Sequence, g: &Geometry, x: f64, except: Option<usize>) -> usize {
    lifelines(m, g)
        .into_iter()
        .filter(|(p, cx)| Some(*p) != except && *cx < x)
        .count()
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
pub fn slot_command(m: &Sequence, g: &Geometry, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    match cmd {
        ModelCommand::AddElement { kind, id_hint, props, parent } => {
            let mut props = props.clone();
            match kind.0.as_str() {
                kinds::PARTICIPANT => {
                    props = with_prop(&props, "index", int(participant_slot(m, g, at.x, None)));
                }
                kinds::NOTE => {
                    let near = nearest(m, g, at.x)?;
                    let cx = g.rects.get(&m.participants[near].eid)?.center().x;
                    let place = props
                        .iter()
                        .find(|(k, _)| k == "placement")
                        .and_then(|(_, v)| v.as_str())
                        .and_then(super::model_impl::place_from)
                        .unwrap_or(Place::Right);
                    let place = match place {
                        Place::Over => Place::Over,
                        _ if at.x < cx => Place::Left,
                        _ => Place::Right,
                    };
                    props = with_prop(&props, "placement", PropValue::Str(place.text().to_owned()));
                    props = with_prop(&props, "participant", PropValue::Str(m.participants[near].id.clone()));
                    props = with_prop(&props, "index", int(gap_at(m, g, at.y, None)));
                }
                kinds::FRAGMENT => props = with_prop(&props, "index", int(gap_at(m, g, at.y, None))),
                kinds::BRANCH => {
                    let idx = branch_gap(m, g, at).unwrap_or(m.items.len());
                    props = with_prop(&props, "index", int(idx));
                }
                _ => return None,
            }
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

/// Where a branch dropped at `at` goes: inside the innermost fragment frame that holds the point.
fn branch_gap(m: &Sequence, g: &Geometry, at: Point) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, it) in m.items.iter().enumerate() {
        let (ItemKind::Open(f), Some(r)) = (&it.kind, g.rects.get(&it.eid)) else {
            continue;
        };
        if super::syntax::branch_word(f.kind).is_none() || !r.contains(at) {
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
    let mut best_gap = close;
    for (k, it) in m.items.iter().enumerate().take(close).skip(open + 1) {
        match it.kind {
            ItemKind::Open(_) => depth += 1,
            ItemKind::Close => depth -= 1,
            _ => {}
        }
        if k >= idx && depth == 0 {
            best_gap = k;
            break;
        }
    }
    Some(if idx >= close { close } else { best_gap.max(open + 1) })
}

/// The command a finished drag stands for.
pub fn placement_command(m: &Sequence, g: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    // A dragged container carries its descendants: act on the outermost moved element.
    let (id, rect) = moved
        .iter()
        .filter_map(|(id, r)| m.item_by_eid(*id).map(|i| (i, *id, *r)))
        .filter(|(i, _, _)| matches!(m.items[*i].kind, ItemKind::Open(_)))
        .min_by_key(|(i, _, _)| *i)
        .map(|(_, id, r)| (id, r))
        .or_else(|| moved.first().copied())?;
    let old = *g.rects.get(&id)?;
    if let Some(p) = m.participant_by_eid(id) {
        return participant_move(m, g, p, rect);
    }
    let i = m.item_by_eid(id)?;
    match &m.items[i].kind {
        ItemKind::Message(_) => {
            let dy = rect.center().y - old.center().y;
            (dy.abs() > 1.0).then(|| slot_move(m, g, i, id, rect.y0 + (old.center().y - old.y0)))
        }
        ItemKind::Open(_) => {
            let resized = (rect.y1 - old.y1).abs() > 1.0 && (rect.y0 - old.y0).abs() <= 1.0;
            if resized {
                let close = m.close_of(i)?;
                let gap = gap_at(m, g, rect.y1 - 6.0, Some(i..=i)).max(i + 1);
                let gap = if gap > close { gap } else { gap.min(close) };
                return Some(ModelCommand::SetProperty {
                    ids: vec![id],
                    key: "end_slot".to_owned(),
                    value: int(gap),
                });
            }
            ((rect.y0 - old.y0).abs() > 1.0).then(|| slot_move(m, g, i, id, rect.y0 + 14.0))
        }
        ItemKind::Note(_) => note_move(m, g, i, id, rect, old),
        _ => None,
    }
}

fn slot_move(m: &Sequence, g: &Geometry, i: usize, id: ElementId, y: f64) -> ModelCommand {
    let last = if matches!(m.items[i].kind, ItemKind::Open(_)) { m.close_of(i).unwrap_or(i) } else { i };
    let gap = gap_at(m, g, y, Some(i..=last));
    ModelCommand::SetProperty { ids: vec![id], key: "slot".to_owned(), value: int(gap) }
}

fn participant_move(m: &Sequence, g: &Geometry, p: usize, rect: Rect) -> Option<ModelCommand> {
    let id = m.participants[p].eid;
    let x = rect.center().x;
    let slot = participant_slot(m, g, x, Some(p));
    let others: Vec<usize> = m.order.iter().copied().filter(|q| *q != p).collect();
    let before = others.get(slot).map(|q| m.participants[*q].eid);
    let current = m.order.iter().position(|q| *q == p)?;
    // Dropped inside a box's frame it joins that box; outside every frame it belongs to none.
    let target = (!m.boxes.is_empty() && !m.participants[p].created).then(|| {
        m.boxes
            .iter()
            .position(|bd| g.rects.get(&bd.eid).is_some_and(|r| x >= r.x0 && x <= r.x1))
    });
    let reorder = ModelCommand::Reorder { id, before };
    match target {
        Some(t) if t != m.participants[p].box_idx => {
            let value = t.map_or(PropValue::None, |b| PropValue::Int(i64::try_from(m.boxes[b].eid.0).unwrap_or(0)));
            Some(ModelCommand::Batch(vec![
                ModelCommand::SetProperty { ids: vec![id], key: "box".to_owned(), value },
                reorder,
            ]))
        }
        _ => (slot != current).then_some(reorder),
    }
}

fn note_move(m: &Sequence, g: &Geometry, i: usize, id: ElementId, rect: Rect, old: Rect) -> Option<ModelCommand> {
    let mut cmds = Vec::new();
    if (rect.center().y - old.center().y).abs() > 1.0 {
        cmds.push(slot_move(m, g, i, id, rect.center().y));
    }
    let lines = lifelines(m, g);
    let covered: Vec<&(usize, f64)> = lines.iter().filter(|(_, x)| *x >= rect.x0 && *x <= rect.x1).collect();
    let set = |key: &str, v: &str| ModelCommand::SetProperty {
        ids: vec![id],
        key: key.to_owned(),
        value: PropValue::Str(v.to_owned()),
    };
    let ItemKind::Note(n) = &m.items[i].kind else { return None };
    let (place, p1, p2) = match covered.as_slice() {
        [] => {
            let near = nearest(m, g, rect.center().x)?;
            let cx = lines.iter().find(|(p, _)| *p == near)?.1;
            (if rect.center().x < cx { Place::Left } else { Place::Right }, near, None)
        }
        [(p, x)] => {
            let c = rect.center().x;
            let side = if c < x - 6.0 { Place::Left } else if c > x + 6.0 { Place::Right } else { Place::Over };
            (side, *p, None)
        }
        many => (Place::Over, many[0].0, many.last().map(|(p, _)| *p).filter(|p| *p != many[0].0)),
    };
    if place != n.place {
        cmds.push(set("placement", place.text()));
    }
    if p1 != n.p1 {
        cmds.push(set("participant", &m.participants[p1].id));
    }
    let want2 = p2.map_or(String::new(), |p| m.participants[p].id.clone());
    let have2 = n.p2.map_or(String::new(), |p| m.participants[p].id.clone());
    if want2 != have2 {
        cmds.push(set("participant2", &want2));
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

/// How the canvas lets the user drag and resize an element.
pub fn behaviour(m: &Sequence, id: ElementId) -> ElementBehaviour {
    if m.participant_by_eid(id).is_some() {
        return ElementBehaviour { drag: DragAxis::Horizontal, resize: ResizeEdges::NONE };
    }
    match m.item_by_eid(id).map(|i| &m.items[i].kind) {
        Some(ItemKind::Message(_)) => ElementBehaviour { drag: DragAxis::Vertical, resize: ResizeEdges::NONE },
        Some(ItemKind::Note(_)) => ElementBehaviour { drag: DragAxis::Free, resize: ResizeEdges::E | ResizeEdges::W },
        Some(ItemKind::Open(_)) => ElementBehaviour { drag: DragAxis::Vertical, resize: ResizeEdges::S },
        _ => ElementBehaviour { drag: DragAxis::Locked, resize: ResizeEdges::NONE },
    }
}

/// The insertion bar for a drop or drag at `at`.
pub fn indicator(m: &Sequence, g: &Geometry, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
    let bounds = g.bounds()?;
    let header_bottom = m
        .order
        .iter()
        .filter_map(|p| g.rects.get(&m.participants[*p].eid))
        .map(|r| r.y1)
        .fold(0.0, f64::max);
    let mover = moving.and_then(|id| m.participant_by_eid(id));
    if mover.is_some() || (moving.is_none() && at.y < header_bottom) {
        let lines = lifelines(m, g);
        let slot = participant_slot(m, g, at.x, mover);
        let others: Vec<f64> = lines.iter().filter(|(p, _)| Some(*p) != mover).map(|(_, x)| *x).collect();
        let x = match (slot.checked_sub(1).and_then(|k| others.get(k)), others.get(slot)) {
            (Some(a), Some(b)) => (a + b) / 2.0,
            (Some(a), None) => a + 70.0,
            (None, Some(b)) => b - 70.0,
            (None, None) => at.x,
        };
        return Some((Point::new(x, bounds.y0), Point::new(x, bounds.y1)));
    }
    let skip = moving.and_then(|id| m.item_by_eid(id)).map(|i| {
        let last = if matches!(m.items[i].kind, ItemKind::Open(_)) { m.close_of(i).unwrap_or(i) } else { i };
        i..=last
    });
    let idx = gap_at(m, g, at.y, skip);
    let all = rows(m, g);
    let y = match all.iter().find(|r| r.item >= idx) {
        Some(r) => r.top - 5.0,
        None => all.last().map_or(bounds.y1, |r| r.mid) + 24.0,
    };
    Some((Point::new(bounds.x0.min(0.0), y), Point::new(bounds.x1, y)))
}

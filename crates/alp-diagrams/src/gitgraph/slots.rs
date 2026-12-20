//! The structured-canvas hooks of GitGraph (ADR-0012): where a drop lands (`slot_command`), the
//! insertion bar (`slot_indicator`), what a drag of a dot means (`placement_command`) and how
//! each element may be dragged (`element_behaviour`).
//!
//! A slot is a lane (the band under the point) and a time position (the column under it). A
//! palette drop becomes the same command with `lane` and `slot` props; a drag of a dot becomes a
//! `Reorder` (time), a `SetProperty` `lane` (branch), or both in one `Batch`. Whether the
//! history stays valid is the model's call: it replays the result and refuses with a reason.

use super::insert::{slot_props, with_props};
use super::layout::{positions, Frame};
use super::model::GitGraph;
use alp_core::layout::{DragAxis, ElementBehaviour, ResizeEdges};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// The lane (index) under `at`.
fn lane_under(m: &GitGraph, fr: &Frame, at: Point) -> usize {
    let p = fr.lane_at(at);
    m.rp.order.get(p).copied().unwrap_or(0)
}

/// Rewrite a palette drop or a connector release so it lands where the point is.
pub fn slot_command(m: &GitGraph, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    let fr = Frame::new(m);
    let (slot, _) = fr.slot_at(m, at);
    match cmd {
        ModelCommand::AddElement { .. } => {
            let lane = &m.rp.lanes[lane_under(m, &fr, at)].name;
            with_props(cmd, slot_props(lane, slot))
        }
        ModelCommand::Connect { .. } => with_props(
            cmd,
            vec![(
                "slot".to_owned(),
                PropValue::Int(i64::try_from(slot).unwrap_or(i64::MAX)),
            )],
        ),
        _ => None,
    }
}

/// The insertion bar for a drop at `at`.
pub fn slot_indicator(m: &GitGraph, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
    if moving.is_some_and(|id| m.lane_of_eid(id).is_some()) {
        return None;
    }
    let fr = Frame::new(m);
    let (_, col) = fr.slot_at(m, at);
    Some(fr.bar(col as f64, fr.lane_at(at)))
}

/// The model change a finished drag of a dot stands for.
pub fn placement_command(m: &GitGraph, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    if let Some((id, rect)) = moved.iter().find(|(id, _)| m.lane_of_eid(*id).is_some()) {
        return lane_move(m, *id, *rect);
    }
    let (id, rect) = moved
        .iter()
        .find(|(id, _)| m.commit_of_eid(*id).is_some())?;
    let c = m.commit_of_eid(*id)?;
    let fr = Frame::new(m);
    let centre = rect.center();
    let (_, col) = fr.slot_at(m, centre);
    let pos = positions(m);
    let target_lane = lane_under(m, &fr, centre);
    // The dot goes before the first other commit that is not earlier than the column.
    let before = (0..pos.len()).find(|j| *j != c && pos[*j] >= col);
    let stays_in_time = before == (c + 1 < pos.len()).then_some(c + 1);
    let mut cmds = Vec::new();
    if !stays_in_time {
        cmds.push(ModelCommand::Reorder {
            id: *id,
            before: before.map(|j| m.commit_eid(j)),
        });
    }
    if target_lane != m.rp.commits[c].lane {
        cmds.push(ModelCommand::SetProperty {
            ids: vec![*id],
            key: "lane".to_owned(),
            value: PropValue::Str(m.rp.lanes[target_lane].name.clone()),
        });
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

/// A lane dragged across the lanes goes before the lane it was dropped on (the end when dropped
/// past the last one). The main branch stays first.
fn lane_move(m: &GitGraph, id: ElementId, rect: Rect) -> Option<ModelCommand> {
    let lane = m.lane_of_eid(id)?;
    let fr = Frame::new(m);
    let to = fr.lane_at(rect.center());
    let from = m.rp.lane_pos(lane);
    if to == from {
        return None;
    }
    // The lane that ends up right after the moved one.
    let others: Vec<usize> = m.rp.order.iter().copied().filter(|l| *l != lane).collect();
    let before = others.get(to).map(|l| m.lane_eid(*l));
    Some(ModelCommand::Reorder { id, before })
}

/// Lanes drag across their stack (that is how they reorder); dots move freely and cannot be
/// resized.
pub fn element_behaviour(m: &GitGraph, id: ElementId) -> ElementBehaviour {
    if m.lane_of_eid(id).is_some() {
        let drag = match Frame::new(m).dir {
            super::model::Dir::Lr => DragAxis::Vertical,
            _ => DragAxis::Horizontal,
        };
        return ElementBehaviour {
            drag,
            resize: ResizeEdges::NONE,
        };
    }
    ElementBehaviour {
        drag: DragAxis::Free,
        resize: ResizeEdges::NONE,
    }
}

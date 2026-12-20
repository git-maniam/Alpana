//! The structured-canvas hooks of Event Modeling (ADR-0012): where a drop or a drag lands on
//! the timeline, and how the canvas lets each element move.
//!
//! The timeline runs left to right in source order. A frame is placed by its horizontal
//! position: its slot is the number of other frames whose centre is left of the point. A drop
//! also takes the namespace of the lane under the point (its type decides which of the lane
//! families it lands in). A frame drags freely: sideways it is reordered, and dropped in another
//! lane of its own family it takes that lane's namespace. Everything is computed from `Geometry`, so the hooks that
//! run every frame of a drag measure no text.

use super::layout::compute;
use super::model::EventModeling;
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, ResizeEdges};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::{ElementId, TextMeasurerRef};
use kurbo::{Point, Rect};

/// The slot at `x` among the frames of `m` other than `skip`: how many of them have their centre
/// left of `x`.
fn slot_at(m: &EventModeling, g: &Geometry, x: f64, skip: Option<ElementId>) -> usize {
    m.frames
        .iter()
        .filter(|f| Some(f.eid) != skip)
        .filter_map(|f| g.rects.get(&f.eid))
        .filter(|r| r.center().x < x)
        .count()
}

/// A palette drop of a frame: the slot from `at.x` and the namespace of the lane at `at.y`.
pub(super) fn slot_command(
    m: &EventModeling,
    cmd: &ModelCommand,
    at: Point,
    measurer: TextMeasurerRef<'_>,
    g: &Geometry,
) -> Option<ModelCommand> {
    let ModelCommand::AddElement {
        kind,
        id_hint,
        props,
        parent,
    } = cmd
    else {
        return None;
    };
    if kind.0 != "frame" {
        return None;
    }
    let mut props: Vec<_> = props
        .iter()
        .filter(|(k, _)| k != "index")
        .cloned()
        .collect();
    props.push(("index".to_owned(), PropValue::Int(slot_at(m, g, at.x, None) as i64)));
    if !props.iter().any(|(k, _)| k == "namespace") {
        let layout = compute(m, measurer);
        let lane = alp_render::bands::band_at(&layout.tops, at.y)
            .and_then(|i| layout.lanes.get(i))
            .and_then(|l| l.ns.clone());
        if let Some(ns) = lane {
            props.push(("namespace".to_owned(), PropValue::Str(ns)));
        }
    }
    Some(ModelCommand::AddElement {
        kind: kind.clone(),
        id_hint: id_hint.clone(),
        props,
        parent: *parent,
    })
}

/// A finished drag of one frame: `Reorder` to the slot of its new horizontal position, and a new
/// `namespace` when it was dropped in another lane of its own family (the type decides the
/// family, so a drop in a lane of another family keeps the lane).
pub(super) fn placement_command(
    m: &EventModeling,
    g: &Geometry,
    moved: &[(ElementId, Rect)],
    measurer: TextMeasurerRef<'_>,
) -> Option<ModelCommand> {
    let [(id, rect)] = moved else {
        return None;
    };
    let i = m.frame_index(*id)?;
    let slot = slot_at(m, g, rect.center().x, Some(*id));
    let reorder = (slot != i).then(|| {
        let others: Vec<ElementId> = m.frames.iter().filter(|f| f.eid != *id).map(|f| f.eid).collect();
        ModelCommand::Reorder { id: *id, before: others.get(slot).copied() }
    });
    let frame = &m.frames[i];
    let layout = compute(m, measurer);
    let lane = alp_render::bands::band_at(&layout.tops, rect.center().y)
        .and_then(|b| layout.lanes.get(b))
        .filter(|l| l.group == frame.ty.group());
    let relane = lane
        .filter(|l| l.ns.as_deref() != frame.namespace())
        .map(|l| ModelCommand::SetProperty {
            ids: vec![*id],
            key: "namespace".to_owned(),
            value: PropValue::Str(l.ns.clone().unwrap_or_default()),
        });
    match (reorder, relane) {
        (None, None) => None,
        (Some(c), None) | (None, Some(c)) => Some(c),
        (Some(a), Some(b)) => Some(ModelCommand::Batch(vec![b, a])),
    }
}

/// The insertion bar: a vertical line at the slot, across every lane.
pub(super) fn slot_indicator(
    m: &EventModeling,
    g: &Geometry,
    moving: Option<ElementId>,
    at: Point,
) -> Option<(Point, Point)> {
    let frames: Vec<Rect> = m
        .frames
        .iter()
        .filter(|f| Some(f.eid) != moving)
        .filter_map(|f| g.rects.get(&f.eid).copied())
        .collect();
    let slot = slot_at(m, g, at.x, moving);
    let x = match (slot.checked_sub(1).and_then(|i| frames.get(i)), frames.get(slot)) {
        (Some(a), Some(b)) => (a.center().x + b.center().x) / 2.0,
        (Some(a), None) => a.x1 + 12.0,
        (None, Some(b)) => b.x0 - 12.0,
        (None, None) => super::layout::CONTENT_X - 12.0,
    };
    let all: Vec<Rect> = m
        .frames
        .iter()
        .filter_map(|f| g.rects.get(&f.eid).copied())
        .collect();
    let (y0, y1) = all.iter().fold((f64::MAX, f64::MIN), |(lo, hi), r| (lo.min(r.y0), hi.max(r.y1)));
    let (y0, y1) = if y0 <= y1 { (y0 - 20.0, y1 + 20.0) } else { (0.0, 200.0) };
    Some((Point::new(x, y0), Point::new(x, y1)))
}

/// Frames drag in any direction and cannot be resized; data cards stay where they are; relations
/// are not draggable.
pub(super) fn element_behaviour(m: &EventModeling, id: ElementId) -> ElementBehaviour {
    if m.frame_index(id).is_some() {
        ElementBehaviour {
            drag: DragAxis::Free,
            resize: ResizeEdges::NONE,
        }
    } else if m.data_index(id).is_some() {
        ElementBehaviour {
            drag: DragAxis::Locked,
            resize: ResizeEdges::NONE,
        }
    } else {
        ElementBehaviour::EDGE
    }
}

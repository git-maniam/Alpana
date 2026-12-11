//! Canvas gestures for User Journey: where a dragged task, section or actor chip lands
//! (`placement_command`), where a palette drop lands (`slot_command`), the drop indicator, and
//! how each element may be dragged.
//!
//! A task moves freely and both axes mean something: its horizontal position gives the new
//! place (a `Reorder` or `Reparent`, into another section when it is dropped there) and its
//! vertical offset gives the new score, one row per step, snapped to 1..5 (`SetProperty`). The
//! two are decided together, as a `Batch` when both change. A section moves sideways only. An
//! actor chip dropped on a task adds the actor to it.

use super::layout::{Frame, COL_GAP, ROWS, ROW_H};
use super::model::{Group, Journey, Loc};
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, ResizeEdges};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// How `id` may be dragged and resized.
pub fn behaviour(j: &Journey, id: ElementId) -> ElementBehaviour {
    match j.locate(id) {
        Some(Loc::Section(_)) => ElementBehaviour {
            drag: DragAxis::Horizontal,
            resize: ResizeEdges::NONE,
        },
        Some(_) => ElementBehaviour {
            drag: DragAxis::Free,
            resize: ResizeEdges::NONE,
        },
        None => ElementBehaviour::NODE,
    }
}

fn rect(g: &Geometry, id: ElementId) -> Option<Rect> {
    g.rects.get(&id).copied()
}

/// The horizontal extent of every group that has columns, in order.
fn group_spans(j: &Journey, g: &Geometry) -> Vec<(Group, f64, f64)> {
    let mut out = Vec::new();
    if let Some(r) = j
        .lead
        .iter()
        .filter_map(|t| rect(g, t.eid))
        .reduce(|a, b| a.union(b))
    {
        out.push((Group::Lead, r.x0, r.x1));
    }
    for (si, s) in j.sections.iter().enumerate() {
        if let Some(r) = rect(g, s.eid) {
            out.push((Group::Section(si), r.x0, r.x1));
        }
    }
    out
}

/// The group under `x`, or the nearest one.
fn pick_group(j: &Journey, g: &Geometry, x: f64) -> Option<Group> {
    let spans = group_spans(j, g);
    if let Some((grp, _, _)) = spans
        .iter()
        .find(|(_, x0, x1)| x >= x0 - COL_GAP / 2.0 && x < x1 + COL_GAP / 2.0)
    {
        return Some(*grp);
    }
    spans
        .iter()
        .min_by(|a, b| {
            let d = |s: &(Group, f64, f64)| (s.1 - x).abs().min((s.2 - x).abs());
            d(a).total_cmp(&d(b))
        })
        .map(|s| s.0)
}

/// The first task of `group` (not in `skip`) whose centre is right of `x`.
fn before_x(j: &Journey, g: &Geometry, group: Group, skip: &[ElementId], x: f64) -> Option<ElementId> {
    j.group_tasks(group)
        .iter()
        .filter(|t| !skip.contains(&t.eid))
        .find(|t| rect(g, t.eid).is_some_and(|r| r.center().x > x))
        .map(|t| t.eid)
}

/// The command for a drag that ended with `moved`; `None` when nothing changes.
pub fn placement(j: &Journey, g: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    if let Some((id, r)) = moved
        .iter()
        .find(|(id, _)| matches!(j.locate(*id), Some(Loc::Section(_))))
    {
        return move_section(j, g, *id, *r);
    }
    let mut tasks: Vec<(ElementId, Rect)> = moved
        .iter()
        .filter(|(id, _)| matches!(j.locate(*id), Some(Loc::Lead(_) | Loc::Task(..))))
        .copied()
        .collect();
    if tasks.is_empty() {
        return drop_actor(j, g, moved);
    }
    tasks.sort_by(|a, b| a.1.center().x.total_cmp(&b.1.center().x));
    let skip: Vec<ElementId> = tasks.iter().map(|(i, _)| *i).collect();
    let mut cmds = Vec::new();
    for (id, r) in &tasks {
        let own = j.group_of(*id)?;
        let dest = pick_group(j, g, r.center().x)?;
        let before = before_x(j, g, dest, &skip, r.center().x);
        if dest == own {
            let at = j.group_tasks(own).iter().position(|t| t.eid == *id)?;
            let next = j.group_tasks(own)[at + 1..]
                .iter()
                .find(|t| !skip.contains(&t.eid))
                .map(|t| t.eid);
            if next != before {
                cmds.push(ModelCommand::Reorder { id: *id, before });
            }
        } else if before.is_some() {
            cmds.push(ModelCommand::Reorder { id: *id, before });
        } else {
            cmds.push(ModelCommand::Reparent {
                ids: vec![*id],
                parent: j.group_eid(dest),
            });
        }
        if let Some(c) = score_change(j, g, *id, *r) {
            cmds.push(c);
        }
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

/// The score change of a task dragged to `r`: one row per step, snapped to 1..5.
fn score_change(j: &Journey, g: &Geometry, id: ElementId, r: Rect) -> Option<ModelCommand> {
    let base = rect(g, id)?;
    let steps = ((base.y0 - r.y0) / ROW_H).round();
    if steps == 0.0 || !steps.is_finite() {
        return None;
    }
    let cur = j.task(id)?.shown_score();
    let new = (cur.round() + steps).clamp(1.0, ROWS as f64);
    (new != cur).then(|| ModelCommand::SetProperty {
        ids: vec![id],
        key: "score".into(),
        value: PropValue::Int(new as i64),
    })
}

fn move_section(j: &Journey, g: &Geometry, id: ElementId, r: Rect) -> Option<ModelCommand> {
    let si = j.section_index(id)?;
    let before = j
        .sections
        .iter()
        .filter(|s| s.eid != id)
        .find(|s| rect(g, s.eid).is_some_and(|b| b.center().x > r.center().x))
        .map(|s| s.eid);
    let next = j.sections.get(si + 1).map(|s| s.eid);
    (before != next).then_some(ModelCommand::Reorder { id, before })
}

/// An actor chip dropped on a task adds the actor to it.
fn drop_actor(j: &Journey, g: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    let (id, r) = moved
        .iter()
        .find(|(id, _)| matches!(j.locate(*id), Some(Loc::Actor(_))))?;
    let Some(Loc::Actor(ai)) = j.locate(*id) else {
        return None;
    };
    let target = task_at(j, g, r.center())?;
    Some(ModelCommand::AddElement {
        kind: ElementKind::new("actor"),
        id_hint: None,
        props: vec![("label".to_owned(), PropValue::Str(j.actors[ai].name.clone()))],
        parent: Some(target),
    })
}

/// The task whose column contains `p`.
fn task_at(j: &Journey, g: &Geometry, p: Point) -> Option<ElementId> {
    j.tasks()
        .map(|(_, _, t)| t.eid)
        .find(|e| rect(g, *e).is_some_and(|r| r.contains(p)))
}

/// Rewrite a command made at `at` so it carries the slot: the section and index of a task (and
/// the score of the row it was dropped on), the index of a section, the task an actor is
/// dropped on.
pub fn slot(j: &Journey, g: &Geometry, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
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
    props.retain(|(k, _)| k != "index" && k != "lead");
    match kind.0.as_str() {
        "section" => {
            let index = j
                .sections
                .iter()
                .filter(|s| rect(g, s.eid).is_some_and(|r| r.center().x < at.x))
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props,
                parent: None,
            })
        }
        "task" => {
            let f = Frame::of(j);
            if (f.lane_y..f.lane_bottom).contains(&at.y) {
                let row = ((at.y - f.lane_y) / ROW_H).floor();
                let score = (ROWS as f64 - row).clamp(1.0, ROWS as f64) as i64;
                props.retain(|(k, _)| k != "score");
                props.push(("score".to_owned(), PropValue::Int(score)));
            }
            // With no column at all the command is left to `apply`, which uses the default.
            let Some(group) = pick_group(j, g, at.x) else {
                return Some(ModelCommand::AddElement {
                    kind: kind.clone(),
                    id_hint: id_hint.clone(),
                    props,
                    parent: *parent,
                });
            };
            let index = j
                .group_tasks(group)
                .iter()
                .filter(|t| rect(g, t.eid).is_some_and(|r| r.center().x < at.x))
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            if group == Group::Lead {
                props.push(("lead".to_owned(), PropValue::Bool(true)));
            }
            Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props,
                parent: j.group_eid(group),
            })
        }
        "actor" => {
            let target = task_at(j, g, at).or(*parent);
            Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props,
                parent: target,
            })
        }
        _ => None,
    }
}

/// The line where `moving` (or a new task) would land if released at `at`.
pub fn indicator(
    j: &Journey,
    g: &Geometry,
    moving: Option<ElementId>,
    at: Point,
) -> Option<(Point, Point)> {
    let f = Frame::of(j);
    if let Some(id) = moving.filter(|m| matches!(j.locate(*m), Some(Loc::Section(_)))) {
        let before = j
            .sections
            .iter()
            .filter(|s| s.eid != id)
            .find(|s| rect(g, s.eid).is_some_and(|b| b.center().x > at.x));
        let x = match before.and_then(|s| rect(g, s.eid)) {
            Some(r) => r.x0 - COL_GAP / 2.0,
            None => j
                .sections
                .iter()
                .rev()
                .filter(|s| s.eid != id)
                .find_map(|s| rect(g, s.eid))
                .map(|r| r.x1 + COL_GAP / 2.0)?,
        };
        return Some((Point::new(x, f.band_y), Point::new(x, f.col_bottom)));
    }
    if moving.is_some_and(|m| matches!(j.locate(m), Some(Loc::Actor(_)))) {
        return None;
    }
    let group = pick_group(j, g, at.x)?;
    let skip: Vec<ElementId> = moving.into_iter().collect();
    let x = match before_x(j, g, group, &skip, at.x).and_then(|e| rect(g, e)) {
        Some(r) => r.x0 - COL_GAP / 2.0,
        None => {
            let last = j
                .group_tasks(group)
                .iter()
                .rev()
                .filter(|t| !skip.contains(&t.eid))
                .find_map(|t| rect(g, t.eid));
            match last {
                Some(r) => r.x1 + COL_GAP / 2.0,
                None => group_spans(j, g)
                    .iter()
                    .find(|(grp, _, _)| *grp == group)
                    .map(|(_, x0, _)| *x0)?,
            }
        }
    };
    Some((Point::new(x, f.card_y), Point::new(x, f.col_bottom)))
}

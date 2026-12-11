//! Canvas gestures for Timeline: where a dragged section, period or event lands
//! (`placement_command`), where a palette drop lands (`slot_command`), the drop indicator and how
//! each element may be dragged.
//!
//! Sections and periods move only along the time axis (sideways in `LR`, vertically in `TD`);
//! events move freely. The group under the pointer decides which section a period joins and the
//! rectangles of the geometry the user saw decide the position inside it.

use super::layout::GAP;
use super::model::{Loc, Timeline};
use super::syntax::Dir;
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, ResizeEdges};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// How `id` may be dragged and resized.
pub fn behaviour(t: &Timeline, id: ElementId) -> ElementBehaviour {
    let along = if t.dir() == Dir::Td {
        DragAxis::Vertical
    } else {
        DragAxis::Horizontal
    };
    match t.locate(id) {
        Some(Loc::Section(_) | Loc::Period(..)) => ElementBehaviour {
            drag: along,
            resize: ResizeEdges::NONE,
        },
        Some(Loc::Event(..)) => ElementBehaviour {
            drag: DragAxis::Free,
            resize: ResizeEdges::NONE,
        },
        None => ElementBehaviour::NODE,
    }
}

/// Position along the time axis.
fn main_of(td: bool, p: Point) -> f64 {
    if td {
        p.y
    } else {
        p.x
    }
}

/// Position across the time axis.
fn cross_of(td: bool, p: Point) -> f64 {
    if td {
        p.x
    } else {
        p.y
    }
}

fn main_range(td: bool, r: Rect) -> (f64, f64) {
    if td {
        (r.y0, r.y1)
    } else {
        (r.x0, r.x1)
    }
}

fn rect(g: &Geometry, id: ElementId) -> Option<&Rect> {
    g.rects.get(&id)
}

/// The groups of periods with their range along the time axis: sections by their header, the
/// loose periods by their boxes.
fn groups(t: &Timeline, g: &Geometry) -> Vec<(Option<usize>, f64, f64)> {
    let td = t.dir() == Dir::Td;
    let mut out = Vec::new();
    let loose: Vec<(f64, f64)> = t
        .loose
        .iter()
        .filter_map(|p| rect(g, p.eid))
        .map(|r| main_range(td, *r))
        .collect();
    if let (Some(a), Some(b)) = (loose.first(), loose.last()) {
        out.push((None, a.0, b.1));
    }
    for (i, s) in t.sections.iter().enumerate() {
        if let Some(r) = rect(g, s.eid) {
            let (a, b) = main_range(td, *r);
            out.push((Some(i), a, b));
        }
    }
    out
}

/// The group under position `v` along the axis (or the nearest). `None` when there are no
/// groups at all, which the caller reads as "the loose periods".
fn pick_group(t: &Timeline, g: &Geometry, v: f64) -> Option<Option<usize>> {
    let gs = groups(t, g);
    if let Some(hit) = gs
        .iter()
        .find(|(_, a, b)| v >= a - GAP / 2.0 && v < b + GAP / 2.0)
    {
        return Some(hit.0);
    }
    gs.iter()
        .min_by(|x, y| {
            let d = |(_, a, b): &(Option<usize>, f64, f64)| (a - v).abs().min((b - v).abs());
            d(x).total_cmp(&d(y))
        })
        .map(|x| x.0)
}

/// The period whose column (row in `TD`) is under position `v` along the axis, or the nearest.
fn pick_period(t: &Timeline, g: &Geometry, v: f64) -> Option<(Option<usize>, usize)> {
    let td = t.dir() == Dir::Td;
    let all: Vec<(Option<usize>, usize, f64, f64)> = t
        .all_periods()
        .filter_map(|(gi, pi, p)| {
            rect(g, p.eid).map(|r| {
                let (a, b) = main_range(td, *r);
                (gi, pi, a, b)
            })
        })
        .collect();
    if let Some(h) = all
        .iter()
        .find(|(_, _, a, b)| v >= a - GAP / 2.0 && v < b + GAP / 2.0)
    {
        return Some((h.0, h.1));
    }
    all.iter()
        .min_by(|x, y| {
            let d = |a: f64, b: f64| (a - v).abs().min((b - v).abs());
            d(x.2, x.3).total_cmp(&d(y.2, y.3))
        })
        .map(|x| (x.0, x.1))
}

/// The first of `items` (not `skip`) whose centre along the axis is past `v`.
fn first_after(items: &[(ElementId, Rect)], td: bool, v: f64, main: bool) -> Option<ElementId> {
    items
        .iter()
        .find(|(_, r)| {
            let c = if main {
                main_of(td, r.center())
            } else {
                cross_of(td, r.center())
            };
            c > v
        })
        .map(|(e, _)| *e)
}

fn period_rects(t: &Timeline, g: &Geometry, group: Option<usize>, skip: Option<ElementId>) -> Vec<(ElementId, Rect)> {
    t.periods(group)
        .iter()
        .filter(|p| Some(p.eid) != skip)
        .filter_map(|p| rect(g, p.eid).map(|r| (p.eid, *r)))
        .collect()
}

fn event_rects(
    t: &Timeline,
    g: &Geometry,
    at: (Option<usize>, usize),
    skip: Option<ElementId>,
) -> Vec<(ElementId, Rect)> {
    t.period(at.0, at.1).map_or_else(Vec::new, |p| {
        p.events
            .iter()
            .filter(|e| Some(e.eid) != skip)
            .filter_map(|e| rect(g, e.eid).map(|r| (e.eid, *r)))
            .collect()
    })
}

fn section_before(t: &Timeline, g: &Geometry, skip: Option<ElementId>, v: f64) -> Option<ElementId> {
    let td = t.dir() == Dir::Td;
    let list: Vec<(ElementId, Rect)> = t
        .sections
        .iter()
        .filter(|s| Some(s.eid) != skip)
        .filter_map(|s| rect(g, s.eid).map(|r| (s.eid, *r)))
        .collect();
    first_after(&list, td, v, true)
}

/// The command for a drag that ended with `moved`; `None` when nothing changes.
pub fn placement(t: &Timeline, g: &Geometry, moved: &[(ElementId, Rect)]) -> Option<ModelCommand> {
    let td = t.dir() == Dir::Td;
    let of = |want: fn(&Loc) -> bool| -> Vec<(ElementId, Rect)> {
        moved
            .iter()
            .filter(|(id, _)| t.locate(*id).as_ref().is_some_and(want))
            .copied()
            .collect()
    };
    if let Some((id, r)) = of(|l| matches!(l, Loc::Section(_))).first() {
        let before = section_before(t, g, Some(*id), main_of(td, r.center()));
        let Some(Loc::Section(i)) = t.locate(*id) else {
            return None;
        };
        let next = t.sections.get(i + 1).map(|s| s.eid);
        return (before != next).then_some(ModelCommand::Reorder { id: *id, before });
    }
    let mut cmds = Vec::new();
    let mut periods = of(|l| matches!(l, Loc::Period(..)));
    periods.sort_by(|a, b| main_of(td, a.1.center()).total_cmp(&main_of(td, b.1.center())));
    for (id, r) in &periods {
        cmds.extend(move_period(t, g, *id, main_of(td, r.center())));
    }
    if cmds.is_empty() && periods.is_empty() {
        let mut events = of(|l| matches!(l, Loc::Event(..)));
        events.sort_by(|a, b| cross_of(td, a.1.center()).total_cmp(&cross_of(td, b.1.center())));
        for (id, r) in &events {
            cmds.extend(move_event(t, g, *id, r.center()));
        }
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

fn move_period(t: &Timeline, g: &Geometry, id: ElementId, v: f64) -> Option<ModelCommand> {
    let td = t.dir() == Dir::Td;
    let (own, pi) = t.period_loc(id)?;
    let dest = pick_group(t, g, v).unwrap_or(own);
    let list = period_rects(t, g, dest, Some(id));
    let before = first_after(&list, td, v, true);
    if dest == own {
        let next = t.periods(own).get(pi + 1).map(|p| p.eid);
        if before == next {
            return None;
        }
        return Some(ModelCommand::Reorder { id, before });
    }
    match before {
        Some(b) => Some(ModelCommand::Reorder { id, before: Some(b) }),
        None => Some(ModelCommand::Reparent {
            ids: vec![id],
            parent: dest.and_then(|si| t.sections.get(si)).map(|s| s.eid),
        }),
    }
}

fn move_event(t: &Timeline, g: &Geometry, id: ElementId, c: Point) -> Option<ModelCommand> {
    let td = t.dir() == Dir::Td;
    let Some(Loc::Event(og, op, ei)) = t.locate(id) else {
        return None;
    };
    let (dg, dp) = pick_period(t, g, main_of(td, c)).unwrap_or((og, op));
    let list = event_rects(t, g, (dg, dp), Some(id));
    let before = first_after(&list, td, cross_of(td, c), false);
    if (dg, dp) == (og, op) {
        let next = t.period(og, op)?.events.get(ei + 1).map(|e| e.eid);
        if before == next {
            return None;
        }
        return Some(ModelCommand::Reorder { id, before });
    }
    match before {
        Some(b) => Some(ModelCommand::Reorder { id, before: Some(b) }),
        None => Some(ModelCommand::Reparent {
            ids: vec![id],
            parent: t.period(dg, dp).map(|p| p.eid),
        }),
    }
}

/// Rewrite an add command made at `at` so it carries the slot: the section or period it joins and
/// the index.
pub fn slot(t: &Timeline, g: &Geometry, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    let ModelCommand::AddElement {
        kind,
        id_hint,
        props,
        ..
    } = cmd
    else {
        return None;
    };
    let td = t.dir() == Dir::Td;
    let mut props = props.clone();
    props.retain(|(k, _)| k != "index" && k != "loose");
    let v = main_of(td, at);
    let add = |props, parent| ModelCommand::AddElement {
        kind: ElementKind::new(kind.0.as_str()),
        id_hint: id_hint.clone(),
        props,
        parent,
    };
    match kind.0.as_str() {
        "section" => {
            let index = t
                .sections
                .iter()
                .filter(|s| rect(g, s.eid).is_some_and(|r| main_of(td, r.center()) < v))
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            Some(add(props, None))
        }
        "period" => {
            let group = pick_group(t, g, v).unwrap_or(None);
            let index = period_rects(t, g, group, None)
                .iter()
                .filter(|(_, r)| main_of(td, r.center()) < v)
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            let parent = match group {
                Some(si) => t.sections.get(si).map(|s| s.eid),
                None => {
                    props.push(("loose".to_owned(), PropValue::Bool(true)));
                    None
                }
            };
            Some(add(props, parent))
        }
        "event" => {
            // Without a period the command is left as it is and `apply` refuses it.
            let Some((pg, pi)) = pick_period(t, g, v) else {
                return Some(cmd.clone());
            };
            let index = event_rects(t, g, (pg, pi), None)
                .iter()
                .filter(|(_, r)| cross_of(td, r.center()) < cross_of(td, at))
                .count();
            props.push(("index".to_owned(), PropValue::Int(index as i64)));
            Some(add(props, t.period(pg, pi).map(|p| p.eid)))
        }
        _ => None,
    }
}

/// The line where `moving` (or a new event) would land if released at `at`.
pub fn indicator(
    t: &Timeline,
    g: &Geometry,
    moving: Option<ElementId>,
    at: Point,
) -> Option<(Point, Point)> {
    let td = t.dir() == Dir::Td;
    let v = main_of(td, at);
    let all: Vec<Rect> = g.rects.values().copied().collect();
    let bounds = all.iter().skip(1).fold(*all.first()?, |a, r| a.union(*r));
    let axis_line = |pos: f64| {
        if td {
            (Point::new(bounds.x0, pos), Point::new(bounds.x1, pos))
        } else {
            (Point::new(pos, bounds.y0), Point::new(pos, bounds.y1))
        }
    };
    match moving.and_then(|m| t.locate(m)) {
        Some(Loc::Section(_)) => {
            let id = moving?;
            let before = section_before(t, g, Some(id), v);
            let pos = match before.and_then(|e| rect(g, e)) {
                Some(r) => main_range(td, *r).0 - GAP / 2.0,
                None => t
                    .sections
                    .iter()
                    .rev()
                    .filter(|s| s.eid != id)
                    .find_map(|s| rect(g, s.eid))
                    .map(|r| main_range(td, *r).1 + GAP / 2.0)?,
            };
            Some(axis_line(pos))
        }
        Some(Loc::Period(..)) => {
            let id = moving?;
            let dest = pick_group(t, g, v)?;
            let list = period_rects(t, g, dest, Some(id));
            let pos = match first_after(&list, td, v, true).and_then(|e| rect(g, e)) {
                Some(r) => main_range(td, *r).0 - GAP / 2.0,
                None => match list.last() {
                    Some((_, r)) => main_range(td, *r).1 + GAP / 2.0,
                    None => dest
                        .and_then(|si| t.sections.get(si))
                        .and_then(|s| rect(g, s.eid))
                        .map(|r| main_range(td, *r).0)?,
                },
            };
            Some(axis_line(pos))
        }
        _ => {
            let skip = moving.filter(|m| matches!(t.locate(*m), Some(Loc::Event(..))));
            let (pg, pi) = pick_period(t, g, v)?;
            let col = *rect(g, t.period(pg, pi)?.eid)?;
            let list = event_rects(t, g, (pg, pi), skip);
            let c = cross_of(td, at);
            let pos = match first_after(&list, td, c, false).and_then(|e| rect(g, e)) {
                Some(r) => {
                    if td {
                        r.x0 - GAP / 2.0
                    } else {
                        r.y0 - GAP / 2.0
                    }
                }
                None => match list.last() {
                    Some((_, r)) => {
                        if td {
                            r.x1 + GAP / 2.0
                        } else {
                            r.y1 + GAP / 2.0
                        }
                    }
                    None => {
                        if td {
                            col.x1 + GAP * 2.0
                        } else {
                            col.y1 + GAP * 2.0
                        }
                    }
                },
            };
            let (a, b) = main_range(td, col);
            Some(if td {
                (Point::new(pos, a), Point::new(pos, b))
            } else {
                (Point::new(a, pos), Point::new(b, pos))
            })
        }
    }
}

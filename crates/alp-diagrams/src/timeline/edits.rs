//! `DiagramModel::apply` for Timeline: every command the palette, inspector and canvas produce.
//!
//! A position travels as the `index` prop of `AddElement` (0-based within the container; past the
//! end means last). A period goes to a section through `parent`, or to the loose periods before
//! the first section with the prop `loose: true`; without either it joins the last section.
//! Moves use `Reorder` (before a sibling of the same kind, in any container) and `Reparent` (end
//! of a section or of a period). `apply` is atomic: it works on a copy.

use super::model::{Event, Loc, Period, Section, Timeline, Title};
use super::syntax::{event_problem, flatten, period_problem, section_problem, Dir};
use alp_core::model::{ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;

type Props = [(PropKey, PropValue)];

fn invalid<T>(msg: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(msg.to_owned()))
}

/// Apply `cmd` to `t`, leaving `t` unchanged on error.
pub fn apply(t: &mut Timeline, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = t.clone();
    run(&mut work, cmd)?;
    *t = work;
    Ok(())
}

fn run(t: &mut Timeline, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            props,
            parent,
            ..
        } => add(t, kind, props, *parent),
        ModelCommand::RemoveElements { ids, .. } => remove(t, ids),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_prop(t, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::SetDiagramProperty { key, value } => set_diagram(t, key, value),
        ModelCommand::Reorder { id, before } => reorder(t, *id, *before),
        ModelCommand::Reparent { ids, parent } => reparent(t, ids, *parent),
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                run(t, c)?;
            }
            Ok(())
        }
        ModelCommand::Connect { .. } | ModelCommand::Reconnect { .. } => {
            Err(ModelError::Unsupported)
        }
    }
}

fn prop<'a>(props: &'a Props, key: &str) -> Option<&'a PropValue> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// A text prop flattened to one line; `None` for unset or empty.
fn text_of(v: &PropValue) -> Result<Option<String>, ModelError> {
    match v {
        PropValue::None => Ok(None),
        PropValue::Str(s) => {
            let t = flatten(s);
            Ok((!t.is_empty()).then_some(t))
        }
        PropValue::Int(i) => Ok(Some(i.to_string())),
        PropValue::Num(n) => Ok(Some(n.to_string())),
        PropValue::Bool(_) => invalid("Expected text."),
    }
}

fn index_of(props: &Props, len: usize) -> usize {
    match prop(props, "index") {
        Some(PropValue::Int(i)) => usize::try_from(*i).map_or(len, |i| i.min(len)),
        _ => len,
    }
}

fn check(problem: Option<&'static str>) -> Result<(), ModelError> {
    problem.map_or(Ok(()), invalid)
}

fn section_name(v: &PropValue) -> Result<String, ModelError> {
    let name = text_of(v)?.unwrap_or_default();
    check(section_problem(&name))?;
    Ok(name)
}

fn period_text(v: &PropValue) -> Result<String, ModelError> {
    let text = text_of(v)?.unwrap_or_default();
    check(period_problem(&text))?;
    Ok(text)
}

fn event_text(v: &PropValue) -> Result<String, ModelError> {
    let text = text_of(v)?.unwrap_or_default();
    check(event_problem(&text))?;
    Ok(text)
}

fn add(
    t: &mut Timeline,
    kind: &ElementKind,
    props: &Props,
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let eid = t.next_eid();
    let label = |default: &str| prop(props, "label").cloned().unwrap_or(PropValue::Str(default.into()));
    match kind.0.as_str() {
        "section" => {
            if parent.is_some() {
                return invalid("A section cannot be placed inside another element.");
            }
            let name = section_name(&label("New section"))?;
            let at = index_of(props, t.sections.len());
            t.sections.insert(at, Section::new(eid, name));
            Ok(())
        }
        "period" => {
            let text = period_text(&label("New period"))?;
            let group = match parent {
                Some(p) => match t.locate(p) {
                    Some(Loc::Section(i)) => Some(i),
                    _ => return invalid("A time period goes into a section."),
                },
                None if matches!(prop(props, "loose"), Some(PropValue::Bool(true))) => None,
                None => t.sections.len().checked_sub(1),
            };
            let at = index_of(props, t.periods(group).len());
            t.periods_mut(group)
                .ok_or(ModelError::UnknownElement)?
                .insert(at, Period::new(eid, text));
            Ok(())
        }
        "event" => {
            let text = event_text(&label("New event"))?;
            let (g, p) = match parent {
                Some(p) => t.period_loc(p).ok_or_else(|| {
                    ModelError::Invalid("An event goes under a time period.".to_owned())
                })?,
                None => match t.all_periods().last() {
                    Some((g, i, _)) => (g, i),
                    None => return invalid("Add a time period first."),
                },
            };
            let period = t
                .periods_mut(g)
                .and_then(|v| v.get_mut(p))
                .ok_or(ModelError::UnknownElement)?;
            let at = index_of(props, period.events.len());
            period.events.insert(at, Event::new(eid, text));
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn remove(t: &mut Timeline, ids: &[ElementId]) -> Result<(), ModelError> {
    for id in ids {
        t.locate(*id).ok_or(ModelError::UnknownElement)?;
    }
    t.sections.retain(|s| !ids.contains(&s.eid));
    t.loose.retain(|p| !ids.contains(&p.eid));
    for s in &mut t.sections {
        s.periods.retain(|p| !ids.contains(&p.eid));
    }
    let strip = |v: &mut Vec<Period>| {
        for p in v {
            p.events.retain(|e| !ids.contains(&e.eid));
        }
    };
    strip(&mut t.loose);
    for s in &mut t.sections {
        strip(&mut s.periods);
    }
    Ok(())
}

fn set_prop(t: &mut Timeline, id: ElementId, key: &str, v: &PropValue) -> Result<(), ModelError> {
    let loc = t.locate(id).ok_or(ModelError::UnknownElement)?;
    match (loc, key) {
        (Loc::Section(i), "label") => {
            t.sections[i].name = section_name(v)?;
            Ok(())
        }
        (Loc::Period(g, p), "label") => {
            let text = period_text(v)?;
            t.periods_mut(g)
                .and_then(|l| l.get_mut(p))
                .ok_or(ModelError::UnknownElement)?
                .text = text;
            Ok(())
        }
        (Loc::Event(g, p, e), "label") => {
            let text = event_text(v)?;
            t.periods_mut(g)
                .and_then(|l| l.get_mut(p))
                .and_then(|p| p.events.get_mut(e))
                .ok_or(ModelError::UnknownElement)?
                .text = text;
            Ok(())
        }
        (Loc::Period(g, p), "events") => set_events(t, g, p, v),
        _ => Err(ModelError::Unsupported),
    }
}

/// Replace the events of a period with the lines of `v`. Lines equal to an existing event keep
/// its id; the rest are new.
fn set_events(t: &mut Timeline, g: Option<usize>, p: usize, v: &PropValue) -> Result<(), ModelError> {
    let lines: Vec<String> = match v {
        PropValue::Str(s) => s
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect(),
        PropValue::None => Vec::new(),
        _ => return invalid("Events are text, one per line."),
    };
    for l in &lines {
        check(event_problem(l))?;
    }
    let mut next = t.next_eid().0;
    let period = t
        .periods_mut(g)
        .and_then(|l| l.get_mut(p))
        .ok_or(ModelError::UnknownElement)?;
    let mut old = std::mem::take(&mut period.events);
    for (i, l) in lines.into_iter().enumerate() {
        let same = old.get(i).is_some_and(|e| e.text == l);
        if same {
            period.events.push(old[i].clone());
        } else {
            period.events.push(Event::new(ElementId(next), l));
            next += 1;
        }
    }
    old.clear();
    Ok(())
}

fn set_diagram(t: &mut Timeline, key: &str, v: &PropValue) -> Result<(), ModelError> {
    match key {
        "title" => {
            let text = match v {
                PropValue::Str(s) => flatten(s),
                PropValue::None => String::new(),
                _ => return invalid("The title is text."),
            };
            t.title = (!text.is_empty()).then(|| Title {
                text,
                ..t.title.clone().unwrap_or_default()
            });
            Ok(())
        }
        "accTitle" | "accDescr" => {
            let text = match v {
                PropValue::Str(s) => s.trim().to_owned(),
                PropValue::None => String::new(),
                _ => return invalid("The text is text."),
            };
            let mut all: Vec<String> = t.acc.iter().map(|a| a.text.clone()).collect();
            alp_mermaid_common::acc::set(&mut all, key, &text).map_err(|m| ModelError::Invalid(m.to_owned()))?;
            t.acc = all.into_iter().map(|text| super::model::Acc { text }).collect();
            Ok(())
        }
        "direction" => {
            t.direction = match v {
                PropValue::Str(s) if s.eq_ignore_ascii_case("TD") => Some(Dir::Td),
                PropValue::Str(s) if s.eq_ignore_ascii_case("LR") => None,
                PropValue::None => None,
                _ => return invalid("The direction is LR or TD."),
            };
            Ok(())
        }
        "disableMulticolor" => {
            t.disable_multicolor = match v {
                PropValue::Bool(b) => *b,
                PropValue::None => false,
                _ => return invalid("Disable multicolor is on or off."),
            };
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn reorder(t: &mut Timeline, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
    if before == Some(id) {
        return Ok(());
    }
    match t.locate(id).ok_or(ModelError::UnknownElement)? {
        Loc::Section(i) => {
            let target = match before {
                None => None,
                Some(b) => match t.locate(b) {
                    Some(Loc::Section(_)) => Some(b),
                    Some(_) => return invalid("A section goes before another section."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let s = t.sections.remove(i);
            let pos = target
                .and_then(|b| t.sections.iter().position(|x| x.eid == b))
                .unwrap_or(t.sections.len());
            t.sections.insert(pos, s);
            Ok(())
        }
        Loc::Period(g, i) => {
            let target = match before {
                None => None,
                Some(b) => match t.locate(b) {
                    Some(Loc::Period(..)) => Some(b),
                    Some(_) => return invalid("A time period goes before another time period."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let p = t.periods_mut(g).ok_or(ModelError::UnknownElement)?.remove(i);
            match target.and_then(|b| t.period_loc(b)) {
                Some((tg, ti)) => t
                    .periods_mut(tg)
                    .ok_or(ModelError::UnknownElement)?
                    .insert(ti, p),
                None => t.periods_mut(g).ok_or(ModelError::UnknownElement)?.push(p),
            }
            Ok(())
        }
        Loc::Event(g, pi, ei) => {
            let target = match before {
                None => None,
                Some(b) => match t.locate(b) {
                    Some(Loc::Event(..)) => Some(b),
                    Some(_) => return invalid("An event goes before another event."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let ev = take_event(t, g, pi, ei)?;
            match target.and_then(|b| t.locate(b)) {
                Some(Loc::Event(tg, tp, te)) => event_list(t, tg, tp)?.insert(te, ev),
                _ => event_list(t, g, pi)?.push(ev),
            }
            Ok(())
        }
    }
}

fn take_event(t: &mut Timeline, g: Option<usize>, p: usize, e: usize) -> Result<Event, ModelError> {
    let list = event_list(t, g, p)?;
    if e < list.len() {
        Ok(list.remove(e))
    } else {
        Err(ModelError::UnknownElement)
    }
}

fn event_list(t: &mut Timeline, g: Option<usize>, p: usize) -> Result<&mut Vec<Event>, ModelError> {
    t.periods_mut(g)
        .and_then(|l| l.get_mut(p))
        .map(|p| &mut p.events)
        .ok_or(ModelError::UnknownElement)
}

fn reparent(t: &mut Timeline, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    for id in ids {
        match t.locate(*id).ok_or(ModelError::UnknownElement)? {
            Loc::Section(_) => return Err(ModelError::Unsupported),
            Loc::Period(g, i) => {
                let dest = match parent {
                    None => None,
                    Some(p) => match t.locate(p) {
                        Some(Loc::Section(si)) => Some(si),
                        _ => return invalid("A time period goes into a section."),
                    },
                };
                let p = t.periods_mut(g).ok_or(ModelError::UnknownElement)?.remove(i);
                t.periods_mut(dest)
                    .ok_or(ModelError::UnknownElement)?
                    .push(p);
            }
            Loc::Event(g, pi, ei) => {
                let Some(dest) = parent.and_then(|p| t.period_loc(p)) else {
                    return invalid("An event goes under a time period.");
                };
                let ev = take_event(t, g, pi, ei)?;
                // The destination was located before the removal; find it again by id.
                let (dg, dp) = parent
                    .and_then(|p| t.period_loc(p))
                    .unwrap_or(dest);
                event_list(t, dg, dp)?.push(ev);
            }
        }
    }
    Ok(())
}

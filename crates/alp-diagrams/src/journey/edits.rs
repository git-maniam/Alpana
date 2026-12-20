//! `DiagramModel::apply` for User Journey: every command the palette, inspector and canvas
//! produce.
//!
//! A position travels as the `index` prop of `AddElement` (0-based within the container, past
//! the end means last) and the `lead` prop (the task goes before the first section). Moves use
//! `Reorder` (before a sibling, in any section for a task) and `Reparent` (end of a section, or
//! of the lead group for `None`). An actor is added by `AddElement` with the task as parent and
//! removed with `RemoveElements`; renaming one renames it in every task. `apply` is atomic: it
//! works on a copy.

use super::model::{Group, Journey, Loc, Section, Spans, Task, Title};
use super::model_impl::{default_group, score_text};
use super::syntax::{name_problem, single_line, split_actors, title_problem, valid_actor};
use alp_core::model::{ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;

type Props = [(PropKey, PropValue)];

fn invalid<T>(msg: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(msg.to_owned()))
}

/// Apply `cmd` to `j`, leaving `j` unchanged on error.
pub fn apply(j: &mut Journey, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = j.clone();
    run(&mut work, cmd)?;
    *j = work;
    Ok(())
}

fn run(j: &mut Journey, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            props,
            parent,
            ..
        } => add(j, kind, props, *parent)?,
        ModelCommand::RemoveElements { ids, .. } => remove(j, ids)?,
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_prop(j, *id, key, value)?;
            }
        }
        ModelCommand::SetDiagramProperty { key, value } => set_diagram(j, key, value)?,
        ModelCommand::Reorder { id, before } => reorder(j, *id, *before)?,
        ModelCommand::Reparent { ids, parent } => reparent(j, ids, *parent)?,
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                run(j, c)?;
            }
        }
        ModelCommand::Connect { .. } | ModelCommand::Reconnect { .. } => {
            return Err(ModelError::Unsupported)
        }
    }
    j.refresh_actors();
    Ok(())
}

fn prop<'a>(props: &'a Props, key: &str) -> Option<&'a PropValue> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// A name prop: one line, valid as a section or task name.
fn name_of(v: &PropValue) -> Result<String, ModelError> {
    let t = match v {
        PropValue::Str(s) => single_line(s),
        PropValue::Int(i) => i.to_string(),
        PropValue::Num(n) => n.to_string(),
        PropValue::None => String::new(),
        PropValue::Bool(_) => return invalid("Expected text."),
    };
    match name_problem(&t) {
        Some(m) => invalid(m),
        None => Ok(t),
    }
}

/// An actor list prop: `Me, Cat`; `None` clears it.
fn actors_of(v: &PropValue) -> Result<Vec<String>, ModelError> {
    match v {
        PropValue::None => Ok(Vec::new()),
        PropValue::Str(s) => {
            let list = split_actors(&single_line(s));
            if list.iter().all(|a| valid_actor(a)) {
                Ok(list)
            } else {
                invalid("An actor name cannot contain `:`, `#` or `;`.")
            }
        }
        _ => invalid("Actors are a comma separated list."),
    }
}

fn index_of(props: &Props, len: usize) -> usize {
    match prop(props, "index") {
        Some(PropValue::Int(i)) => usize::try_from(*i).map_or(len, |i| i.min(len)),
        _ => len,
    }
}

fn add(
    j: &mut Journey,
    kind: &ElementKind,
    props: &Props,
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let eid = j.next_eid();
    match kind.0.as_str() {
        "section" => {
            if parent.is_some() {
                return invalid("A section cannot be placed inside another element.");
            }
            let name = match prop(props, "label") {
                Some(v) => name_of(v)?,
                None => "New section".to_owned(),
            };
            let at = index_of(props, j.sections.len());
            j.sections.insert(
                at,
                Section {
                    eid,
                    name,
                    spans: Spans::default(),
                    tasks: Vec::new(),
                },
            );
            Ok(())
        }
        "task" => {
            let name = match prop(props, "label") {
                Some(v) => name_of(v)?,
                None => "New task".to_owned(),
            };
            let score = match prop(props, "score") {
                Some(v) => score_text(v)?,
                None => "3".to_owned(),
            };
            let actors = match prop(props, "actors") {
                Some(v) => actors_of(v)?,
                None => Vec::new(),
            };
            let group = match parent {
                Some(p) => match j.locate(p) {
                    Some(Loc::Section(si)) => Group::Section(si),
                    Some(Loc::Lead(_)) => Group::Lead,
                    Some(Loc::Task(si, _)) => Group::Section(si),
                    _ => return invalid("A task goes into a section."),
                },
                None if matches!(prop(props, "lead"), Some(PropValue::Bool(true))) => Group::Lead,
                None => default_group(j),
            };
            let tasks = j.group_tasks_mut(group).ok_or(ModelError::UnknownElement)?;
            let at = index_of(props, tasks.len());
            tasks.insert(at, Task::new(eid, name, score, actors));
            Ok(())
        }
        "actor" => {
            let name = match prop(props, "label") {
                Some(PropValue::Str(s)) => single_line(s),
                _ => "New actor".to_owned(),
            };
            if !valid_actor(&name) {
                return invalid("An actor name cannot contain `,`, `:`, `#` or `;`.");
            }
            let Some(task) = parent.and_then(|p| j.task_mut(p)) else {
                return invalid("Drop an actor onto a task.");
            };
            if task.actors.contains(&name) {
                return invalid("This task already has that actor.");
            }
            task.actors.push(name);
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn remove(j: &mut Journey, ids: &[ElementId]) -> Result<(), ModelError> {
    let mut gone_actors: Vec<String> = Vec::new();
    for id in ids {
        match j.locate(*id).ok_or(ModelError::UnknownElement)? {
            Loc::Actor(i) => gone_actors.push(j.actors[i].name.clone()),
            Loc::Section(_) | Loc::Lead(_) | Loc::Task(..) => {}
        }
    }
    j.sections.retain(|s| !ids.contains(&s.eid));
    j.lead.retain(|t| !ids.contains(&t.eid));
    for s in &mut j.sections {
        s.tasks.retain(|t| !ids.contains(&t.eid));
    }
    if !gone_actors.is_empty() {
        for g in groups(j) {
            if let Some(tasks) = j.group_tasks_mut(g) {
                for t in tasks {
                    t.actors.retain(|a| !gone_actors.contains(a));
                }
            }
        }
    }
    Ok(())
}

/// The lead group and every section, for walking all tasks mutably.
fn groups(j: &Journey) -> Vec<Group> {
    std::iter::once(Group::Lead)
        .chain((0..j.sections.len()).map(Group::Section))
        .collect()
}

fn set_prop(
    j: &mut Journey,
    eid: ElementId,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
    match j.locate(eid).ok_or(ModelError::UnknownElement)? {
        Loc::Section(si) => match key {
            "label" => {
                j.sections[si].name = name_of(value)?;
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        },
        Loc::Actor(i) => match key {
            "label" => {
                let new = match value {
                    PropValue::Str(s) => single_line(s),
                    _ => return invalid("An actor name is text."),
                };
                if !valid_actor(&new) {
                    return invalid("An actor name cannot contain `,`, `:`, `#` or `;`.");
                }
                let old = j.actors[i].name.clone();
                if old == new {
                    return Ok(());
                }
                for g in groups(j) {
                    if let Some(tasks) = j.group_tasks_mut(g) {
                        for t in tasks {
                            rename_actor(t, &old, &new);
                        }
                    }
                }
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        },
        Loc::Lead(_) | Loc::Task(..) => {
            let new_name = if key == "label" {
                Some(name_of(value)?)
            } else {
                None
            };
            let task = j.task_mut(eid).ok_or(ModelError::UnknownElement)?;
            match key {
                "label" => task.name = new_name.unwrap_or_default(),
                "score" => task.score = score_text(value)?,
                "actors" => task.actors = actors_of(value)?,
                _ => return Err(ModelError::Unsupported),
            }
            Ok(())
        }
    }
}

/// Rename `old` to `new` in one task; a name that would then appear twice keeps its first place.
fn rename_actor(t: &mut Task, old: &str, new: &str) {
    if !t.actors.iter().any(|a| a == old) {
        return;
    }
    let mut out: Vec<String> = Vec::with_capacity(t.actors.len());
    for a in &t.actors {
        let n = if a == old { new } else { a.as_str() };
        if n == new && out.iter().any(|x| x == new) {
            continue;
        }
        out.push(n.to_owned());
    }
    t.actors = out;
}

fn set_diagram(j: &mut Journey, key: &str, value: &PropValue) -> Result<(), ModelError> {
    if key == "accTitle" || key == "accDescr" {
        let text = match value {
            PropValue::Str(s) => s.trim().to_owned(),
            PropValue::None => String::new(),
            _ => return invalid("The text is text."),
        };
        return alp_mermaid_common::acc::set(&mut j.acc, key, &text).map_err(|m| ModelError::Invalid(m.to_owned()));
    }
    if key != "title" {
        return Err(ModelError::Unsupported);
    }
    let text = match value {
        PropValue::Str(s) => single_line(s),
        PropValue::None => String::new(),
        _ => return invalid("The title is text."),
    };
    if text.is_empty() {
        j.title = None;
        return Ok(());
    }
    if let Some(m) = title_problem(&text) {
        return invalid(m);
    }
    match &mut j.title {
        Some(t) => t.text = text,
        None => {
            j.title = Some(Title {
                text,
                spans: Spans::default(),
            });
        }
    }
    Ok(())
}

fn reorder(j: &mut Journey, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
    match j.locate(id).ok_or(ModelError::UnknownElement)? {
        Loc::Section(si) => {
            let target = match before {
                None => None,
                Some(t) if t == id => return Ok(()),
                Some(t) => match j.locate(t) {
                    Some(Loc::Section(_)) => Some(t),
                    Some(_) => return invalid("A section goes before another section."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let s = j.sections.remove(si);
            let pos = target
                .and_then(|t| j.sections.iter().position(|s| s.eid == t))
                .unwrap_or(j.sections.len());
            j.sections.insert(pos, s);
            Ok(())
        }
        Loc::Lead(_) | Loc::Task(..) => {
            let target = match before {
                None => None,
                Some(t) if t == id => return Ok(()),
                Some(t) => match j.locate(t) {
                    Some(Loc::Lead(_) | Loc::Task(..)) => Some(t),
                    Some(_) => return invalid("A task goes before another task."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let own = j.group_of(id).ok_or(ModelError::UnknownElement)?;
            let task = take_task(j, id).ok_or(ModelError::UnknownElement)?;
            let dest = target.and_then(|t| {
                let g = j.group_of(t)?;
                let at = j.group_tasks(g).iter().position(|x| x.eid == t)?;
                Some((g, at))
            });
            match dest {
                Some((g, at)) => {
                    j.group_tasks_mut(g)
                        .ok_or(ModelError::UnknownElement)?
                        .insert(at, task);
                }
                None => j
                    .group_tasks_mut(own)
                    .ok_or(ModelError::UnknownElement)?
                    .push(task),
            }
            Ok(())
        }
        Loc::Actor(_) => Err(ModelError::Unsupported),
    }
}

/// Remove task `id` from wherever it is and return it.
fn take_task(j: &mut Journey, id: ElementId) -> Option<Task> {
    match j.locate(id)? {
        Loc::Lead(i) => Some(j.lead.remove(i)),
        Loc::Task(s, t) => Some(j.sections.get_mut(s)?.tasks.remove(t)),
        Loc::Section(_) | Loc::Actor(_) => None,
    }
}

fn reparent(j: &mut Journey, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    let group = match parent {
        None => Group::Lead,
        Some(p) => match j.locate(p) {
            Some(Loc::Section(si)) => Group::Section(si),
            _ => return invalid("A task goes into a section."),
        },
    };
    for id in ids {
        match j.locate(*id).ok_or(ModelError::UnknownElement)? {
            Loc::Lead(_) | Loc::Task(..) => {}
            Loc::Section(_) => return invalid("A section cannot be placed inside another one."),
            Loc::Actor(_) => return Err(ModelError::Unsupported),
        }
        let task = take_task(j, *id).ok_or(ModelError::UnknownElement)?;
        // Removing a task never changes a section's index, so `group` stays valid.
        j.group_tasks_mut(group)
            .ok_or(ModelError::UnknownElement)?
            .push(task);
    }
    Ok(())
}

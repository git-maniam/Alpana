//! `DiagramModel::apply` for Kanban: every command the palette, inspector and canvas produce.
//!
//! A position travels as the `index` prop of `AddElement` (0-based within the container, past the
//! end means last). Moves use `Reorder` (before a sibling, in any column for a card) and
//! `Reparent` (end of a column). `apply` is atomic: it works on a copy.

use super::model::{Board, Column, Loc, Node};
use super::syntax::{
    single_line, valid_id, valid_title, META_ASSIGNED, META_LABEL, META_PRIORITY, META_TICKET,
    RESERVED,
};
use alp_core::model::{ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;

type Props = [(PropKey, PropValue)];

fn invalid<T>(msg: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(msg.to_owned()))
}

/// Apply `cmd` to `b`, leaving `b` unchanged on error.
pub fn apply(b: &mut Board, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = b.clone();
    run(&mut work, cmd)?;
    *b = work;
    Ok(())
}

fn run(b: &mut Board, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => add(b, kind, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, .. } => remove(b, ids),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_prop(b, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Reorder { id, before } => reorder(b, *id, *before),
        ModelCommand::Reparent { ids, parent } => reparent(b, ids, *parent),
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                run(b, c)?;
            }
            Ok(())
        }
        ModelCommand::Connect { .. }
        | ModelCommand::Reconnect { .. }
        | ModelCommand::SetDiagramProperty { .. } => Err(ModelError::Unsupported),
    }
}

/// A text prop: `None` for unset or empty, flattened to one line.
fn text_of(v: &PropValue) -> Result<Option<String>, ModelError> {
    match v {
        PropValue::None => Ok(None),
        PropValue::Str(s) => {
            let t = single_line(s);
            Ok((!t.is_empty()).then_some(t))
        }
        PropValue::Int(i) => Ok(Some(i.to_string())),
        PropValue::Num(n) => Ok(Some(n.to_string())),
        PropValue::Bool(_) => invalid("Expected text."),
    }
}

fn prop<'a>(props: &'a Props, key: &str) -> Option<&'a PropValue> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn title_of(v: &PropValue) -> Result<String, ModelError> {
    match text_of(v)? {
        Some(t) if valid_title(&t) => Ok(t),
        Some(_) => invalid("This title cannot hold both a double quote and a bracket."),
        None => invalid("A title cannot be empty."),
    }
}

fn index_of(props: &Props, len: usize) -> usize {
    match prop(props, "index") {
        Some(PropValue::Int(i)) => usize::try_from(*i).map_or(len, |i| i.min(len)),
        _ => len,
    }
}

fn add(
    b: &mut Board,
    kind: &ElementKind,
    hint: Option<&str>,
    props: &Props,
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let is_column = match kind.0.as_str() {
        "column" => true,
        "task" => false,
        _ => return Err(ModelError::Unsupported),
    };
    let label = match prop(props, "label") {
        Some(v) => title_of(v)?,
        None if is_column => "New column".to_owned(),
        None => "New task".to_owned(),
    };
    let eid = b.next_eid();
    let id = {
        let taken = b.ids_in_use();
        match hint.filter(|h| valid_id(h) && !taken.contains(h)) {
            Some(h) => h.to_owned(),
            None => fresh_id(
                if is_column { "col" } else { "task" },
                &|s| taken.contains(s),
                RESERVED,
            ),
        }
    };
    let mut node = Node::new(eid, Some(id), label);
    if is_column {
        if parent.is_some() {
            return invalid("A column cannot be placed inside another element.");
        }
        let at = index_of(props, b.columns.len());
        b.columns.insert(at, Column { node, tasks: Vec::new() });
        return Ok(());
    }
    for key in [META_ASSIGNED, META_TICKET, META_PRIORITY] {
        if let Some(v) = prop(props, key) {
            node.meta_set(key, text_of(v)?.as_deref());
        }
    }
    let ci = match parent {
        Some(p) => match b.locate(p) {
            Some(Loc::Column(c)) => c,
            _ => return invalid("A task goes into a column."),
        },
        None => match b.columns.len().checked_sub(1) {
            Some(c) => c,
            None => return invalid("Add a column first."),
        },
    };
    let tasks = &mut b.columns[ci].tasks;
    let at = index_of(props, tasks.len());
    tasks.insert(at, node);
    Ok(())
}

fn remove(b: &mut Board, ids: &[ElementId]) -> Result<(), ModelError> {
    let mut locs = Vec::new();
    for id in ids {
        locs.push(b.locate(*id).ok_or(ModelError::UnknownElement)?);
    }
    let gone_cols: Vec<ElementId> = locs
        .iter()
        .filter_map(|l| match l {
            Loc::Column(c) => Some(b.columns[*c].node.eid),
            Loc::Task(..) => None,
        })
        .collect();
    b.columns.retain(|c| !gone_cols.contains(&c.node.eid));
    for c in &mut b.columns {
        c.tasks.retain(|t| !ids.contains(&t.eid));
    }
    Ok(())
}

fn id_taken(b: &Board, loc: Loc, id: &str) -> bool {
    b.nodes().any(|(l, n)| {
        n.id.as_deref() == Some(id)
            && l != loc
            && matches!(l, Loc::Column(_)) == matches!(loc, Loc::Column(_))
    })
}

fn set_prop(b: &mut Board, eid: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
    let loc = b.locate(eid).ok_or(ModelError::UnknownElement)?;
    match key {
        "id" => {
            let new = text_of(value)?;
            if let Some(n) = &new {
                if !valid_id(n) {
                    return invalid("This id cannot be written in a Kanban diagram.");
                }
                if id_taken(b, loc, n) {
                    return invalid("Another element already uses this id.");
                }
            }
            let node = b.at_mut(loc).ok_or(ModelError::UnknownElement)?;
            if node.id == new {
                return Ok(());
            }
            if node.title.is_none() {
                // A bare node's title is its id: keep it as the title.
                node.title = node.id.clone();
            }
            node.id = new;
            Ok(())
        }
        "label" => {
            let title = title_of(value)?;
            let node = b.at_mut(loc).ok_or(ModelError::UnknownElement)?;
            if node.meta_get(META_LABEL).is_some() {
                node.meta_set(META_LABEL, Some(&title));
            } else {
                node.title = Some(title);
            }
            Ok(())
        }
        META_ASSIGNED | META_TICKET | META_PRIORITY => {
            if matches!(loc, Loc::Column(_)) {
                return Err(ModelError::Unsupported);
            }
            let v = text_of(value)?;
            let node = b.at_mut(loc).ok_or(ModelError::UnknownElement)?;
            node.meta_set(key, v.as_deref());
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn reorder(b: &mut Board, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
    match b.locate(id).ok_or(ModelError::UnknownElement)? {
        Loc::Column(ci) => {
            let at = match before {
                None => None,
                Some(t) if t == id => return Ok(()),
                Some(t) => match b.locate(t) {
                    Some(Loc::Column(_)) => Some(t),
                    Some(Loc::Task(..)) => return invalid("A column goes before another column."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let col = b.columns.remove(ci);
            let pos = at
                .and_then(|t| b.columns.iter().position(|c| c.node.eid == t))
                .unwrap_or(b.columns.len());
            b.columns.insert(pos, col);
            Ok(())
        }
        Loc::Task(ci, ti) => {
            let target = match before {
                None => None,
                Some(t) if t == id => return Ok(()),
                Some(t) => match b.locate(t) {
                    Some(Loc::Task(..)) => Some(t),
                    Some(Loc::Column(_)) => return invalid("A task goes before another task."),
                    None => return Err(ModelError::UnknownElement),
                },
            };
            let task = b.columns[ci].tasks.remove(ti);
            match target.and_then(|t| b.locate(t)) {
                Some(Loc::Task(c, p)) => b.columns[c].tasks.insert(p, task),
                _ => b.columns[ci].tasks.push(task),
            }
            Ok(())
        }
    }
}

fn reparent(b: &mut Board, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    let Some(p) = parent else {
        return invalid("A task needs a column.");
    };
    if !matches!(b.locate(p), Some(Loc::Column(_))) {
        return invalid("A task goes into a column.");
    }
    for id in ids {
        let Some(Loc::Task(ci, ti)) = b.locate(*id) else {
            return Err(ModelError::Unsupported);
        };
        let task = b.columns[ci].tasks.remove(ti);
        let Some(Loc::Column(dest)) = b.locate(p) else {
            return Err(ModelError::UnknownElement);
        };
        b.columns[dest].tasks.push(task);
    }
    Ok(())
}

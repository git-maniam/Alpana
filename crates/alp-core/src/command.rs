use crate::doc::{Doc, ElementId, Shape};
use kurbo::Rect;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CmdError {
    #[error("unknown element {0:?}")]
    UnknownElement(ElementId),
    #[error("element {0:?} already exists")]
    Duplicate(ElementId),
    #[error("z-index {0} out of range")]
    BadIndex(usize),
}

/// A serializable document edit. `apply` returns the inverse command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Append shapes on top.
    Add(Vec<Shape>),
    Remove(Vec<ElementId>),
    /// Re-insert shapes at their z-indices (ascending).
    Restore(Vec<(usize, Shape)>),
    /// Move and resize.
    SetRects(Vec<(ElementId, Rect)>),
    SetLabel(ElementId, String),
    Batch(Vec<Command>),
}

impl Command {
    pub fn apply(self, doc: &mut Doc) -> Result<Command, CmdError> {
        match self {
            Command::Batch(cmds) => apply_batch(cmds, doc),
            single => {
                // Validate first so a failing single command never half-applies.
                let inv = apply_single(single, doc)?;
                doc.touch();
                Ok(inv)
            }
        }
    }
}

fn apply_batch(cmds: Vec<Command>, doc: &mut Doc) -> Result<Command, CmdError> {
    let mut inverses: Vec<Command> = Vec::with_capacity(cmds.len());
    for c in cmds {
        let res = match c {
            Command::Batch(inner) => apply_batch(inner, doc),
            s => apply_single(s, doc).inspect(|_| doc.touch()),
        };
        match res {
            Ok(inv) => inverses.push(inv),
            Err(e) => {
                // Roll back what already applied, newest first.
                for inv in inverses.into_iter().rev() {
                    let _ = inv.apply(doc);
                }
                return Err(e);
            }
        }
    }
    inverses.reverse();
    Ok(Command::Batch(inverses))
}

fn apply_single(cmd: Command, doc: &mut Doc) -> Result<Command, CmdError> {
    match cmd {
        Command::Add(shapes) => {
            let mut seen = std::collections::HashSet::new();
            for s in &shapes {
                if doc.get(s.id).is_some() || !seen.insert(s.id) {
                    return Err(CmdError::Duplicate(s.id));
                }
            }
            let ids = shapes.iter().map(|s| s.id).collect();
            for s in shapes {
                doc.note_id(s.id);
                doc.map_mut().insert(s.id, s);
            }
            Ok(Command::Remove(ids))
        }
        Command::Remove(ids) => {
            let mut found = Vec::with_capacity(ids.len());
            for id in &ids {
                let i = doc.index_of(*id).ok_or(CmdError::UnknownElement(*id))?;
                if found.iter().any(|(j, _)| *j == i) {
                    return Err(CmdError::UnknownElement(*id));
                }
                found.push((i, *id));
            }
            found.sort_by_key(|(i, _)| *i);
            let mut restored = Vec::with_capacity(found.len());
            // Remove from the back so earlier indices stay valid.
            for (i, id) in found.into_iter().rev() {
                let (_, shape) = doc
                    .map_mut()
                    .shift_remove_index(i)
                    .expect("index checked above");
                debug_assert_eq!(shape.id, id);
                restored.push((i, shape));
            }
            restored.reverse();
            Ok(Command::Restore(restored))
        }
        Command::Restore(items) => {
            for (i, s) in &items {
                if doc.get(s.id).is_some() {
                    return Err(CmdError::Duplicate(s.id));
                }
                if *i > doc.len() + items.len() {
                    return Err(CmdError::BadIndex(*i));
                }
            }
            let ids = items.iter().map(|(_, s)| s.id).collect();
            for (i, s) in items {
                doc.note_id(s.id);
                let i = i.min(doc.len());
                doc.map_mut().shift_insert(i, s.id, s);
            }
            Ok(Command::Remove(ids))
        }
        Command::SetRects(rects) => {
            for (id, _) in &rects {
                doc.get(*id).ok_or(CmdError::UnknownElement(*id))?;
            }
            let mut old = Vec::with_capacity(rects.len());
            for (id, r) in rects {
                let s = doc.map_mut().get_mut(&id).expect("checked above");
                old.push((id, s.rect));
                s.rect = r;
            }
            // Undo must restore in reverse so repeated ids end at their original rect.
            old.reverse();
            Ok(Command::SetRects(old))
        }
        Command::SetLabel(id, label) => {
            let s = doc
                .map_mut()
                .get_mut(&id)
                .ok_or(CmdError::UnknownElement(id))?;
            let old = std::mem::replace(&mut s.label, label);
            Ok(Command::SetLabel(id, old))
        }
        Command::Batch(_) => unreachable!("handled by apply"),
    }
}

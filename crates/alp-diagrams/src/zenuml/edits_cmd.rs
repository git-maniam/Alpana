//! `apply`, part two: removing, changing properties and reordering.

use super::edits::{clean_line, invalid};
use super::model::{Assign, BranchWord, Item, ItemKind, Zenuml};
use super::stmt::split_signature;
use super::syntax::{is_fragment, is_plain_name, needs_cond, takes_cond, unquote, written_name};
use alp_core::model::{ModelError, PropValue};
use alp_core::ElementId;
use std::collections::HashSet;

fn text_of(v: &PropValue) -> Result<&str, ModelError> {
    match v {
        PropValue::Str(s) => Ok(s),
        PropValue::None => Ok(""),
        _ => Err(ModelError::Invalid("Expected a text value.".to_owned())),
    }
}

impl Zenuml {
    // ---- remove ------------------------------------------------------------------------------

    pub(super) fn remove(&mut self, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
        let mut drop_items: HashSet<usize> = HashSet::new();
        let mut gone: Vec<String> = Vec::new();
        for id in ids {
            if let Some(p) = self.participant_by_eid(*id) {
                if self.participants[p].is_starter() {
                    return invalid("The implicit caller is not a participant you can delete.");
                }
                gone.push(self.participants[p].name.clone());
            } else if let Some(i) = self.item_by_eid(*id) {
                self.mark_removed(i, keep_children, &mut drop_items)?;
            } else {
                return Err(ModelError::UnknownElement);
            }
        }
        if !gone.is_empty() {
            let eff = self.eff_names();
            for (i, it) in self.items.iter().enumerate() {
                let hit = match &it.kind {
                    ItemKind::Decl(d) => gone.contains(&d.name),
                    _ => eff[i].as_ref().is_some_and(|(f, t)| gone.contains(f) || gone.contains(t)),
                };
                if hit && !drop_items.contains(&i) {
                    if it.opens() && !matches!(it.kind, ItemKind::Open(_)) {
                        let last = self.block_last(i);
                        drop_items.extend(i..=last);
                    } else {
                        drop_items.insert(i);
                    }
                }
            }
        }
        let items = std::mem::take(&mut self.items);
        self.items = items
            .into_iter()
            .enumerate()
            .filter_map(|(i, it)| (!drop_items.contains(&i)).then_some(it))
            .collect();
        // A fragment left empty by the removal is kept: it is still a valid block.
        Ok(())
    }

    /// Add to `out` the items that go when the statement at `i` is deleted.
    fn mark_removed(&self, i: usize, keep_children: bool, out: &mut HashSet<usize>) -> Result<(), ModelError> {
        match &self.items[i].kind {
            ItemKind::Open(_) => {
                let close = self.close_of(i).ok_or(ModelError::UnknownElement)?;
                let mut depth = 0usize;
                for (k, it) in self.items.iter().enumerate().take(close + 1).skip(i) {
                    let own = if it.opens() {
                        depth += 1;
                        depth == 1
                    } else if matches!(it.kind, ItemKind::Close) {
                        let d = depth;
                        depth = depth.saturating_sub(1);
                        d == 1
                    } else {
                        matches!(it.kind, ItemKind::Branch(_)) && depth == 1
                    };
                    if !keep_children || own {
                        out.insert(k);
                    }
                }
            }
            ItemKind::Sync(_) | ItemKind::Create(_) if self.items[i].opens() => {
                if keep_children {
                    return invalid("The statements inside a message are sent by its receiver: delete them together with it.");
                }
                let close = self.close_of(i).ok_or(ModelError::UnknownElement)?;
                out.extend(i..=close);
            }
            ItemKind::Branch(_) => {
                // The branch and its body, up to the next branch or the end of the block.
                let mut depth = 0usize;
                out.insert(i);
                for (k, it) in self.items.iter().enumerate().skip(i + 1) {
                    if depth == 0 && matches!(it.kind, ItemKind::Branch(_) | ItemKind::Close) {
                        break;
                    }
                    if it.opens() {
                        depth += 1;
                    } else if matches!(it.kind, ItemKind::Close) {
                        depth = depth.saturating_sub(1);
                    }
                    out.insert(k);
                }
            }
            _ => {
                out.insert(i);
            }
        }
        Ok(())
    }

    // ---- properties --------------------------------------------------------------------------

    pub(super) fn set_property(&mut self, id: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
        if let Some(p) = self.participant_by_eid(id) {
            return self.set_participant(p, key, value);
        }
        let i = self.item_by_eid(id).ok_or(ModelError::UnknownElement)?;
        if key == "slot" {
            let PropValue::Int(g) = value else {
                return invalid("Expected a position.");
            };
            let gap = usize::try_from(*g).map_err(|_| ModelError::Invalid("Bad position.".to_owned()))?;
            return self.move_block(i, gap);
        }
        self.set_item_property(i, key, value)
    }

    fn set_participant(&mut self, p: usize, key: &str, value: &PropValue) -> Result<(), ModelError> {
        let name = self.participants[p].name.clone();
        if self.participants[p].is_starter() {
            return invalid("The implicit caller has no properties.");
        }
        match key {
            "label" | "alias" => {
                let t = clean_line(text_of(value)?);
                let alias = (!t.is_empty() && unquote(&name) != t).then(|| written_name(&t));
                self.ensure_decl(&name);
                self.edit_decl(&name, |d| d.alias = alias);
                Ok(())
            }
            "type" => {
                let t = text_of(value)?.trim().to_owned();
                if !t.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return invalid("An annotator is a single word.");
                }
                let annot = (!t.is_empty() && t != "participant").then_some(t);
                self.ensure_decl(&name);
                self.edit_decl(&name, |d| d.annot = annot);
                Ok(())
            }
            "stereotype" => {
                let t = clean_line(match value {
                    PropValue::None => "",
                    v => text_of(v)?,
                });
                let t = t.trim_start_matches("<<").trim_end_matches(">>").trim().to_owned();
                if t.contains(['<', '>']) {
                    return invalid("A stereotype cannot contain `<` or `>`.");
                }
                self.ensure_decl(&name);
                self.edit_decl(&name, |d| d.stereo = (!t.is_empty()).then(|| format!("<<{t}>>")));
                Ok(())
            }
            "width" => {
                let w = match value {
                    PropValue::None => String::new(),
                    PropValue::Int(n) if *n > 0 && *n < 100_000 => n.to_string(),
                    PropValue::Str(t) => t.trim().to_owned(),
                    _ => return invalid("The width is a number of pixels."),
                };
                if !w.chars().all(|c| c.is_ascii_digit()) || w.starts_with('0') {
                    return invalid("The width is a number of pixels.");
                }
                self.ensure_decl(&name);
                self.edit_decl(&name, |d| d.width = (!w.is_empty()).then_some(w));
                Ok(())
            }
            "id" | "name" => {
                let new = clean_line(text_of(value)?);
                if new.is_empty() {
                    return invalid("A participant needs a name.");
                }
                let new = written_name(&new);
                if new == name {
                    return Ok(());
                }
                if self.find(&new).is_some() {
                    return invalid("Another participant already has that name.");
                }
                self.rename(&name, &new);
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        }
    }

    fn edit_decl(&mut self, name: &str, f: impl FnOnce(&mut super::model::Decl)) {
        for it in &mut self.items {
            if let ItemKind::Decl(d) = &mut it.kind {
                if d.name == name {
                    f(d);
                    return;
                }
            }
        }
    }

    /// Rename a participant everywhere it is written.
    fn rename(&mut self, old: &str, new: &str) {
        let fix = |s: &mut String| {
            if s == old {
                *s = new.to_owned();
            }
        };
        let fix_opt = |s: &mut Option<String>| {
            if let Some(s) = s {
                if s == old {
                    *s = new.to_owned();
                }
            }
        };
        for it in &mut self.items {
            match &mut it.kind {
                ItemKind::Decl(d) => fix(&mut d.name),
                ItemKind::Sync(s) => {
                    fix_opt(&mut s.from);
                    fix_opt(&mut s.to);
                }
                ItemKind::Async(a) => {
                    fix_opt(&mut a.from);
                    fix(&mut a.to);
                }
                ItemKind::Create(c) => fix(&mut c.name),
                _ => {}
            }
        }
    }

    fn set_item_property(&mut self, i: usize, key: &str, value: &PropValue) -> Result<(), ModelError> {
        let t = text_of(value)?.to_owned();
        match key {
            "from" | "to" => return self.set_end(i, key == "from", &t),
            "type" if matches!(self.items[i].kind, ItemKind::Open(_)) => return self.set_fragment_type(i, &t),
            _ => {}
        }
        let line = clean_line(&t);
        if key == "assign" && !line.is_empty() && !is_plain_name(&line) {
            return invalid("A variable is a plain name: letters, digits and `_`.");
        }
        if key == "assign_type" {
            if !line.is_empty() && !is_plain_name(&line) {
                return invalid("A type is a plain name: letters, digits and `_`.");
            }
            let slot = match &mut self.items[i].kind {
                ItemKind::Sync(m) => &mut m.assign,
                ItemKind::Create(c) => &mut c.assign,
                _ => return Err(ModelError::Unsupported),
            };
            let Some(a) = slot.as_mut() else {
                return invalid("Set the assigned variable first.");
            };
            a.ty = (!line.is_empty()).then_some(line);
            return Ok(());
        }
        match (&mut self.items[i].kind, key) {
            (ItemKind::Sync(m), "label") => {
                if line.is_empty() {
                    return invalid("A message needs a method name.");
                }
                let (method, args) = split_signature(&line);
                m.method = method;
                m.args = args;
            }
            (ItemKind::Sync(m), "method") => {
                if line.is_empty() {
                    return invalid("A message needs a method name.");
                }
                m.method = split_signature(&line).0;
            }
            (ItemKind::Sync(m), "args") => m.args = Some(line),
            (ItemKind::Create(c), "label" | "args") => c.args = (!line.is_empty()).then_some(line),
            (ItemKind::Sync(m), "assign") => m.assign = assign_from(&line, m.assign.take()),
            (ItemKind::Create(c), "assign") => c.assign = assign_from(&line, c.assign.take()),
            (ItemKind::Async(a), "label") => a.text = line,
            (ItemKind::Return(r), "label") => r.expr = line,
            (ItemKind::Open(f), "label") if takes_cond(&f.kw) => {
                if line.is_empty() && needs_cond(&f.kw) {
                    return invalid("This block needs a condition.");
                }
                f.cond = Some(line);
            }
            (ItemKind::Branch(b), "label") if b.word.needs_cond() || b.word == BranchWord::Catch => {
                if line.is_empty() && b.word.needs_cond() {
                    return invalid("`else if` needs a condition.");
                }
                b.cond = (!line.is_empty()).then_some(line);
            }
            _ => return Err(ModelError::Unsupported),
        }
        // A call on the sender itself must keep its parentheses, or it reads as a participant.
        if let ItemKind::Sync(m) = &mut self.items[i].kind {
            if m.to.is_none() && m.args.is_none() {
                m.args = Some(String::new());
            }
        }
        Ok(())
    }

    /// Set the explicit sender or the receiver of a sync or async message.
    fn set_end(&mut self, i: usize, from: bool, name: &str) -> Result<(), ModelError> {
        let name = clean_line(name);
        let written = (!name.is_empty()).then(|| written_name(&name));
        match &mut self.items[i].kind {
            ItemKind::Sync(s) if from => s.from = written,
            ItemKind::Sync(s) => {
                s.to = written;
                if s.to.is_none() && s.args.is_none() {
                    s.args = Some(String::new());
                }
            }
            ItemKind::Async(a) if from => a.from = written,
            ItemKind::Async(a) => a.to = written.ok_or_else(|| ModelError::Invalid("An async message needs a receiver.".to_owned()))?,
            _ => return invalid("The ends of this statement follow from where it is written."),
        }
        Ok(())
    }

    fn set_fragment_type(&mut self, i: usize, kw: &str) -> Result<(), ModelError> {
        if !is_fragment(kw) {
            return invalid("Unknown block type.");
        }
        if let ItemKind::Open(f) = &mut self.items[i].kind {
            f.kw = kw.to_owned();
            if !takes_cond(kw) {
                f.cond = None;
            } else if f.cond.as_deref().is_none_or(str::is_empty) && needs_cond(kw) {
                f.cond = Some("condition".to_owned());
            } else if f.cond.is_none() {
                f.cond = Some(String::new());
            }
        }
        Ok(())
    }

    // ---- reorder -----------------------------------------------------------------------------

    pub(super) fn reorder(&mut self, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
        if self.participant_by_eid(id).is_some() {
            return invalid("Participants are ordered by their first mention: move a declaration in the code.");
        }
        let i = self.item_by_eid(id).ok_or(ModelError::UnknownElement)?;
        let target = match before {
            Some(b) => self.item_by_eid(b).ok_or(ModelError::UnknownElement)?,
            None => self.end_of_scope(i),
        };
        self.move_block(i, target)
    }

    /// Move the statement at `i` (a whole block for a message or fragment with one) so it sits
    /// before the item that is at `gap` now.
    pub(super) fn move_block(&mut self, i: usize, gap: usize) -> Result<(), ModelError> {
        if matches!(self.items[i].kind, ItemKind::Branch(_)) {
            return invalid("A branch cannot be moved on its own.");
        }
        let last = self.block_last(i);
        let gap = gap.min(self.items.len()).max(self.head_end());
        if gap == i || gap == last + 1 {
            return Ok(());
        }
        if gap > i && gap <= last {
            return invalid("An element cannot be moved into itself.");
        }
        let old_ctx = self.context_at(i);
        let block: Vec<Item> = self.items.drain(i..=last).collect();
        let n = block.len();
        let at = if gap > last { gap - n } else { gap };
        let new_ctx = self.context_at(at);
        let bad = old_ctx != new_ctx && depends_on_context(&block);
        self.items.splice(at..at, block);
        if bad {
            let block: Vec<Item> = self.items.drain(at..at + n).collect();
            self.items.splice(i..i, block);
            return invalid("This statement is sent by the receiver of its block, so it cannot move to a block with another receiver.");
        }
        Ok(())
    }

    /// The gap at the end of the block that holds item `i` (its `Close`, or the end of the list).
    fn end_of_scope(&self, i: usize) -> usize {
        match self.scopes().get(i).copied().flatten() {
            Some(open) => self.close_of(open).unwrap_or(self.items.len()),
            None => self.items.len(),
        }
    }
}

/// True when a moved block has a statement whose sender is the receiver of the block it sits
/// in: it would be sent by someone else after the move.
fn depends_on_context(block: &[Item]) -> bool {
    let mut stack: Vec<bool> = Vec::new();
    let mut in_message = 0usize;
    for it in block {
        if matches!(it.kind, ItemKind::Close) {
            if stack.pop() == Some(true) {
                in_message = in_message.saturating_sub(1);
            }
            continue;
        }
        if in_message == 0 {
            let dependent = match &it.kind {
                ItemKind::Sync(s) => s.from.is_none(),
                ItemKind::Async(a) => a.from.is_none(),
                ItemKind::Create(_) | ItemKind::Return(_) => true,
                _ => false,
            };
            if dependent {
                return true;
            }
        }
        if it.opens() {
            let message_block = !matches!(it.kind, ItemKind::Open(_));
            stack.push(message_block);
            if message_block {
                in_message += 1;
            }
        }
    }
    false
}

/// The assignment after setting the variable text: empty removes it, the type is kept.
fn assign_from(text: &str, old: Option<Assign>) -> Option<Assign> {
    (!text.is_empty()).then(|| Assign {
        ty: old.and_then(|a| a.ty),
        var: text.to_owned(),
    })
}

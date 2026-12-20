//! `apply`, part two: removing, changing properties and reordering.

use super::edits::{clean_text, is_new_id};
use super::model::{Act, Item, ItemKind, Place, Sequence};
use super::model_impl::{act_from, place_from};
use super::syntax::{arrow_by_token, branch_word, FRAGMENTS, PTYPES};
use alp_core::model::{ModelError, PropValue};
use alp_core::ElementId;
use std::collections::HashSet;

fn invalid<T>(why: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(why.to_owned()))
}

fn text_of(v: &PropValue) -> Result<&str, ModelError> {
    match v {
        PropValue::Str(s) => Ok(s),
        PropValue::None => Ok(""),
        _ => Err(ModelError::Invalid("Expected a text value.".to_owned())),
    }
}

impl Sequence {
    // ---- remove ----------------------------------------------------------------------------

    pub(super) fn remove(&mut self, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
        let mut drop_items: HashSet<usize> = HashSet::new();
        let mut drop_participants: Vec<usize> = Vec::new();
        for id in ids {
            if let Some(p) = self.participant_by_eid(*id) {
                drop_participants.push(p);
            } else if let Some(b) = self.box_by_eid(*id) {
                for (i, it) in self.items.iter().enumerate() {
                    if matches!(it.kind, ItemKind::BoxOpen(x) if x == b) {
                        drop_items.insert(i);
                        if let Some(c) = self.close_of(i) {
                            drop_items.insert(c);
                        }
                    }
                }
            } else if let Some(i) = self.item_by_eid(*id) {
                match &self.items[i].kind {
                    ItemKind::Open(_) => {
                        let close = self.close_of(i).ok_or(ModelError::UnknownElement)?;
                        let mut depth = 0usize;
                        #[allow(clippy::needless_range_loop)]
                        for k in i..=close {
                            let own = match &self.items[k].kind {
                                ItemKind::Open(_) => {
                                    depth += 1;
                                    depth == 1
                                }
                                ItemKind::Close => {
                                    let d = depth;
                                    depth = depth.saturating_sub(1);
                                    d == 1
                                }
                                ItemKind::Branch(_) => depth == 1,
                                _ => false,
                            };
                            if !keep_children || own {
                                drop_items.insert(k);
                            }
                        }
                    }
                    _ => {
                        drop_items.insert(i);
                        self.release_pair(i, &mut drop_items);
                    }
                }
            } else {
                return Err(ModelError::UnknownElement);
            }
        }
        for p in &drop_participants {
            for (i, it) in self.items.iter().enumerate() {
                if it.mentions().contains(p)
                    || matches!(&it.kind, ItemKind::Destroy { p: q, .. }
                        | ItemKind::Activate { p: q, .. }
                        | ItemKind::Deactivate { p: q, .. } if q == p)
                {
                    drop_items.insert(i);
                    if matches!(it.kind, ItemKind::Message(_)) {
                        self.release_pair(i, &mut drop_items);
                    }
                }
            }
        }
        // A `create` whose message goes becomes a plain declaration.
        let converted: Vec<usize> = drop_items
            .iter()
            .copied()
            .filter(|i| matches!(self.items[*i].kind, ItemKind::Create(_)))
            .collect();
        let items = std::mem::take(&mut self.items);
        self.items = items
            .into_iter()
            .enumerate()
            .filter_map(|(i, mut it)| {
                if converted.contains(&i) {
                    // Only the `create` of a surviving participant is kept, as a declaration.
                    if let ItemKind::Create(d) = it.kind {
                        if drop_participants.contains(&d.p) {
                            return None;
                        }
                        it.kind = ItemKind::Decl(d);
                        it.span = 0..0;
                        it.node = None;
                        return Some(it);
                    }
                }
                (!drop_items.contains(&i)).then_some(it)
            })
            .collect();
        self.prune();
        Ok(())
    }

    /// When the message at `i` is the one a `create` or `destroy` waits for, take that line along
    /// (a `destroy`) or turn it into a plain declaration (a `create`).
    fn release_pair(&self, i: usize, drop_items: &mut HashSet<usize>) {
        if !self.resolves_pair(i) {
            return;
        }
        for k in (0..i).rev() {
            match &self.items[k].kind {
                ItemKind::Destroy { .. } => {
                    drop_items.insert(k);
                    break;
                }
                ItemKind::Create(_) => {
                    drop_items.insert(k);
                    break;
                }
                ItemKind::Message(_) => break,
                _ => {}
            }
        }
    }

    // ---- properties --------------------------------------------------------------------------

    pub(super) fn set_property(&mut self, id: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
        if let Some(p) = self.participant_by_eid(id) {
            return self.set_participant(p, key, value);
        }
        if let Some(b) = self.box_by_eid(id) {
            let t = text_of(value)?;
            return match key {
                "label" => {
                    let label = clean_text(t);
                    let color = self.boxes[b].color.clone();
                    self.check_box_label(color.as_deref(), &label)?;
                    self.boxes[b].label = label;
                    Ok(())
                }
                "color" => {
                    let c = t.trim();
                    let label = self.boxes[b].label.clone();
                    let color = (!c.is_empty()).then(|| c.to_owned());
                    if let Some(c) = &color {
                        if super::syntax::split_box_text(c).0 != Some(c.as_str()) {
                            return invalid("That is not a CSS colour.");
                        }
                    }
                    self.check_box_label(color.as_deref(), &label)?;
                    self.boxes[b].color = color;
                    Ok(())
                }
                _ => Err(ModelError::Unsupported),
            };
        }
        let i = self.item_by_eid(id).ok_or(ModelError::UnknownElement)?;
        self.set_item_property(i, key, value)
    }

    /// A box label must not start with a word Mermaid would read as the colour.
    fn check_box_label(&self, color: Option<&str>, label: &str) -> Result<(), ModelError> {
        if color.is_none() && super::syntax::split_box_text(label).0.is_some() {
            return invalid("A label that starts with a colour name needs a colour first.");
        }
        Ok(())
    }

    fn set_participant(&mut self, p: usize, key: &str, value: &PropValue) -> Result<(), ModelError> {
        match key {
            "label" | "alias" => {
                let t = clean_text(text_of(value)?);
                let id = self.participants[p].id.clone();
                let alias = (!t.is_empty() && t != id).then_some(t);
                if alias.is_some() && id.contains(char::is_whitespace) {
                    return invalid("A participant whose id has spaces cannot have an alias.");
                }
                self.participants[p].alias = alias;
                self.ensure_decl(p);
                Ok(())
            }
            "type" => {
                let t = text_of(value)?;
                let part = &self.participants[p];
                if part.id.contains(char::is_whitespace) && t != "participant" && t != "actor" {
                    return invalid("A participant whose id has spaces cannot have a type.");
                }
                let part = &mut self.participants[p];
                match t {
                    "participant" => (part.actor, part.ptype) = (false, None),
                    "actor" => (part.actor, part.ptype) = (true, None),
                    t if PTYPES.contains(&t) => (part.actor, part.ptype) = (false, Some(t.to_owned())),
                    _ => return invalid("Unknown participant type."),
                }
                self.ensure_decl(p);
                Ok(())
            }
            "box" => self.set_box(p, value),
            "id" => {
                let new = text_of(value)?.trim();
                if new == self.participants[p].id {
                    return Ok(());
                }
                if !is_new_id(new) {
                    return invalid("An id is letters, digits and `_`, and not a Mermaid keyword.");
                }
                if self.find(new).is_some() {
                    return invalid("Another participant already has that id.");
                }
                self.participants[p].id = new.to_owned();
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        }
    }

    fn set_item_property(&mut self, i: usize, key: &str, value: &PropValue) -> Result<(), ModelError> {
        if key == "slot" || key == "end_slot" {
            let PropValue::Int(g) = value else {
                return invalid("Expected a position.");
            };
            let gap = usize::try_from(*g).map_err(|_| ModelError::Invalid("Bad position.".to_owned()))?;
            return if key == "slot" { self.move_block(i, gap) } else { self.move_end(i, gap) };
        }
        let is_message = matches!(self.items[i].kind, ItemKind::Message(_));
        if is_message && (key == "from" || key == "to") {
            let name = text_of(value)?.to_owned();
            let p = self.find(&name).ok_or(ModelError::UnknownElement)?;
            if self.resolves_pair(i) {
                return invalid("This message creates or destroys a participant.");
            }
            if let ItemKind::Message(m) = &mut self.items[i].kind {
                if key == "from" {
                    m.from = p;
                } else {
                    m.to = p;
                }
            }
            return Ok(());
        }
        if matches!(self.items[i].kind, ItemKind::Note(_))
            && matches!(key, "placement" | "participant" | "participant2")
        {
            let t = text_of(value)?.to_owned();
            return self.set_note_target(i, key, &t);
        }
        if matches!(self.items[i].kind, ItemKind::Open(_)) && key == "type" {
            let t = text_of(value)?.to_owned();
            return self.set_fragment_type(i, &t);
        }
        match (&mut self.items[i].kind, key) {
            (ItemKind::Message(m), "label") => m.text = clean_text(text_of(value)?),
            (ItemKind::Message(m), "arrow") => {
                m.arrow = arrow_by_token(text_of(value)?)
                    .ok_or_else(|| ModelError::Invalid("Unknown arrow.".to_owned()))?;
            }
            (ItemKind::Message(m), "activate") => {
                let act = act_from(text_of(value)?)
                    .ok_or_else(|| ModelError::Invalid("Expected +, - or nothing.".to_owned()))?;
                if act != Act::None && (m.from_c || m.to_c) {
                    return invalid("`+` and `-` cannot be combined with a central connection.");
                }
                m.act = act;
            }
            (ItemKind::Message(m), k @ ("from_central" | "to_central")) => {
                let PropValue::Bool(on) = value else {
                    return invalid("Expected a switch.");
                };
                if *on && m.act != Act::None {
                    return invalid("A central connection cannot be combined with `+` or `-`.");
                }
                if k == "from_central" {
                    m.from_c = *on;
                } else {
                    m.to_c = *on;
                }
            }
            (ItemKind::Note(n), "label") => n.text = clean_text(text_of(value)?),
            (ItemKind::Open(f), "label") => f.label = clean_text(text_of(value)?),
            (ItemKind::Branch(b), "label") => b.label = clean_text(text_of(value)?),
            _ => return Err(ModelError::Unsupported),
        }
        Ok(())
    }

    fn set_note_target(&mut self, i: usize, key: &str, t: &str) -> Result<(), ModelError> {
        let found = if key == "placement" || t.is_empty() {
            None
        } else {
            Some(self.find(t).ok_or(ModelError::UnknownElement)?)
        };
        let place = if key == "placement" {
            Some(place_from(t).ok_or_else(|| ModelError::Invalid("Unknown placement.".to_owned()))?)
        } else {
            None
        };
        let ItemKind::Note(n) = &mut self.items[i].kind else {
            return Err(ModelError::UnknownElement);
        };
        match key {
            "placement" => {
                n.place = place.unwrap_or(Place::Right);
                if n.place != Place::Over {
                    n.p2 = None;
                }
            }
            "participant" => n.p1 = found.ok_or(ModelError::UnknownElement)?,
            _ => {
                if n.place != Place::Over && found.is_some() {
                    return invalid("Only a note placed `over` can span two participants.");
                }
                n.p2 = found.filter(|p| *p != n.p1);
            }
        }
        Ok(())
    }

    fn set_fragment_type(&mut self, i: usize, ty: &str) -> Result<(), ModelError> {
        let Some(kind) = FRAGMENTS.iter().copied().find(|k| *k == ty) else {
            return invalid("Unknown fragment type.");
        };
        let close = self.close_of(i).ok_or(ModelError::UnknownElement)?;
        let word = branch_word(kind);
        let mut depth = 0usize;
        for it in &mut self.items[i..=close] {
            match &mut it.kind {
                ItemKind::Open(_) => depth += 1,
                ItemKind::Close => depth = depth.saturating_sub(1),
                ItemKind::Branch(b) if depth == 1 => match word {
                    Some(w) => b.word = w,
                    None => return invalid("Remove the branches before changing to this type."),
                },
                _ => {}
            }
        }
        if let ItemKind::Open(f) = &mut self.items[i].kind {
            f.kind = kind;
        }
        Ok(())
    }

    // ---- reorder -----------------------------------------------------------------------------

    pub(super) fn reorder(&mut self, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
        if let Some(p) = self.participant_by_eid(id) {
            let q = match before {
                Some(b) => Some(self.participant_by_eid(b).ok_or(ModelError::UnknownElement)?),
                None => None,
            };
            return self.reorder_participant(p, q);
        }
        let i = self.item_by_eid(id).ok_or(ModelError::UnknownElement)?;
        if matches!(self.items[i].kind, ItemKind::Branch(_)) {
            return invalid("A branch cannot be moved on its own.");
        }
        if self.resolves_pair(i) {
            return invalid("This message creates or destroys a participant; move the `create` or `destroy` line with it in the code.");
        }
        let target = match before {
            Some(b) => self.item_by_eid(b).ok_or(ModelError::UnknownElement)?,
            None => self.end_of_scope(i),
        };
        self.move_block(i, target)
    }

    /// Move the statement at `i` (a whole block for a fragment) so it sits before the item
    /// that is at `gap` now.
    pub(super) fn move_block(&mut self, i: usize, gap: usize) -> Result<(), ModelError> {
        if matches!(self.items[i].kind, ItemKind::Branch(_)) {
            return invalid("A branch cannot be moved on its own.");
        }
        if self.resolves_pair(i) {
            return invalid("This message creates or destroys a participant; move the `create` or `destroy` line with it in the code.");
        }
        let last = match self.items[i].kind {
            ItemKind::Open(_) => self.close_of(i).ok_or(ModelError::UnknownElement)?,
            _ => i,
        };
        let gap = gap.min(self.items.len());
        if gap == i || gap == last + 1 {
            return Ok(());
        }
        if gap > i && gap <= last {
            return invalid("An element cannot be moved into itself.");
        }
        let block: Vec<Item> = self.items.drain(i..=last).collect();
        let n = block.len();
        let at = if gap > last { gap - n } else { gap };
        if self.inside_box(at) || self.splits_pair(at) {
            self.items.splice(i..i, block);
            return invalid("That place is not valid for this element.");
        }
        self.items.splice(at..at, block);
        Ok(())
    }

    /// Move the `end` of the fragment that opens at `i` to the gap before the item at `gap`.
    pub(super) fn move_end(&mut self, i: usize, gap: usize) -> Result<(), ModelError> {
        let c = self.close_of(i).ok_or(ModelError::UnknownElement)?;
        let gap = gap.min(self.items.len());
        if gap == c || gap == c + 1 {
            return Ok(());
        }
        if gap <= i {
            return invalid("A fragment ends below where it starts.");
        }
        let close = self.items.remove(c);
        let at = if gap > c { gap - 1 } else { gap };
        self.items.insert(at, close);
        if self.close_of(i) != Some(at) || self.splits_pair(at) {
            let close = self.items.remove(at);
            self.items.insert(c, close);
            return invalid("The fragment would cross another fragment's border.");
        }
        Ok(())
    }

    /// The gap at the end of the block that holds item `i` (its `Close`, or the end of the list).
    fn end_of_scope(&self, i: usize) -> usize {
        let scopes = self.scopes();
        match scopes.get(i).copied().flatten() {
            Some(open) => self.close_of(open).unwrap_or(self.items.len()),
            None => self.items.len(),
        }
    }

    fn reorder_participant(&mut self, p: usize, before: Option<usize>) -> Result<(), ModelError> {
        if self.participants[p].created || before.is_some_and(|q| self.participants[q].created) {
            return invalid("A created participant is placed by its `create` message.");
        }
        let mut desired: Vec<usize> = self
            .order
            .iter()
            .copied()
            .filter(|q| !self.participants[*q].created)
            .collect();
        let was: Vec<usize> = desired.clone();
        desired.retain(|q| *q != p);
        let pos = match before {
            Some(q) => desired.iter().position(|x| *x == q).ok_or(ModelError::UnknownElement)?,
            None => desired.len(),
        };
        desired.insert(pos, p);
        if desired == was {
            return Ok(());
        }
        for &q in &desired {
            self.ensure_decl(q);
        }
        self.set_head(&desired)
    }

    /// Move participant `p` into the box with element id `value` (an `Int`), at the end of its
    /// members, or out of its box (any other value) to the nearer end of it.
    fn set_box(&mut self, p: usize, value: &PropValue) -> Result<(), ModelError> {
        let target = match value {
            PropValue::Int(e) => {
                let eid = ElementId(u64::try_from(*e).map_err(|_| ModelError::UnknownElement)?);
                Some(self.box_by_eid(eid).ok_or(ModelError::UnknownElement)?)
            }
            _ => None,
        };
        let current = self.participants[p].box_idx;
        if target == current {
            return Ok(());
        }
        if self.participants[p].created {
            return invalid("A created participant is placed by its `create` message.");
        }
        let mut desired: Vec<usize> = self
            .order
            .iter()
            .copied()
            .filter(|q| !self.participants[*q].created)
            .collect();
        let was = desired.iter().position(|q| *q == p).ok_or(ModelError::UnknownElement)?;
        desired.remove(p_pos(&desired, p));
        let members = |b: usize, d: &[usize], me: &Self| -> Vec<usize> {
            d.iter()
                .enumerate()
                .filter(|(_, q)| me.participants[**q].box_idx == Some(b))
                .map(|(k, _)| k)
                .collect()
        };
        let pos = match (target, current) {
            (Some(b), _) => members(b, &desired, self).last().map(|k| k + 1),
            (None, Some(c)) => {
                let at = members(c, &desired, self);
                if at.is_empty() {
                    return invalid("A box needs a participant; delete the box instead.");
                }
                // Out through the end that is nearer to where it was.
                if was * 2 < at[0] + at[at.len() - 1] + 1 { at.first().copied() } else { at.last().map(|k| k + 1) }
            }
            (None, None) => None,
        };
        let Some(pos) = pos else {
            return invalid("That box has no participant to join.");
        };
        desired.insert(pos, p);
        for &q in &desired {
            self.ensure_decl(q);
        }
        self.participants[p].box_idx = target;
        self.set_head(&desired)
    }
}

fn p_pos(d: &[usize], p: usize) -> usize {
    d.iter().position(|q| *q == p).unwrap_or(0)
}

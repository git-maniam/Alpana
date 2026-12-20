//! Structural operations on the item list that commands are built from. Items keep their CST
//! node when they move or change, which is how the planner finds out what happened to them.

use super::model::{Decl, DeclSpans, Item, ItemKind, Sequence};
use alp_core::model::ModelError;

fn invalid<T>(why: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(why.to_owned()))
}

impl Sequence {
    /// Apply `f` to every participant index stored in the items.
    pub(super) fn remap_participants(&mut self, f: &dyn Fn(usize) -> Option<usize>) {
        for it in &mut self.items {
            match &mut it.kind {
                ItemKind::Decl(d) | ItemKind::Create(d) => d.p = f(d.p).unwrap_or(d.p),
                ItemKind::Destroy { p, .. }
                | ItemKind::Activate { p, .. }
                | ItemKind::Deactivate { p, .. } => *p = f(*p).unwrap_or(*p),
                ItemKind::Message(m) => {
                    m.from = f(m.from).unwrap_or(m.from);
                    m.to = f(m.to).unwrap_or(m.to);
                }
                ItemKind::Note(n) => {
                    n.p1 = f(n.p1).unwrap_or(n.p1);
                    n.p2 = n.p2.map(|p| f(p).unwrap_or(p));
                }
                ItemKind::Raw(r) => r.mention = r.mention.map(|p| f(p).unwrap_or(p)),
                _ => {}
            }
        }
    }

    /// True when some item other than `Destroy`, `Activate` and `Deactivate` names `p`.
    fn really_mentioned(&self, p: usize) -> bool {
        self.items.iter().any(|it| it.mentions().contains(&p))
    }

    /// Remove the participants nothing names any more, together with the activation and
    /// destruction lines that point at them, and close the gaps in the arena.
    pub(super) fn prune(&mut self) {
        let n = self.participants.len();
        let alive: Vec<bool> = (0..n).map(|p| self.really_mentioned(p)).collect();
        self.items.retain(|it| match &it.kind {
            ItemKind::Destroy { p, .. }
            | ItemKind::Activate { p, .. }
            | ItemKind::Deactivate { p, .. } => alive.get(*p).copied().unwrap_or(false),
            _ => true,
        });
        if alive.iter().all(|a| *a) {
            self.normalize();
            return;
        }
        let mut new_idx = vec![None; n];
        let mut kept = Vec::new();
        for (p, part) in self.participants.drain(..).enumerate() {
            if alive[p] {
                new_idx[p] = Some(kept.len());
                kept.push(part);
            }
        }
        self.participants = kept;
        self.remap_participants(&|p| new_idx.get(p).copied().flatten());
        self.normalize();
    }

    /// True when `p` has a declaration line (`participant`, `actor` or `create`).
    pub(super) fn has_decl(&self, p: usize) -> bool {
        self.items
            .iter()
            .any(|it| matches!(&it.kind, ItemKind::Decl(d) | ItemKind::Create(d) if d.p == p))
    }

    /// Give `p` a declaration line, directly before the statement that names it first. A
    /// participant that is first named together with others in that statement drags the ones
    /// before it along, so the layout order does not change.
    pub(super) fn ensure_decl(&mut self, p: usize) {
        if self.has_decl(p) {
            return;
        }
        let mut seen = vec![false; self.participants.len()];
        for i in 0..self.items.len() {
            let ms = self.items[i].mentions();
            if !ms.contains(&p) {
                for m in ms {
                    if let Some(s) = seen.get_mut(m) {
                        *s = true;
                    }
                }
                continue;
            }
            let mut before: Vec<usize> = Vec::new();
            for m in ms {
                if !seen.get(m).copied().unwrap_or(true) && !before.contains(&m) && !self.has_decl(m) {
                    before.push(m);
                }
                if m == p {
                    break;
                }
            }
            for (k, m) in before.into_iter().enumerate() {
                self.items.insert(
                    i + k,
                    Item::new(ItemKind::Decl(Decl {
                        p: m,
                        sp: DeclSpans::default(),
                    })),
                );
            }
            break;
        }
        self.normalize();
    }

    /// True when a statement inserted at `idx` would separate a `create` or `destroy` from the
    /// message it waits for.
    pub(super) fn splits_pair(&self, idx: usize) -> bool {
        for it in self.items[..idx.min(self.items.len())].iter().rev() {
            match it.kind {
                ItemKind::Create(_) | ItemKind::Destroy { .. } => return true,
                ItemKind::Note(_)
                | ItemKind::Raw(_)
                | ItemKind::Activate { .. }
                | ItemKind::Deactivate { .. }
                | ItemKind::Autonumber(_) => {}
                _ => return false,
            }
        }
        false
    }

    /// True when the item at `idx` is the message a `create` or `destroy` waits for.
    pub(super) fn resolves_pair(&self, idx: usize) -> bool {
        matches!(self.items.get(idx).map(|i| &i.kind), Some(ItemKind::Message(_)))
            && self.splits_pair(idx)
    }

    /// True when `idx` lies between a `box` and its `end` (where only declarations may go).
    pub(super) fn inside_box(&self, idx: usize) -> bool {
        let mut open = false;
        for it in &self.items[..idx.min(self.items.len())] {
            match it.kind {
                ItemKind::BoxOpen(_) => open = true,
                ItemKind::BoxClose => open = false,
                _ => {}
            }
        }
        open
    }

    /// The innermost fragment open at the gap `idx` (before the item at `idx`).
    pub(super) fn fragment_at(&self, idx: usize) -> Option<usize> {
        let mut stack: Vec<usize> = Vec::new();
        for (i, it) in self.items[..idx.min(self.items.len())].iter().enumerate() {
            match it.kind {
                ItemKind::Open(_) | ItemKind::BoxOpen(_) => stack.push(i),
                ItemKind::Close | ItemKind::BoxClose => {
                    stack.pop();
                }
                _ => {}
            }
        }
        stack
            .last()
            .copied()
            .filter(|i| matches!(self.items[*i].kind, ItemKind::Open(_)))
    }

    /// Insert `item` at `idx` (the end when `None`), refusing places where it cannot go.
    pub(super) fn insert_item(&mut self, idx: Option<usize>, item: Item) -> Result<usize, ModelError> {
        let at = idx.unwrap_or(self.items.len()).min(self.items.len());
        if self.inside_box(at) {
            return invalid("Only participants can go inside a box.");
        }
        let separates = matches!(item.kind, ItemKind::Message(_) | ItemKind::Open(_) | ItemKind::Close)
            && self.splits_pair(at);
        if separates {
            return invalid("A `create` or `destroy` must stay right before its message.");
        }
        self.items.insert(at, item);
        Ok(at)
    }

    /// Remove the participants' declaration lines and write them again, in `desired` order, where
    /// the first of them was (after any leading `title`/`accTitle` lines when none was).
    pub(super) fn set_head(&mut self, desired: &[usize]) -> Result<(), ModelError> {
        // The members of a box stay together, because the box is written around them.
        for b in 0..self.boxes.len() {
            let at: Vec<usize> = desired
                .iter()
                .enumerate()
                .filter(|(_, p)| self.participants[**p].box_idx == Some(b))
                .map(|(k, _)| k)
                .collect();
            if at.windows(2).any(|w| w[1] != w[0] + 1) {
                return invalid("The participants of a box stay together; drag it out of the box first.");
            }
        }
        let part_of = |it: &Item| match &it.kind {
            ItemKind::Decl(d) => desired.iter().position(|p| *p == d.p).map(|slot| (Some(slot), None)),
            ItemKind::BoxOpen(b) => Some((None, Some(*b))),
            ItemKind::BoxClose => Some((None, None)),
            _ => None,
        };
        let first = self.items.iter().position(|it| part_of(it).is_some());
        let mut reuse: Vec<Option<Item>> = vec![None; desired.len()];
        let mut opens: Vec<(usize, Item)> = Vec::new();
        let mut closes: Vec<Item> = Vec::new();
        let mut at = first;
        let mut i = 0;
        let mut removed_before_at = 0;
        while i < self.items.len() {
            match part_of(&self.items[i]) {
                Some(hit) => {
                    let it = self.items.remove(i);
                    match (hit, &it.kind) {
                        ((Some(slot), _), _) => {
                            if reuse[slot].is_none() {
                                reuse[slot] = Some(it);
                            }
                        }
                        ((None, Some(b)), _) => opens.push((b, it)),
                        _ => closes.push(it),
                    }
                    if first.is_some_and(|f| i < f) {
                        removed_before_at += 1;
                    }
                }
                None => i += 1,
            }
        }
        let at = match at.take() {
            Some(f) => f - removed_before_at,
            None => self
                .items
                .iter()
                .take_while(|it| matches!(it.kind, ItemKind::Raw(_)))
                .count(),
        };
        let mut new: Vec<Item> = Vec::new();
        let mut open_box: Option<usize> = None;
        let mut closes = closes.into_iter();
        for (p, old) in desired.iter().zip(reuse) {
            let want = self.participants[*p].box_idx;
            if open_box != want {
                if open_box.is_some() {
                    new.push(closes.next().unwrap_or_else(|| Item::new(ItemKind::BoxClose)));
                }
                if let Some(b) = want {
                    let item = opens
                        .iter()
                        .position(|(k, _)| *k == b)
                        .map(|k| opens.remove(k).1)
                        .unwrap_or_else(|| Item::new(ItemKind::BoxOpen(b)));
                    new.push(item);
                }
                open_box = want;
            }
            new.push(old.unwrap_or_else(|| Item::new(ItemKind::Decl(Decl { p: *p, sp: DeclSpans::default() }))));
        }
        if open_box.is_some() {
            new.push(closes.next().unwrap_or_else(|| Item::new(ItemKind::BoxClose)));
        }
        for (k, it) in new.into_iter().enumerate() {
            self.items.insert(at + k, it);
        }
        self.normalize();
        Ok(())
    }
}

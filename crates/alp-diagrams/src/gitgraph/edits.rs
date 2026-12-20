//! `ModelCommand`s on the GitGraph model.
//!
//! Every command edits the statement list and the whole list is replayed afterwards: a result
//! that makes Mermaid refuse the diagram (a merge into the checked-out branch, a checkout of a
//! branch that does not exist yet, a cherry-pick of a commit that is gone) is refused with the
//! replay's reason and the model stays as it was. That one rule is what keeps a reorder, a lane
//! change or a delete from breaking the history.

use super::model::{Dir, GitGraph, Kw};
use super::replay::CommitKind;
use super::syntax::is_quotable;
use alp_core::model::{ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use std::collections::HashSet;

fn invalid(m: impl Into<String>) -> ModelError {
    ModelError::Invalid(m.into())
}

/// Apply `cmd` atomically: on error the model is unchanged.
pub fn apply(m: &mut GitGraph, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = m.clone();
    run(&mut work, cmd)?;
    work.reindex();
    if let Some(d) = work.rp.first_error() {
        return Err(invalid(d.message.clone()));
    }
    *m = work;
    Ok(())
}

fn run(m: &mut GitGraph, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => m.add_element(kind, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, .. } => m.remove(ids),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                m.set_prop(*id, key, value)?;
                m.reindex();
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => m.connect(*from, *to, props),
        ModelCommand::Reorder { id, before } => m.reorder(*id, *before),
        ModelCommand::Reparent { ids, parent } => {
            let lane = parent
                .and_then(|p| m.lane_name_of(p))
                .ok_or_else(|| invalid("Drop it on a branch."))?;
            for id in ids {
                m.move_to_lane(*id, &lane)?;
            }
            Ok(())
        }
        ModelCommand::SetDiagramProperty { key, value } => m.set_diagram_prop(key, value),
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                run(m, c)?;
                m.reindex();
            }
            Ok(())
        }
        ModelCommand::Reconnect { .. } => Err(ModelError::Unsupported),
    }
}

impl GitGraph {
    fn set_diagram_prop(&mut self, key: &str, value: &PropValue) -> Result<(), ModelError> {
        if key != "direction" {
            return Err(ModelError::Unsupported);
        }
        match value {
            PropValue::None => self.header.dir = None,
            PropValue::Str(s) if s.is_empty() => self.header.dir = None,
            PropValue::Str(s) => {
                let d = Dir::from_word(s).ok_or_else(|| invalid("The direction is LR, TB or BT."))?;
                self.header.dir = Some(d);
                self.header.colon = true;
            }
            _ => return Err(ModelError::Unsupported),
        }
        Ok(())
    }

    // ---- removal --------------------------------------------------------------------------

    fn remove(&mut self, ids: &[ElementId]) -> Result<(), ModelError> {
        let mut gone: HashSet<usize> = HashSet::new();
        let mut dead_lanes: HashSet<usize> = HashSet::new();
        for id in ids {
            if let Some(l) = self.lane_of_eid(*id) {
                if l == 0 {
                    return Err(invalid(
                        "The main branch cannot be deleted. Rename it with mainBranchName in the config.",
                    ));
                }
                dead_lanes.insert(l);
            } else if let Some(&i) = self.index.get(id) {
                if self.rp.commit_of_stmt[i].is_some() {
                    gone.insert(i);
                }
            }
        }
        // Branches created while a deleted branch was checked out go with it, and so do all
        // statements that run on, switch to or merge a deleted branch.
        loop {
            let before = dead_lanes.len();
            for (i, lane) in self.rp.lane_of_stmt.iter().enumerate() {
                if let Some(l) = lane {
                    if dead_lanes.contains(&self.rp.ctx_before[i]) {
                        dead_lanes.insert(*l);
                    }
                }
            }
            if dead_lanes.len() == before {
                break;
            }
        }
        if !dead_lanes.is_empty() {
            let names: HashSet<&str> = dead_lanes
                .iter()
                .map(|l| self.rp.lanes[*l].name.as_str())
                .collect();
            for (i, s) in self.stmts.iter().enumerate() {
                let Some(c) = s.cmd() else { continue };
                let switches = matches!(c.kw, Kw::Checkout | Kw::Switch);
                let named = c
                    .name
                    .as_ref()
                    .is_some_and(|n| names.contains(n.text.as_str()));
                let made = self.rp.lane_of_stmt[i].is_some_and(|l| dead_lanes.contains(&l));
                let on_dead = dead_lanes.contains(&self.rp.ctx_before[i]) && !switches;
                if (c.kw != Kw::Branch && named) || on_dead || made {
                    gone.insert(i);
                }
            }
        }
        // Cherry-picks of a deleted commit go with it.
        let keys: HashSet<&str> = gone
            .iter()
            .filter_map(|i| self.rp.commit_of_stmt[*i])
            .filter(|c| self.rp.commits[*c].explicit)
            .map(|c| self.rp.commits[c].key.as_str())
            .collect();
        let picks: Vec<usize> = self
            .stmts
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.cmd()
                    .is_some_and(|c| c.kw == Kw::CherryPick && c.get("id").is_some_and(|i| keys.contains(i)))
            })
            .map(|(i, _)| i)
            .collect();
        gone.extend(picks);
        if gone.is_empty() {
            return Ok(());
        }
        let mut i = 0;
        self.stmts.retain(|_| {
            i += 1;
            !gone.contains(&(i - 1))
        });
        self.reindex();
        Ok(())
    }

    // ---- properties -----------------------------------------------------------------------

    pub(super) fn set_prop(
        &mut self,
        id: ElementId,
        key: &str,
        value: &PropValue,
    ) -> Result<(), ModelError> {
        if let Some(lane) = self.lane_of_eid(id) {
            return self.set_lane_prop(lane, key, value);
        }
        let c = self.commit_of_eid(id).ok_or(ModelError::UnknownElement)?;
        let rec = self.rp.commits[c].clone();
        let si = rec.stmt;
        let text = match value {
            PropValue::Str(s) => Some(s.trim().to_owned()),
            PropValue::None => Some(String::new()),
            _ => None,
        };
        let need_text = || text.clone().ok_or(ModelError::Unsupported);
        match (key, rec.kind) {
            ("lane", _) => {
                let name = need_text()?;
                self.move_to_lane(id, &name)
            }
            ("label" | "id", CommitKind::CherryPick) => {
                Err(invalid("A cherry-pick takes its label from the commit it copies."))
            }
            ("label" | "id", _) => {
                let new = need_text()?;
                if !new.is_empty() {
                    if rec.explicit && rec.key == new {
                        return Ok(());
                    }
                    self.check_new_id(&new)?;
                }
                self.rename_commit(si, &rec.key, rec.explicit, &new);
                Ok(())
            }
            ("type", CommitKind::CherryPick) => Err(ModelError::Unsupported),
            ("type", _) => {
                let t = need_text()?;
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                match t.as_str() {
                    "" | "NORMAL" => cmd.set("type", None),
                    "REVERSE" | "HIGHLIGHT" => cmd.set("type", Some(&t)),
                    _ => return Err(invalid("The type is NORMAL, REVERSE or HIGHLIGHT.")),
                }
                Ok(())
            }
            ("tag", _) => {
                let t = need_text()?;
                if !t.is_empty() && !is_quotable(&t) {
                    return Err(invalid("A tag cannot hold both kinds of quotes or a line break."));
                }
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                let tags: Vec<String> = if t.is_empty() { Vec::new() } else { vec![t] };
                cmd.set_tags(&tags);
                Ok(())
            }
            ("message", CommitKind::Normal | CommitKind::Reverse | CommitKind::Highlight) => {
                let t = need_text()?;
                if !t.is_empty() && !is_quotable(&t) {
                    return Err(invalid("A message cannot hold both kinds of quotes or a line break."));
                }
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                cmd.set("msg", (!t.is_empty()).then_some(t.as_str()));
                Ok(())
            }
            ("branch", CommitKind::Merge) => {
                let name = need_text()?;
                if self.rp.lane_index(&name).is_none() {
                    return Err(invalid(format!("There is no branch `{name}`.")));
                }
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                if let Some(n) = cmd.name.as_mut() {
                    n.text = name;
                }
                Ok(())
            }
            ("commit", CommitKind::CherryPick) => {
                let src = need_text()?;
                let target = self
                    .rp
                    .commits
                    .iter()
                    .position(|r| r.explicit && r.key == src)
                    .ok_or_else(|| invalid(format!("There is no commit `{src}`.")))?;
                let _ = target;
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                cmd.set("id", Some(&src));
                Ok(())
            }
            ("parent", CommitKind::CherryPick) => {
                let t = need_text()?;
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                cmd.set("parent", (!t.is_empty()).then_some(t.as_str()));
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        }
    }

    /// Change the id of the commit made by statement `si` and the cherry-picks that name it.
    fn rename_commit(&mut self, si: usize, old: &str, had: bool, new: &str) {
        if let Some(cmd) = self.stmts[si].cmd_mut() {
            cmd.set("id", (!new.is_empty()).then_some(new));
        }
        if !had {
            return;
        }
        for s in &mut self.stmts {
            let Some(c) = s.cmd_mut() else { continue };
            if c.kw != Kw::CherryPick {
                continue;
            }
            for key in ["id", "parent"] {
                if c.get(key) == Some(old) {
                    c.set(key, Some(new));
                }
            }
        }
    }

    fn set_lane_prop(
        &mut self,
        lane: usize,
        key: &str,
        value: &PropValue,
    ) -> Result<(), ModelError> {
        let old = self.rp.lanes[lane].name.clone();
        match key {
            "label" | "name" => {
                let PropValue::Str(new) = value else {
                    return Err(ModelError::Unsupported);
                };
                let new = new.trim();
                if lane == 0 {
                    return Err(invalid(
                        "The main branch is named in the config: set mainBranchName.",
                    ));
                }
                if new == old {
                    return Ok(());
                }
                self.check_new_branch(new)?;
                for s in &mut self.stmts {
                    let Some(c) = s.cmd_mut() else { continue };
                    if let Some(n) = c.name.as_mut().filter(|n| n.text == old) {
                        n.text = new.to_owned();
                    }
                }
                Ok(())
            }
            "order" => {
                let si = self.rp.lanes[lane]
                    .stmt
                    .ok_or_else(|| invalid("The main branch's order is mainBranchOrder in the config."))?;
                let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
                match value {
                    PropValue::None => cmd.set("order", None),
                    PropValue::Int(n) if *n >= 0 && *n < 1_000_000_000 => {
                        cmd.set("order", Some(&n.to_string()));
                    }
                    _ => return Err(invalid("The order is a whole number from 0.")),
                }
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        }
    }

    // ---- moving ---------------------------------------------------------------------------

    /// Move the commit `id` to `lane`, keeping its place in time.
    pub(super) fn move_to_lane(&mut self, id: ElementId, lane: &str) -> Result<(), ModelError> {
        let c = self.commit_of_eid(id).ok_or(ModelError::UnknownElement)?;
        if self.rp.lane_index(lane).is_none() {
            return Err(invalid(format!("There is no branch `{lane}`.")));
        }
        if self.rp.lanes[self.rp.commits[c].lane].name == lane {
            return Ok(());
        }
        let si = self.rp.commits[c].stmt;
        let stmt = self.stmts.remove(si);
        self.reindex();
        self.insert_in_lane(si, lane, stmt);
        Ok(())
    }

    /// Move the commit `id` to just before commit `before` (the end when `None`), on its own
    /// branch.
    fn reorder(&mut self, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
        if let Some(lane) = self.lane_of_eid(id) {
            return self.reorder_lane(lane, before);
        }
        let c = self
            .commit_of_eid(id)
            .ok_or(ModelError::UnknownElement)?;
        if before == Some(id) {
            return Ok(());
        }
        let lane_idx = self.rp.commits[c].lane;
        let lane = self.rp.lanes[lane_idx].name.clone();
        let target = match before {
            Some(b) => Some(self.commit_of_eid(b).ok_or_else(|| invalid("Drop it before a commit."))?),
            None => None,
        };
        let si = self.rp.commits[c].stmt;
        let target_eid = target.map(|t| self.commit_eid(t));
        let stmt = self.stmts.remove(si);
        self.reindex();
        let pos = match target_eid.and_then(|e| self.commit_of_eid(e)) {
            Some(k) => self.pos_for_slot(k, lane_idx),
            None => self.stmts.len(),
        };
        self.insert_in_lane(pos, &lane, stmt);
        Ok(())
    }

    /// Put `lane` before the lane `before` (the end when `None`) by writing `order:` numbers.
    /// The main branch stays first: its order is in the config and a branch cannot go ahead of it.
    fn reorder_lane(&mut self, lane: usize, before: Option<ElementId>) -> Result<(), ModelError> {
        if lane == 0 {
            return Err(invalid("The main branch stays first; set mainBranchOrder in the config to move it."));
        }
        let target = match before {
            Some(b) if b == self.lane_eid(lane) => return Ok(()),
            Some(b) => Some(self.lane_of_eid(b).ok_or(ModelError::UnknownElement)?),
            None => None,
        };
        let mut seq: Vec<usize> = self.rp.order.iter().copied().filter(|l| *l != lane).collect();
        let at = match target {
            Some(t) => seq.iter().position(|l| *l == t).ok_or(ModelError::UnknownElement)?,
            None => seq.len(),
        };
        if at == 0 {
            return Err(invalid("A branch cannot go ahead of the main branch."));
        }
        seq.insert(at, lane);
        if seq == self.rp.order {
            return Ok(());
        }
        let base = self.main_order.max(0);
        for (rank, l) in seq.iter().enumerate().filter(|(_, l)| **l != 0) {
            let want = base + i64::try_from(rank).unwrap_or(0);
            if self.rp.lanes[*l].order == Some(want) {
                continue;
            }
            let si = self.rp.lanes[*l].stmt.ok_or(ModelError::UnknownElement)?;
            let cmd = self.stmts[si].cmd_mut().ok_or(ModelError::UnknownElement)?;
            cmd.set("order", Some(&want.to_string()));
        }
        Ok(())
    }
}

//! Putting statements into the list: where a slot lands, the `checkout` lines that keep the
//! history meaning what it meant, and the commands that add commits, branches, merges and
//! cherry-picks (`AddElement`, `Connect`).
//!
//! A *slot* is a time position: `k` means "before the k-th commit of the replay", so the new
//! dot is drawn between commit `k-1` and commit `k`. A lane is a branch name. The statement
//! list expresses lane and time together: statements belong to the checked-out branch, so a dot
//! dropped on another lane than its neighbours needs a `checkout` before it and, when a later
//! statement relies on the old branch, one after it.

use super::model::{Body, Cmd, GitGraph, Kw, Name, Stmt};
use super::replay::CommitKind;
use alp_core::model::{ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;

fn invalid(m: impl Into<String>) -> ModelError {
    ModelError::Invalid(m.into())
}

/// Words a generated branch name must avoid.
const RESERVED: [&str; 12] = [
    "commit", "branch", "merge", "checkout", "switch", "cherry", "title", "gitGraph", "LR", "TB",
    "BT", "accDescr",
];

pub(super) fn prop_str<'a>(props: &'a [(PropKey, PropValue)], key: &str) -> Option<&'a str> {
    props.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_str())
}

pub(super) fn prop_int(props: &[(PropKey, PropValue)], key: &str) -> Option<i64> {
    props.iter().find_map(|(k, v)| match (k.as_str() == key, v) {
        (true, PropValue::Int(n)) => Some(*n),
        _ => None,
    })
}

impl GitGraph {
    /// A new statement with a fresh id.
    pub(super) fn new_stmt(&self, body: Body) -> Stmt {
        Stmt::new(self.fresh_eid(), body)
    }

    /// `checkout name`.
    fn checkout_stmt(&self, name: &str) -> Stmt {
        let mut c = Cmd::new(Kw::Checkout);
        c.name = Some(Name {
            text: name.to_owned(),
            span: 0..0,
        });
        let mut s = self.new_stmt(Body::Cmd(c));
        // Two new statements need two ids: the caller re-numbers after the splice.
        s.eid = ElementId(0);
        s
    }

    /// The lane an element sits on (a lane is on itself).
    pub(super) fn lane_name_of(&self, id: ElementId) -> Option<String> {
        if let Some(l) = self.lane_of_eid(id) {
            return Some(self.rp.lanes[l].name.clone());
        }
        let c = self.commit_of_eid(id)?;
        Some(self.rp.lanes[self.rp.commits[c].lane].name.clone())
    }

    /// The statement index where a new statement for slot `k` on `lane` goes.
    pub(super) fn pos_for_slot(&self, k: usize, lane: usize) -> usize {
        let n = self.rp.commits.len();
        if k >= n {
            return self.stmts.len();
        }
        if k > 0 && self.rp.commits[k - 1].lane == lane {
            return self.rp.commits[k - 1].stmt + 1;
        }
        let mut p = self.rp.commits[k].stmt;
        if self.rp.commits[k].lane != lane {
            // Before the commit and before the checkouts that lead to it.
            while p > 0
                && self.stmts[p - 1]
                    .cmd()
                    .is_some_and(|c| matches!(c.kw, Kw::Checkout | Kw::Switch))
            {
                p -= 1;
            }
        }
        p
    }

    /// Give every statement with a placeholder id (0) a fresh one.
    pub(super) fn number_new(&mut self) {
        let mut top = self
            .stmts
            .iter()
            .map(|s| s.eid.0)
            .chain([self.main_eid.0])
            .max()
            .unwrap_or(0);
        for s in &mut self.stmts {
            if s.eid.0 == 0 {
                top += 1;
                s.eid = ElementId(top);
            }
        }
    }

    /// Insert `stmt` at `pos` so that it runs on `lane`: a `checkout` goes before it when the
    /// branch checked out there is another one, and one after it when the statement after it
    /// relies on the branch that was checked out. Returns the index of `stmt`.
    pub(super) fn insert_in_lane(&mut self, pos: usize, lane: &str, stmt: Stmt) -> usize {
        let pos = pos.min(self.stmts.len());
        let ctx = if pos < self.stmts.len() {
            self.rp.ctx_before[pos]
        } else {
            self.rp.ctx_end
        };
        let ctx_name = self.rp.lanes[ctx].name.clone();
        let mut items = Vec::new();
        if ctx_name != lane {
            items.push(self.checkout_stmt(lane));
        }
        let at = items.len();
        let out_name = match stmt.cmd() {
            Some(c) if c.kw == Kw::Branch => c.name.as_ref().map(|n| n.text.clone()),
            _ => None,
        }
        .unwrap_or_else(|| lane.to_owned());
        items.push(stmt);
        let depends = self.stmts[pos..]
            .iter()
            .find_map(|s| s.cmd())
            .is_some_and(|c| !matches!(c.kw, Kw::Checkout | Kw::Switch));
        if out_name != ctx_name && depends {
            items.push(self.checkout_stmt(&ctx_name));
        }
        self.stmts.splice(pos..pos, items);
        self.number_new();
        self.reindex();
        pos + at
    }

    /// The lane (name) a command should act on: `lane` prop, else the lane of `parent`, else
    /// the branch checked out at the end.
    fn target_lane(
        &self,
        props: &[(PropKey, PropValue)],
        parent: Option<ElementId>,
    ) -> Result<String, ModelError> {
        if let Some(l) = prop_str(props, "lane") {
            return self
                .rp
                .lane_index(l)
                .map(|_| l.to_owned())
                .ok_or_else(|| invalid(format!("There is no branch `{l}`.")));
        }
        if let Some(p) = parent {
            return self
                .lane_name_of(p)
                .ok_or_else(|| invalid("The parent is not a branch."));
        }
        Ok(self.rp.lanes[self.rp.ctx_end].name.clone())
    }

    /// Make sure commit `c` has an id in the source (a cherry-pick refers to it) and return it.
    pub(super) fn ensure_id(&mut self, c: usize) -> String {
        if self.rp.commits[c].explicit {
            return self.rp.commits[c].key.clone();
        }
        let taken: std::collections::HashSet<String> =
            self.rp.commits.iter().map(|r| r.key.clone()).collect();
        let id = fresh_id("c", &|n| taken.contains(n), &[]);
        let i = self.rp.commits[c].stmt;
        if let Some(cmd) = self.stmts[i].cmd_mut() {
            cmd.set("id", Some(&id));
        }
        self.reindex();
        id
    }

    /// Add one element (the palette, `slot_command`).
    pub(super) fn add_element(
        &mut self,
        kind: &ElementKind,
        id_hint: Option<&str>,
        props: &[(PropKey, PropValue)],
        parent: Option<ElementId>,
    ) -> Result<(), ModelError> {
        let lane = self.target_lane(props, parent)?;
        let lane_idx = self.rp.lane_index(&lane).unwrap_or(0);
        let slot = prop_int(props, "slot").and_then(|k| usize::try_from(k).ok());
        let pos = slot.map_or(self.stmts.len(), |k| self.pos_for_slot(k, lane_idx));
        let stmt = match kind.0.as_str() {
            "commit" => self.commit_stmt(id_hint, props)?,
            "branch" => self.branch_stmt(id_hint, props)?,
            "merge" => self.merge_stmt(&lane, id_hint, props)?,
            "cherry-pick" => self.cherry_stmt(&lane, props)?,
            _ => return Err(ModelError::Unsupported),
        };
        self.insert_in_lane(pos, &lane, stmt);
        Ok(())
    }

    fn apply_attrs(cmd: &mut Cmd, props: &[(PropKey, PropValue)], keys: &[&'static str]) {
        for (k, v) in props {
            let key: &'static str = match (k.as_str(), keys) {
                ("tag", _) if keys.contains(&"tag") => "tag",
                ("type", _) if keys.contains(&"type") => "type",
                ("message", _) if keys.contains(&"msg") => "msg",
                _ => continue,
            };
            if let PropValue::Str(s) = v {
                let s = s.trim();
                if key == "type" && s == "NORMAL" {
                    continue;
                }
                if !s.is_empty() {
                    cmd.set(key, Some(s));
                }
            }
        }
    }

    fn commit_stmt(
        &self,
        id_hint: Option<&str>,
        props: &[(PropKey, PropValue)],
    ) -> Result<Stmt, ModelError> {
        let mut c = Cmd::new(Kw::Commit);
        let id = id_hint
            .filter(|s| !s.is_empty())
            .or_else(|| prop_str(props, "label").filter(|s| !s.is_empty()))
            .or_else(|| prop_str(props, "id").filter(|s| !s.is_empty()));
        if let Some(id) = id {
            self.check_new_id(id)?;
            c.set("id", Some(id));
        }
        Self::apply_attrs(&mut c, props, &["msg", "type", "tag"]);
        Ok(self.new_stmt(Body::Cmd(c)))
    }

    /// Ids of commits are free text, but one that another commit already has is refused when a
    /// command makes it (a parsed file may repeat ids; Mermaid allows it).
    pub(super) fn check_new_id(&self, id: &str) -> Result<(), ModelError> {
        if !super::syntax::is_quotable(id) {
            return Err(invalid("An id cannot hold both kinds of quotes or a line break."));
        }
        if self.rp.commits.iter().any(|c| c.explicit && c.key == id) {
            return Err(invalid(format!("Another commit already has the id `{id}`.")));
        }
        Ok(())
    }

    fn branch_stmt(
        &self,
        id_hint: Option<&str>,
        props: &[(PropKey, PropValue)],
    ) -> Result<Stmt, ModelError> {
        let wanted = id_hint
            .filter(|s| !s.is_empty())
            .or_else(|| prop_str(props, "label").filter(|s| !s.is_empty()))
            .or_else(|| prop_str(props, "name").filter(|s| !s.is_empty()));
        let name = match wanted {
            Some(w) => {
                self.check_new_branch(w)?;
                w.to_owned()
            }
            None => fresh_id("branch", &|n| self.rp.lane_index(n).is_some(), &RESERVED),
        };
        let mut c = Cmd::new(Kw::Branch);
        c.name = Some(Name {
            text: name,
            span: 0..0,
        });
        if let Some(o) = prop_int(props, "order").filter(|o| *o >= 0) {
            c.set("order", Some(&o.to_string()));
        }
        Ok(self.new_stmt(Body::Cmd(c)))
    }

    /// A branch name a command may create.
    pub(super) fn check_new_branch(&self, name: &str) -> Result<(), ModelError> {
        if name.is_empty() || !super::syntax::is_quotable(name) {
            return Err(invalid("A branch name is not empty and has no line break."));
        }
        if self.rp.lane_index(name).is_some() {
            return Err(invalid(format!("Branch `{name}` already exists.")));
        }
        Ok(())
    }

    fn merge_stmt(
        &self,
        target: &str,
        id_hint: Option<&str>,
        props: &[(PropKey, PropValue)],
    ) -> Result<Stmt, ModelError> {
        let source = match prop_str(props, "branch") {
            Some(b) => b.to_owned(),
            None => self.default_merge_source(target).ok_or_else(|| {
                invalid("There is no other branch to merge. Drag from a commit onto a branch instead.")
            })?,
        };
        let mut c = Cmd::new(Kw::Merge);
        c.name = Some(Name {
            text: source,
            span: 0..0,
        });
        if let Some(id) = id_hint.filter(|s| !s.is_empty()) {
            self.check_new_id(id)?;
            c.set("id", Some(id));
        }
        Self::apply_attrs(&mut c, props, &["tag", "type"]);
        Ok(self.new_stmt(Body::Cmd(c)))
    }

    /// The branch most recently created (other than `target`) that has commits.
    fn default_merge_source(&self, target: &str) -> Option<String> {
        (0..self.rp.lanes.len()).rev().find_map(|l| {
            let name = &self.rp.lanes[l].name;
            (name != target && self.rp.commits_of(l).next().is_some()).then(|| name.clone())
        })
    }

    fn cherry_stmt(
        &mut self,
        target: &str,
        props: &[(PropKey, PropValue)],
    ) -> Result<Stmt, ModelError> {
        let t = self.rp.lane_index(target).unwrap_or(0);
        let src = match prop_str(props, "commit") {
            Some(id) => self
                .rp
                .commits
                .iter()
                .rposition(|c| c.key == id)
                .ok_or_else(|| invalid(format!("There is no commit `{id}`.")))?,
            None => (0..self.rp.commits.len())
                .rev()
                .find(|c| {
                    self.rp.commits[*c].lane != t && self.rp.commits[*c].kind != CommitKind::Merge
                })
                .ok_or_else(|| {
                    invalid("There is no commit on another branch to cherry-pick.")
                })?,
        };
        let parent = if self.rp.commits[src].kind == CommitKind::Merge {
            let p = *self.rp.commits[src]
                .parents
                .first()
                .ok_or_else(|| invalid("This merge has no parent to cherry-pick from."))?;
            Some(self.ensure_id(p))
        } else {
            None
        };
        let id = self.ensure_id(src);
        let mut c = Cmd::new(Kw::CherryPick);
        c.set("id", Some(&id));
        if let Some(p) = parent {
            c.set("parent", Some(&p));
        }
        Self::apply_attrs(&mut c, props, &["tag"]);
        Ok(self.new_stmt(Body::Cmd(c)))
    }

    /// `Connect`: merge the branch of `from` into the branch of `to`, or cherry-pick `from`
    /// there (`connector` prop), at the slot given by `slot` (at least after `from`).
    pub(super) fn connect(
        &mut self,
        from: ElementId,
        to: ElementId,
        props: &[(PropKey, PropValue)],
    ) -> Result<(), ModelError> {
        let target = self
            .lane_name_of(to)
            .ok_or(ModelError::UnknownElement)?;
        let source = self
            .lane_name_of(from)
            .ok_or(ModelError::UnknownElement)?;
        let src_commit = self.commit_of_eid(from);
        let min_slot = src_commit.map_or(0, |c| c + 1);
        let slot = prop_int(props, "slot")
            .and_then(|k| usize::try_from(k).ok())
            .map_or(usize::MAX, |k| k.max(min_slot));
        let mut p: Vec<(PropKey, PropValue)> = vec![
            ("lane".to_owned(), PropValue::Str(target.clone())),
            ("slot".to_owned(), PropValue::Int(i64::try_from(slot).unwrap_or(i64::MAX))),
        ];
        let pick = prop_str(props, "connector") == Some("cherry-pick");
        if pick {
            let c = src_commit
                .ok_or_else(|| invalid("A cherry-pick starts at a commit, not at a branch."))?;
            p.push(("commit".to_owned(), PropValue::Str(self.rp.commits[c].key.clone())));
            if !self.rp.commits[c].explicit && self.rp.commits[c].kind == CommitKind::Merge {
                return Err(invalid("Cherry-picking a merge needs its parent to have an id."));
            }
        } else {
            p.push(("branch".to_owned(), PropValue::Str(source)));
        }
        let kind = ElementKind::new(if pick { "cherry-pick" } else { "merge" });
        self.add_element(&kind, None, &p, None)
    }
}

/// Commands that carry a time slot get it as `slot`; this helper builds the props.
pub fn slot_props(lane: &str, slot: usize) -> Vec<(PropKey, PropValue)> {
    vec![
        ("lane".to_owned(), PropValue::Str(lane.to_owned())),
        (
            "slot".to_owned(),
            PropValue::Int(i64::try_from(slot).unwrap_or(i64::MAX)),
        ),
    ]
}

/// Add `props` that the slot rewrite chose to `cmd`, replacing earlier values of the same keys.
pub fn with_props(cmd: &ModelCommand, extra: Vec<(PropKey, PropValue)>) -> Option<ModelCommand> {
    let merge = |base: &[(PropKey, PropValue)]| {
        let mut out: Vec<(PropKey, PropValue)> = base
            .iter()
            .filter(|(k, _)| !extra.iter().any(|(e, _)| e == k))
            .cloned()
            .collect();
        out.extend(extra.iter().cloned());
        out
    };
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: merge(props),
            parent: *parent,
        }),
        ModelCommand::Connect { from, to, props } => Some(ModelCommand::Connect {
            from: *from,
            to: *to,
            props: merge(props),
        }),
        _ => None,
    }
}

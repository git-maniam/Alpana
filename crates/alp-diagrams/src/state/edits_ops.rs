//! The commands of `edits.rs` that rewrite existing statements: remove, set property and
//! reparent.

use super::derive::Elem;
use super::edits::{bare, check_text, class_list, inv, valid_new_id};
use super::model::{Form, ScopeId, Side, StateDiagram, StateStmt, Stereo, Stmt, StmtKind, ROOT};
use alp_core::{ElementId, ModelError, PropValue};
use std::collections::{HashMap, HashSet};

type Loc = (ScopeId, usize);

impl StateDiagram {
    /// All scopes in the subtree of `root` (itself included).
    fn subtree(&self, root: ScopeId) -> Vec<ScopeId> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        let mut seen = HashSet::new();
        while let Some(s) = stack.pop() {
            if !seen.insert(s) {
                continue;
            }
            out.push(s);
            for st in &self.scopes[s].stmts {
                if let StmtKind::State(StateStmt { body: Some(b), .. }) = &st.kind {
                    stack.extend(b.scopes.iter().copied());
                }
            }
        }
        out
    }

    fn scope_depth(&self, mut s: ScopeId) -> usize {
        let mut d = 0;
        while s != ROOT && d < 100_000 {
            s = self.d.scopes.get(s).map_or(ROOT, |i| i.parent);
            d += 1;
        }
        d
    }

    // ---- RemoveElements ----------------------------------------------------------------------

    pub(super) fn remove(&mut self, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
        let mut kill: HashSet<u64> = HashSet::new();
        let mut splice: HashSet<u64> = HashSet::new();
        let mut doomed_scopes: HashSet<ScopeId> = HashSet::new();
        let mut doomed: HashSet<String> = HashSet::new();
        let mut drop_regions: Vec<ScopeId> = Vec::new();
        for id in ids {
            match self.elem(*id)? {
                Elem::State(n) => {
                    doomed.insert(n.clone());
                    if let Some(loc) = self.d.states[&n].composite {
                        let uid = self.stmt(loc).map(|s| s.uid).unwrap_or(0);
                        if keep_children {
                            splice.insert(uid);
                        } else if let Some(StmtKind::State(StateStmt { body: Some(b), .. })) = self.stmt(loc).map(|s| &s.kind) {
                            for &s in &b.scopes {
                                doomed_scopes.extend(self.subtree(s));
                            }
                        }
                    }
                }
                Elem::Region(sid) => {
                    doomed_scopes.extend(self.subtree(sid));
                    drop_regions.push(sid);
                }
                Elem::Trans(s, i) | Elem::Note(s, i) => {
                    kill.insert(self.scopes[s].stmts[i].uid);
                }
                Elem::Start(sc) | Elem::End(sc) => {
                    let start = matches!(self.elem(*id)?, Elem::Start(_));
                    for st in &self.scopes[sc].stmts {
                        if let StmtKind::Trans(t) = &st.kind {
                            if (start && t.from.is_star()) || (!start && t.to.is_star()) {
                                kill.insert(st.uid);
                            }
                        }
                    }
                }
            }
        }
        // States homed in a removed scope go with it.
        for (n, s) in &self.d.states {
            if doomed_scopes.contains(&s.home) {
                doomed.insert(n.clone());
            }
        }
        let mut wanted: Vec<(String, ScopeId, usize)> = Vec::new();
        let reachable: Vec<ScopeId> = (0..self.scopes.len()).filter(|&s| self.d.scopes.get(s).is_some_and(|i| i.reachable) && !doomed_scopes.contains(&s)).collect();
        for sid in reachable {
            let old = std::mem::take(&mut self.scopes[sid].stmts);
            let mut out: Vec<Stmt> = Vec::with_capacity(old.len());
            for mut st in old {
                let gone = kill.contains(&st.uid)
                    || match &mut st.kind {
                        StmtKind::State(s) => doomed.contains(&s.id) && !splice.contains(&st.uid) || (splice.contains(&st.uid) && s.body.is_none()),
                        StmtKind::Trans(t) => doomed.contains(&t.from.name) || doomed.contains(&t.to.name),
                        StmtKind::Note(n) => doomed.contains(&n.target),
                        StmtKind::Style { target, .. } => doomed.contains(target),
                        StmtKind::Class { targets, .. } => {
                            targets.retain(|t| !doomed.contains(t));
                            targets.is_empty()
                        }
                        _ => false,
                    };
                if gone {
                    if let StmtKind::Trans(t) = &st.kind {
                        for e in [&t.from, &t.to] {
                            if !e.is_star() && !doomed.contains(&e.name) {
                                wanted.push((e.name.clone(), sid, out.len()));
                            }
                        }
                    }
                    continue;
                }
                out.push(st);
            }
            self.scopes[sid].stmts = out;
        }
        // Composites removed with `keep_children`: their statements move up one level.
        let mut spliced: Vec<(ScopeId, u64)> = Vec::new();
        for (sid, sc) in self.scopes.iter().enumerate() {
            for st in &sc.stmts {
                if splice.contains(&st.uid) {
                    spliced.push((sid, st.uid));
                }
            }
        }
        spliced.sort_by_key(|(s, _)| std::cmp::Reverse(self.scope_depth(*s)));
        for (sid, uid) in spliced {
            let Some(i) = self.scopes[sid].stmts.iter().position(|s| s.uid == uid) else { continue };
            let st = self.scopes[sid].stmts.remove(i);
            let mut moved = Vec::new();
            if let StmtKind::State(StateStmt { body: Some(b), .. }) = st.kind {
                for bs in b.scopes {
                    moved.extend(std::mem::take(&mut self.scopes[bs].stmts));
                }
            }
            for (k, m) in moved.into_iter().enumerate() {
                self.scopes[sid].stmts.insert(i + k, m);
            }
        }
        for sid in drop_regions {
            for sc in 0..self.scopes.len() {
                for st in &mut self.scopes[sc].stmts {
                    if let StmtKind::State(StateStmt { body: Some(b), .. }) = &mut st.kind {
                        if b.scopes.len() > 1 {
                            b.scopes.retain(|&x| x != sid);
                        }
                    }
                }
            }
        }
        self.ensure_mentions(wanted);
        Ok(())
    }

    // ---- SetProperty -------------------------------------------------------------------------

    pub(super) fn set_prop(&mut self, id: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
        let text = match value {
            PropValue::None => None,
            PropValue::Str(s) => Some(s.as_str()),
            _ => return Err(inv("This property takes text.")),
        };
        match self.elem(id)? {
            Elem::State(name) => match key {
                "label" => self.set_descs(&name, text.unwrap_or("")),
                "id" => self.rename(&name, text.unwrap_or("").trim()),
                "kind" => self.set_stereo(&name, text),
                "classes" => self.set_classes(&name, text.unwrap_or("")),
                "direction" => {
                    let loc = self.d.states[&name].composite.ok_or_else(|| inv("Only a composite state has a direction."))?;
                    let Some(StmtKind::State(StateStmt { body: Some(b), .. })) = self.stmt(loc).map(|s| &s.kind) else {
                        return Err(inv("Only a composite state has a direction."));
                    };
                    let first = b.scopes[0];
                    self.set_direction(first, value)
                }
                _ => Err(ModelError::Unsupported),
            },
            Elem::Trans(s, i) => {
                if key != "label" {
                    return Err(ModelError::Unsupported);
                }
                let new = text.map(str::trim).filter(|t| !t.is_empty());
                if let Some(t) = new {
                    check_text(t)?;
                }
                if let StmtKind::Trans(t) = &mut self.scopes[s].stmts[i].kind {
                    t.label = new.map(str::to_string);
                }
                Ok(())
            }
            Elem::Note(s, i) => {
                let StmtKind::Note(n) = &mut self.scopes[s].stmts[i].kind else { return Err(ModelError::UnknownElement) };
                match key {
                    "label" => {
                        let lines: Vec<&str> = text.unwrap_or("").lines().map(str::trim).collect();
                        let start = lines.iter().take_while(|l| l.is_empty()).count();
                        let end = lines.len() - lines.iter().rev().take_while(|l| l.is_empty()).count();
                        n.text = lines.get(start..end.max(start)).unwrap_or(&[]).join("\n");
                        Ok(())
                    }
                    "side" => {
                        n.side = match text {
                            Some("left") => Side::Left,
                            Some("right") => Side::Right,
                            _ => return Err(inv("A note is on the left or the right.")),
                        };
                        Ok(())
                    }
                    _ => Err(ModelError::Unsupported),
                }
            }
            Elem::Region(_) | Elem::Start(_) | Elem::End(_) => Err(ModelError::Unsupported),
        }
    }

    /// Locations of the statements that carry a description of `name`, in source order.
    fn desc_locs(&self, name: &str) -> Vec<Loc> {
        self.d
            .order
            .iter()
            .copied()
            .filter(|&l| matches!(self.stmt(l).map(|s| &s.kind), Some(StmtKind::State(s)) if s.id == name && s.desc.is_some()))
            .collect()
    }

    fn set_descs(&mut self, name: &str, text: &str) -> Result<(), ModelError> {
        let lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        for l in &lines {
            check_text(l)?;
        }
        let old = self.desc_locs(name);
        let first = self.d.states.get(name).ok_or(ModelError::UnknownElement)?.first;
        // Rewrite the existing statements.
        for (loc, line) in old.iter().zip(&lines) {
            if let StmtKind::State(s) = &mut self.scopes[loc.0].stmts[loc.1].kind {
                if s.form == Form::Alias && line.contains('"') {
                    return Err(inv("This title cannot contain a quote."));
                }
                s.desc = Some(line.clone());
            }
        }
        // Surplus old statements lose their description (back to the plain form, or gone).
        let mut kill: Vec<u64> = Vec::new();
        for loc in old.iter().skip(lines.len()) {
            let st = &mut self.scopes[loc.0].stmts[loc.1];
            if let StmtKind::State(s) = &mut st.kind {
                s.desc = None;
                match s.form {
                    Form::Alias => s.form = Form::Keyword,
                    Form::Colon if s.marks.is_empty() && s.body.is_none() => kill.push(st.uid),
                    Form::Colon => s.form = Form::Bare,
                    _ => {}
                }
            }
        }
        for sc in &mut self.scopes {
            sc.stmts.retain(|s| !kill.contains(&s.uid));
        }
        // More lines than statements: new `Id : text` lines after the last description, or after
        // the first mention.
        if lines.len() > old.len() {
            let anchor = old.last().copied().unwrap_or(first);
            let uid = self.stmt(anchor).map(|s| s.uid);
            let (scope, mut at) = match uid.and_then(|u| self.scopes[anchor.0].stmts.iter().position(|s| s.uid == u)) {
                Some(i) => (anchor.0, i + 1),
                None => (anchor.0, self.scopes[anchor.0].stmts.len()),
            };
            for line in &lines[old.len()..] {
                let k = StmtKind::State(StateStmt { id: name.to_string(), form: Form::Colon, desc: Some(line.clone()), stereo: None, marks: Vec::new(), body: None });
                self.insert_stmt(scope, at, k);
                at += 1;
            }
        }
        Ok(())
    }

    fn rename(&mut self, name: &str, new: &str) -> Result<(), ModelError> {
        if new == name {
            return Ok(());
        }
        if !valid_new_id(new) {
            return Err(inv("This is not a valid state id."));
        }
        if self.d.states.contains_key(new) {
            return Err(inv("A state with this id exists."));
        }
        let fix = |s: &mut String| {
            if s == name {
                *s = new.to_string();
            }
        };
        for sc in &mut self.scopes {
            for st in &mut sc.stmts {
                match &mut st.kind {
                    StmtKind::State(s) => fix(&mut s.id),
                    StmtKind::Trans(t) => {
                        fix(&mut t.from.name);
                        fix(&mut t.to.name);
                    }
                    StmtKind::Note(n) => fix(&mut n.target),
                    StmtKind::Class { targets, .. } => targets.iter_mut().for_each(fix),
                    StmtKind::Style { target, .. } => fix(target),
                    _ => {}
                }
            }
        }
        if let Some(e) = self.state_eids.remove(name) {
            self.state_eids.insert(new.to_string(), e);
        }
        Ok(())
    }

    fn set_stereo(&mut self, name: &str, text: Option<&str>) -> Result<(), ModelError> {
        let info = self.d.states.get(name).ok_or(ModelError::UnknownElement)?;
        if info.composite.is_some() {
            return Err(inv("A composite state has no kind."));
        }
        let new = match text {
            None | Some("normal" | "") => None,
            Some(t) => Some(Stereo::parse(t).ok_or_else(|| inv("The kind is normal, choice, fork or join."))?),
        };
        let first = info.first;
        let existing: Vec<Loc> = self
            .d
            .order
            .iter()
            .copied()
            .filter(|&l| matches!(self.stmt(l).map(|s| &s.kind), Some(StmtKind::State(s)) if s.id == name && s.form == Form::Stereo))
            .collect();
        match (new, existing.last()) {
            (Some(k), Some(&(s, i))) => {
                if let StmtKind::State(st) = &mut self.scopes[s].stmts[i].kind {
                    st.stereo = Some(k);
                }
            }
            (Some(k), None) => {
                let kind = StmtKind::State(StateStmt { id: name.to_string(), form: Form::Stereo, desc: None, stereo: Some(k), marks: Vec::new(), body: None });
                self.insert_stmt(first.0, first.1, kind);
            }
            (None, _) => {
                let uids: Vec<u64> = existing.iter().filter_map(|&l| self.stmt(l).map(|s| s.uid)).collect();
                for sc in &mut self.scopes {
                    sc.stmts.retain(|s| !uids.contains(&s.uid));
                }
            }
        }
        Ok(())
    }

    fn set_classes(&mut self, name: &str, text: &str) -> Result<(), ModelError> {
        let classes = class_list(text);
        for sc in &mut self.scopes {
            for st in &mut sc.stmts {
                match &mut st.kind {
                    StmtKind::State(s) if s.id == name => s.marks.clear(),
                    StmtKind::Trans(t) => {
                        for e in [&mut t.from, &mut t.to] {
                            if e.name == name {
                                e.marks.clear();
                            }
                        }
                    }
                    StmtKind::Class { targets, .. } => targets.retain(|t| t != name),
                    _ => {}
                }
            }
            sc.stmts.retain(|s| !matches!(&s.kind, StmtKind::Class { targets, .. } if targets.is_empty()));
        }
        let at = self.scopes[ROOT].stmts.len();
        for (k, c) in classes.into_iter().enumerate() {
            self.insert_stmt(ROOT, at + k, StmtKind::Class { targets: vec![name.to_string()], class: c });
        }
        Ok(())
    }

    // ---- Reparent ----------------------------------------------------------------------------

    pub(super) fn reparent(&mut self, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
        let target = self.scope_of_container(parent).ok_or_else(|| inv("Only a composite state can contain states."))?;
        let mut moving: Vec<String> = Vec::new();
        for id in ids {
            match self.elem(*id)? {
                Elem::State(n) => moving.push(n),
                _ => return Err(inv("Only states can be moved into a composite state.")),
            }
        }
        // A state inside a moving composite travels with it.
        let inside: HashSet<String> = moving
            .iter()
            .filter_map(|n| self.d.states.get(n).and_then(|s| s.composite))
            .flat_map(|loc| match self.stmt(loc).map(|s| &s.kind) {
                Some(StmtKind::State(StateStmt { body: Some(b), .. })) => b.scopes.iter().flat_map(|&s| self.subtree(s)).collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect::<HashSet<ScopeId>>()
            .into_iter()
            .flat_map(|sc| self.d.states.iter().filter(move |(_, s)| s.home == sc).map(|(n, _)| n.clone()).collect::<Vec<_>>())
            .collect();
        if self.subtree_contains_target(&moving, target) {
            return Err(inv("A composite state cannot be moved into itself."));
        }
        moving.retain(|n| !inside.contains(n));
        let moving_set: HashSet<&str> = moving.iter().map(String::as_str).collect();
        let at_home = |n: &str| self.d.home(n) == Some(target) || moving_set.contains(n);

        let mut decls: Vec<u64> = Vec::new();
        let mut notes: Vec<u64> = Vec::new();
        let mut internal: Vec<u64> = Vec::new();
        let mut external: Vec<u64> = Vec::new();
        for &(s, i) in &self.d.order {
            let st = &self.scopes[s].stmts[i];
            match &st.kind {
                StmtKind::State(x) if moving_set.contains(x.id.as_str()) && s != target => decls.push(st.uid),
                StmtKind::Note(n) if moving_set.contains(n.target.as_str()) && s != target => notes.push(st.uid),
                StmtKind::Trans(t) if [&t.from, &t.to].iter().any(|e| moving_set.contains(e.name.as_str())) => {
                    let ok = [&t.from, &t.to].iter().all(|e| e.is_star() || at_home(&e.name));
                    if ok {
                        if s != target {
                            internal.push(st.uid);
                        }
                    } else if s != ROOT {
                        external.push(st.uid);
                    }
                }
                _ => {}
            }
        }
        let take = |m: &mut StateDiagram, uids: &[u64]| -> Vec<Stmt> {
            let mut out: Vec<(usize, Stmt)> = Vec::new();
            for sc in &mut m.scopes {
                let old = std::mem::take(&mut sc.stmts);
                for st in old {
                    match uids.iter().position(|u| *u == st.uid) {
                        Some(k) => out.push((k, st)),
                        None => sc.stmts.push(st),
                    }
                }
            }
            out.sort_by_key(|(k, _)| *k);
            out.into_iter().map(|(_, s)| s).collect()
        };
        let d = take(self, &decls);
        let n = take(self, &notes);
        let t_in = take(self, &internal);
        let t_out = take(self, &external);
        let at = self.append_pos(target);
        for (k, st) in d.into_iter().chain(n).enumerate() {
            let len = self.scopes[target].stmts.len();
            self.scopes[target].stmts.insert((at + k).min(len), st);
        }
        for st in t_in {
            let p = self.trans_pos(target);
            self.scopes[target].stmts.insert(p, st);
        }
        for st in t_out {
            let p = self.trans_pos(ROOT);
            self.scopes[ROOT].stmts.insert(p, st);
        }
        // A state with no declaration of its own gets one in the target, to anchor it there.
        self.rebuild();
        for n in &moving {
            let declared = self.d.order.iter().any(|&l| matches!(self.stmt(l).map(|s| &s.kind), Some(StmtKind::State(s)) if s.id == *n && self.d.states.get(n).is_some_and(|i| i.home == target || target == ROOT)));
            let _ = declared;
            if self.d.home(n) != Some(target) {
                let p = self.append_pos(target);
                self.insert_stmt(target, p, bare(n));
            }
        }
        self.rebuild();
        for n in &moving {
            if self.d.home(n) != Some(target) {
                return Err(inv("This state is also mentioned in another composite state, so it cannot be moved."));
            }
        }
        Ok(())
    }

    fn subtree_contains_target(&self, moving: &[String], target: ScopeId) -> bool {
        moving.iter().any(|n| {
            let Some(loc) = self.d.states.get(n).and_then(|s| s.composite) else { return false };
            match self.stmt(loc).map(|s| &s.kind) {
                Some(StmtKind::State(StateStmt { body: Some(b), .. })) => b.scopes.iter().any(|&s| self.subtree(s).contains(&target)),
                _ => false,
            }
        })
    }
}

/// The scope of a statement uid, for tests.
#[allow(dead_code)]
pub(super) fn scope_of_uid(m: &StateDiagram, uid: u64) -> Option<ScopeId> {
    let map: HashMap<u64, ScopeId> = m.scopes.iter().enumerate().flat_map(|(i, s)| s.stmts.iter().map(move |st| (st.uid, i))).collect();
    map.get(&uid).copied()
}

//! Text edits for `RemoveElements`: delete the statements of everything the command removed
//! (the elements themselves and what the model removed with them: relationships, notes, members
//! of a boundary, styling of removed ids). A statement that also declares something that stays,
//! such as `actor A, B` when only `A` goes, has no minimal edit and the plan is dropped.

use super::plan::{replace, Cx};
use alp_core::ElementId;
use alp_mermaid_common::diag::{Span, TextEdit};
use std::collections::HashSet;

fn inside(inner: &Span, outer: &Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end && inner != outer
}

impl Cx<'_> {
    pub(super) fn remove(&self, _ids: &[ElementId]) -> Option<Vec<TextEdit>> {
        let (m, a) = (self.m, self.a);
        let mut gone: HashSet<&str> = HashSet::new();
        let mut stmts: Vec<Span> = Vec::new();
        let mut blocks: Vec<Span> = Vec::new();
        for e in m.entities.values().filter(|e| !a.entities.contains_key(&e.id)) {
            gone.insert(&e.id);
            stmts.extend(e.occs.iter().map(|o| o.stmt.clone()));
        }
        for b in m.boundaries.iter().filter(|b| !a.boundaries.iter().any(|x| x.eid == b.eid)) {
            gone.insert(&b.id);
            blocks.push(b.block.clone());
        }
        for j in m.jsons.iter().filter(|j| !a.jsons.iter().any(|x| x.eid == j.eid)) {
            gone.insert(&j.id);
            stmts.push(j.stmt.clone());
        }
        for n in m.notes.iter().filter(|n| !a.notes.iter().any(|x| x.eid == n.eid)) {
            stmts.push(n.stmt.clone());
        }
        for r in m.rels.iter().filter(|r| !a.rels.iter().any(|x| x.eid == r.eid)) {
            if let Some(id) = &r.id {
                gone.insert(id);
            }
            stmts.push(r.stmt.clone());
        }
        for x in &m.meta_assigns {
            if gone.contains(x.target.as_str()) {
                stmts.push(x.stmt.clone());
            }
        }
        for s in m.styles.iter().filter(|s| gone.contains(s.target.as_str())) {
            stmts.push(s.stmt.clone());
        }
        let mut out: Vec<TextEdit> = Vec::new();
        for c in &m.class_assigns {
            let keep: Vec<&String> = c.targets.iter().filter(|t| !gone.contains(t.as_str())).collect();
            if keep.is_empty() {
                stmts.push(c.stmt.clone());
            } else if keep.len() != c.targets.len() {
                let list: Vec<&str> = keep.iter().map(|s| s.as_str()).collect();
                out.push(replace(&c.stmt, format!("class {} {}", list.join(","), c.classes.join(","))));
            }
        }
        stmts.retain(|s| !blocks.iter().any(|b| inside(s, b) || s == b));
        stmts.sort_by_key(|s| (s.start, s.end));
        stmts.dedup();
        for s in &stmts {
            let survivor_declares = a
                .entities
                .values()
                .any(|e| e.occs.iter().any(|o| o.declares && &o.stmt == s));
            if survivor_declares {
                return None;
            }
            out.push(self.delete_stmt(s)?);
        }
        for b in &blocks {
            out.push(self.delete_stmt(b)?);
        }
        out.sort_by_key(|e| (e.range.start, e.range.end));
        Some(out)
    }
}

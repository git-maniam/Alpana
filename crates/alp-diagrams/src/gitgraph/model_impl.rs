//! `DiagramModel` for [`GitGraph`]: elements, properties and validation.
//!
//! Elements are the branches (lanes) and the commits, merges and cherry-picks (dots). A `checkout`
//! has no element: it is the glue the editor writes and removes as needed.

use super::model::GitGraph;
use super::replay::CommitKind;
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The element kind string of a commit record.
pub fn kind_name(k: CommitKind) -> &'static str {
    match k {
        CommitKind::Merge => "merge",
        CommitKind::CherryPick => "cherry-pick",
        _ => "commit",
    }
}

impl GitGraph {
    /// The element id of lane `lane`.
    pub fn lane_eid(&self, lane: usize) -> ElementId {
        match self.rp.lanes.get(lane).and_then(|l| l.stmt) {
            Some(i) => self.stmts[i].eid,
            None => self.main_eid,
        }
    }

    /// The lane an element id stands for.
    pub fn lane_of_eid(&self, id: ElementId) -> Option<usize> {
        if id == self.main_eid {
            return Some(0);
        }
        let i = *self.index.get(&id)?;
        self.rp.lane_of_stmt[i]
    }

    /// The commit record an element id stands for.
    pub fn commit_of_eid(&self, id: ElementId) -> Option<usize> {
        let i = *self.index.get(&id)?;
        self.rp.commit_of_stmt[i]
    }

    /// The element id of commit `c`.
    pub fn commit_eid(&self, c: usize) -> ElementId {
        self.stmts[self.rp.commits[c].stmt].eid
    }
}

impl DiagramModel for GitGraph {
    fn kind_id(&self) -> DiagramTypeId {
        GitGraph::type_id()
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out = Vec::with_capacity(self.stmts.len() + 1);
        let mut ord: HashMap<&'static str, u32> = HashMap::new();
        let mut next = |k: &'static str| {
            let o = ord.entry(k).or_insert(0);
            *o += 1;
            *o - 1
        };
        out.push(ElementRef {
            id: self.main_eid,
            kind: ElementKind::new("branch"),
            mermaid_id: Some(self.main_name.clone()),
            label: self.main_name.clone(),
            parent: None,
            ends: None,
            layout_key: format!("branch:{}", self.main_name),
            ordinal: next("branch"),
            is_container: false,
        });
        for (i, st) in self.stmts.iter().enumerate() {
            if let Some(lane) = self.rp.lane_of_stmt[i] {
                let name = self.rp.lanes[lane].name.clone();
                out.push(ElementRef {
                    id: st.eid,
                    kind: ElementKind::new("branch"),
                    mermaid_id: Some(name.clone()),
                    label: name.clone(),
                    parent: None,
                    ends: None,
                    layout_key: format!("branch:{name}"),
                    ordinal: next("branch"),
                    is_container: false,
                });
            } else if let Some(c) = self.rp.commit_of_stmt[i] {
                let rec = &self.rp.commits[c];
                let kind = kind_name(rec.kind);
                let id = st.cmd().and_then(|c| c.get("id")).unwrap_or("");
                let own = rec.kind != CommitKind::CherryPick && !id.is_empty();
                let n = next(kind);
                out.push(ElementRef {
                    id: st.eid,
                    kind: ElementKind::new(kind),
                    mermaid_id: own.then(|| id.to_owned()),
                    label: if own { id.to_owned() } else { String::new() },
                    parent: Some(self.lane_eid(rec.lane)),
                    ends: None,
                    layout_key: format!("{kind}#{n}"),
                    ordinal: n,
                    is_container: false,
                });
            }
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(lane) = self.lane_of_eid(id) {
            let l = &self.rp.lanes[lane];
            return match key {
                // A branch is renamed through `name` (every mention follows); `label` is left
                // unset so a label edit of the first element never means a rename. The canvas
                // still renames a lane through `SetProperty` `label`, which `apply` accepts.
                "name" => Some(s(&l.name)),
                "order" if lane != 0 => l.order.map(PropValue::Int),
                _ => None,
            };
        }
        let (_, st) = self.stmt_of(id)?;
        let cmd = st.cmd()?;
        let c = self.commit_of_eid(id)?;
        let rec = &self.rp.commits[c];
        let first_tag = || s(cmd.all("tag").first().copied().unwrap_or(""));
        match (rec.kind, key) {
            (_, "lane") => Some(s(&self.rp.lanes[rec.lane].name)),
            (_, "tag") => Some(first_tag()),
            (CommitKind::CherryPick, "commit") => Some(s(cmd.get("id").unwrap_or(""))),
            (CommitKind::CherryPick, "parent") => Some(s(cmd.get("parent").unwrap_or(""))),
            (CommitKind::CherryPick, _) => None,
            (_, "label" | "id") => Some(s(cmd.get("id").unwrap_or(""))),
            (CommitKind::Merge, "type") => Some(s(cmd.get("type").unwrap_or("NORMAL"))),
            (CommitKind::Merge, "branch") => cmd.name.as_ref().map(|n| s(&n.text)),
            (CommitKind::Merge, _) => None,
            (_, "type") => Some(s(cmd.get("type").unwrap_or("NORMAL"))),
            (_, "message") => Some(s(cmd.get("msg").unwrap_or(""))),
            _ => None,
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "direction" => Some(s(self.dir().word())),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        self.rp
            .diags
            .iter()
            .map(|d| {
                let span = self.stmts.get(d.stmt).map_or(0..0, |s| s.span.clone());
                Diagnostic::new(d.severity, span, d.code, d.message.clone())
            })
            .collect()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        self.main_eid = map.get(&self.main_eid).copied().unwrap_or(self.main_eid);
        let mut used: Vec<u64> = map.values().map(|e| e.0).collect();
        used.push(self.main_eid.0);
        let mut next = used.iter().copied().max().unwrap_or(0);
        for st in &mut self.stmts {
            st.eid = match map.get(&st.eid) {
                Some(n) => *n,
                None => {
                    next += 1;
                    ElementId(next)
                }
            };
        }
        self.reindex();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

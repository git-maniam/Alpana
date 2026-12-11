//! Block moves: `Reorder` of a container block and a minimal `Reparent` of a node that is
//! declared alone on its line. Everything else falls back to regeneration.

use super::Cx;
use alp_core::ElementId;
use alp_mermaid_common::diag::{Span, TextEdit};

impl Cx<'_> {
    /// Move a container block, with its comments and everything inside, to just before its
    /// sibling `before`, or after the last sibling when `None`.
    pub(super) fn reorder(
        &self,
        id: ElementId,
        before: Option<ElementId>,
    ) -> Option<Vec<TextEdit>> {
        let f = self.f;
        let s = f.subgraph_by_eid(id).filter(|s| s.semantic)?;
        let moved = self.whole_lines(&s.spans.block)?;
        if !self.text.get(moved.clone())?.ends_with('\n') {
            return None;
        }
        // The sibling blocks in source order.
        let mut siblings: Vec<(&crate::model::Subgraph, Span)> = Vec::new();
        for x in f
            .subgraphs
            .iter()
            .filter(|x| x.semantic && x.parent == s.parent)
        {
            siblings.push((x, self.whole_lines(&x.spans.block)?));
        }
        siblings.sort_by_key(|(_, lines)| lines.start);
        let at = match before {
            Some(b) => {
                let (_, lines) = siblings.iter().find(|(x, _)| x.eid == b)?;
                lines.start
            }
            None => siblings.last()?.1.end,
        };
        if at == moved.start || at == moved.end {
            return None;
        }
        let text = self.text.get(moved.clone())?.to_string();
        Some(vec![
            TextEdit {
                range: moved,
                new_text: String::new(),
            },
            TextEdit {
                range: at..at,
                new_text: text,
            },
        ])
    }

    /// Move a node's declaration line into the container `parent` (or to the top level), when
    /// the node is declared alone on its line and nothing else is on the line.
    pub(super) fn reparent(
        &self,
        ids: &[ElementId],
        parent: Option<ElementId>,
    ) -> Option<Vec<TextEdit>> {
        let f = self.f;
        let [id] = ids else { return None };
        let n = f.node_by_eid(*id)?;
        let stmt = &n.spans.stmt;
        let alone = f.edges.iter().all(|e| e.spans.stmt != *stmt)
            && f.nodes.values().filter(|o| o.spans.stmt == *stmt).count() == 1;
        if !alone || stmt.is_empty() {
            return None;
        }
        let lines = self.whole_lines(stmt)?;
        let line = self.text.get(stmt.clone())?.trim().to_string();
        let target = match parent {
            Some(p) => Some(f.subgraph_by_eid(p).filter(|s| s.semantic)?.name.as_str()),
            None => None,
        };
        if target == n.parent.as_deref() {
            return None;
        }
        let insert = self.insertion(target, false, &|_| line.clone())?;
        // The removal and the insertion must not touch.
        if insert.range.start >= lines.start && insert.range.start <= lines.end {
            return None;
        }
        Some(vec![
            TextEdit {
                range: lines,
                new_text: String::new(),
            },
            insert,
        ])
    }
}

//! Metadata edits: setting and removing `key: value` entries of the `@{ }` blocks of nodes,
//! edges and containers, singly or as one batch.
//!
//! An existing entry is changed in place (its value only), a removed entry takes its separator
//! with it, and new entries are appended in one insertion at the end of the last block. An
//! element without a block gets one: after the node's own text, or on a new line for an edge or
//! a container. Every plan is verified by the caller.

use super::Cx;
use crate::edits::meta_for;
use crate::model::{DataSpans, LabelSite, MetaValue, ShapeSite};
use crate::serialize::meta_value;
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::diag::{Span, TextEdit};

/// One metadata change: the key and its new value, `None` to remove it.
pub(super) type Change = (String, Option<MetaValue>);

/// Where an element's `@{ }` blocks are and how to add one.
struct Target<'a> {
    name: &'a str,
    data: &'a [DataSpans],
    /// Where a new block goes when `data` is empty, and whether it is a new line.
    new_block: NewBlock,
}

enum NewBlock {
    /// Directly after the node's own text.
    Inline(usize),
    /// On a new line after the statement or block ending here, at this indent source offset.
    Line { after: usize, indent_at: usize },
    /// Not possible (an edge without an id).
    No,
}

impl Cx<'_> {
    /// The key and value a `SetProperty` stands for in the metadata of the element, or `None`
    /// when the key is one of the element's own properties (id, label, shape, ...).
    pub(super) fn meta_change(
        &self,
        id: ElementId,
        key: &str,
        value: &PropValue,
    ) -> Option<Change> {
        let f = self.f;
        if f.node_by_eid(id).is_some() {
            return (!matches!(key, "id" | "label" | "shape" | "markdown" | "classes"))
                .then(|| (key.to_string(), meta_for(key, value)));
        }
        if f.edge_by_eid(id).is_some() {
            return (!matches!(
                key,
                "id" | "label"
                    | "markdown"
                    | "line"
                    | "start_marker"
                    | "end_marker"
                    | "min_len"
                    | "classes"
            ))
            .then(|| (key.to_string(), meta_for(key, value)));
        }
        f.subgraph_by_eid(id)?;
        match key {
            "id" | "title" | "label" | "markdown" | "direction" | "classes" => None,
            "collapsed" => Some((
                "view".to_string(),
                matches!(value, PropValue::Bool(true)).then(|| MetaValue::bare("collapsed")),
            )),
            _ => Some((key.to_string(), meta_for(key, value))),
        }
    }

    /// A `Batch` of metadata `SetProperty` commands on one element, planned as one rewrite.
    pub(super) fn meta_batch(&self, cmds: &[ModelCommand]) -> Option<Vec<TextEdit>> {
        let mut target: Option<ElementId> = None;
        let mut changes: Vec<Change> = Vec::new();
        for c in cmds {
            let ModelCommand::SetProperty { ids, key, value } = c else {
                return None;
            };
            let [id] = ids.as_slice() else { return None };
            if target.is_some_and(|t| t != *id) {
                return None;
            }
            target = Some(*id);
            let change = self.meta_change(*id, key, value)?;
            // A later change of the same key wins.
            changes.retain(|(k, _)| *k != change.0);
            changes.push(change);
        }
        self.meta_edits(target?, &changes)
    }

    /// The edits that bring the metadata of element `id` to `changes`.
    pub(super) fn meta_edits(&self, id: ElementId, changes: &[Change]) -> Option<Vec<TextEdit>> {
        let t = self.target(id)?;
        let mut edits: Vec<TextEdit> = Vec::new();
        let mut appended: Vec<String> = Vec::new();
        // Entries to remove, per block.
        let mut removed: Vec<Vec<usize>> = vec![Vec::new(); t.data.len()];
        for (key, value) in changes {
            let mut found = false;
            for (bi, d) in t.data.iter().enumerate() {
                for (ei, e) in d.entries.iter().enumerate().filter(|(_, e)| e.key == *key) {
                    found = true;
                    match value {
                        Some(m) => edits.push(TextEdit {
                            range: e.value_span.clone(),
                            new_text: meta_value(m),
                        }),
                        None => removed[bi].push(ei),
                    }
                }
            }
            if let (false, Some(m)) = (found, value) {
                appended.push(format!("{key}: {}", meta_value(m)));
            }
        }
        for (bi, idx) in removed.iter().enumerate() {
            if !idx.is_empty() {
                edits.extend(self.removal(&t, &t.data[bi], idx)?);
            }
        }
        if !appended.is_empty() {
            edits.push(self.append(&t, &appended)?);
        }
        (!edits.is_empty()).then_some(edits)
    }

    fn target(&self, id: ElementId) -> Option<Target<'_>> {
        let f = self.f;
        if let Some(n) = f.node_by_eid(id) {
            let mut end = n.spans.id.end;
            if let ShapeSite::Classic { close, .. } = &n.spans.shape {
                end = end.max(close.end);
            }
            if let LabelSite::Classic(sp) = &n.spans.label {
                end = end.max(sp.end);
            }
            for m in &n.spans.class_marks {
                end = end.max(m.end);
            }
            return Some(Target {
                name: &n.name,
                data: &n.spans.data,
                new_block: NewBlock::Inline(end),
            });
        }
        if let Some(e) = f.edge_by_eid(id) {
            return Some(Target {
                name: e.name.as_deref()?,
                data: &e.spans.data,
                new_block: if e.name.is_some() {
                    NewBlock::Line {
                        after: e.spans.stmt.end,
                        indent_at: e.spans.stmt.start,
                    }
                } else {
                    NewBlock::No
                },
            });
        }
        let s = f.subgraph_by_eid(id)?;
        Some(Target {
            name: &s.name,
            data: &s.spans.data,
            new_block: if s.spans.end.is_some() && s.explicit_id {
                NewBlock::Line {
                    after: s.spans.block.end,
                    indent_at: s.spans.block.start,
                }
            } else {
                NewBlock::No
            },
        })
    }

    /// Remove the entries `idx` of block `d`: runs of entries go with one separator; a block
    /// that would be empty goes entirely.
    fn removal(&self, t: &Target<'_>, d: &DataSpans, idx: &[usize]) -> Option<Vec<TextEdit>> {
        let n = d.entries.len();
        let gone = |i: usize| idx.contains(&i);
        if (0..n).all(gone) {
            // A statement that is only `id@{ ... }` goes as whole lines; otherwise just the block
            // and the whitespace before it.
            let before = self.text.get(d.stmt.start..d.block.start)?.trim();
            if before == t.name && d.stmt.end == d.block.end {
                return Some(vec![TextEdit {
                    range: self.whole_lines(&d.stmt)?,
                    new_text: String::new(),
                }]);
            }
            let head = self.text.get(..d.block.start)?.trim_end().len();
            return Some(vec![TextEdit {
                range: head..d.block.end,
                new_text: String::new(),
            }]);
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i < n {
            if !gone(i) {
                i += 1;
                continue;
            }
            let first = i;
            while i < n && gone(i) {
                i += 1;
            }
            // `i` is the first kept entry after the run, or `n`.
            let range: Span = if i < n {
                d.entries[first].key_span.start..d.entries[i].key_span.start
            } else {
                d.entries[first - 1].value_span.end..d.entries[n - 1].value_span.end
            };
            out.push(TextEdit {
                range,
                new_text: String::new(),
            });
        }
        Some(out)
    }

    /// One insertion that adds `items` (`key: value`) to the element.
    fn append(&self, t: &Target<'_>, items: &[String]) -> Option<TextEdit> {
        if let Some(d) = t.data.last() {
            return Some(match d.entries.last() {
                Some(e) => TextEdit {
                    range: e.value_span.end..e.value_span.end,
                    new_text: format!(", {}", items.join(", ")),
                },
                None => {
                    let at = d.block.start + 2;
                    TextEdit {
                        range: at..at,
                        new_text: format!(" {}", items.join(", ")),
                    }
                }
            });
        }
        let block = format!("@{{ {} }}", items.join(", "));
        match t.new_block {
            NewBlock::Inline(at) => Some(TextEdit {
                range: at..at,
                new_text: block,
            }),
            NewBlock::Line { after, indent_at } => {
                let indent = self.indent_at(indent_at);
                let at = self
                    .line_end(after.saturating_sub(1))
                    .max(self.line_end(after));
                Some(TextEdit {
                    range: at..at,
                    new_text: format!("{}{indent}{}{block}", self.eol, t.name),
                })
            }
            NewBlock::No => None,
        }
    }
}

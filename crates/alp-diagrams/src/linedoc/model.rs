//! The model of a line-oriented kind: a header and a list of statements with depths.

use super::{Grammar, LineItem};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// Id of the header entry. It is not an element, so it must never collide with the ids the
/// engine hands out (small integers) or draft edges (bit 62).
pub const HEADER_ID: ElementId = ElementId(1 << 61);

/// First id of statements that are not elements (decorations). Disjoint from element ids, so
/// reconciliation (which renumbers elements only) can never collide with them.
const RAW_BASE: u64 = 1 << 60;

/// One statement with its place in the document.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry<I> {
    /// Stable element id.
    pub id: ElementId,
    /// The statement.
    pub item: I,
    /// Indentation level (0 = first level under the header). Meaningless for the header.
    pub depth: usize,
    /// The statement's line in the source (indentation included, newline excluded); empty for
    /// statements that were not parsed from source.
    pub span: Span,
    /// Ids of the statement's parts (the points of a series, …), one per `LineItem::parts`.
    pub parts: Vec<ElementId>,
}

/// The semantic model: `entries[0]` is always the header.
pub struct LineModel<G: Grammar> {
    /// Header first, then the statements in source order.
    pub entries: Vec<Entry<G::Item>>,
    next_id: u64,
    next_raw: u64,
    spans: SpanMap,
}

impl<G: Grammar> Clone for LineModel<G> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            next_id: self.next_id,
            next_raw: self.next_raw,
            spans: self.spans.clone(),
        }
    }
}

impl<G: Grammar> LineModel<G> {
    /// An empty document.
    #[must_use]
    pub fn new() -> Self {
        let mut m = Self {
            entries: Vec::new(),
            next_id: 1,
            next_raw: RAW_BASE,
            spans: SpanMap::default(),
        };
        m.entries.push(Entry {
            id: HEADER_ID,
            item: G::empty_header(),
            depth: 0,
            span: 0..0,
            parts: Vec::new(),
        });
        m
    }

    /// A fresh element id.
    pub fn alloc_id(&mut self) -> ElementId {
        let id = ElementId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Appends a parsed statement.
    pub(super) fn push_parsed(&mut self, item: G::Item, depth: usize, span: Span) {
        let id = if item.kind() == "raw" {
            self.next_raw += 1;
            ElementId(self.next_raw)
        } else {
            self.alloc_id()
        };
        self.entries.push(Entry {
            id,
            item,
            depth,
            span,
            parts: Vec::new(),
        });
    }

    /// Replaces the header (parse time).
    pub(super) fn set_header(&mut self, item: G::Item, span: Span) {
        self.entries[0].item = item;
        self.entries[0].span = span;
    }

    /// Gives every statement one id per part, allocating or dropping as the part count changed.
    pub(super) fn sync_parts(&mut self) {
        for i in 0..self.entries.len() {
            let n = self.entries[i].item.parts().len();
            while self.entries[i].parts.len() < n {
                let id = self.alloc_id();
                self.entries[i].parts.push(id);
            }
            self.entries[i].parts.truncate(n);
        }
    }

    /// Rebuilds the span map (a part maps to its statement's line).
    pub(super) fn rebuild_spans(&mut self) {
        self.sync_parts();
        let mut spans = std::collections::HashMap::new();
        for e in self.entries.iter().filter(|e| !e.span.is_empty()) {
            spans.insert(e.id, e.span.clone());
            for p in &e.parts {
                spans.insert(*p, e.span.clone());
            }
        }
        self.spans = SpanMap { spans };
    }

    /// What `id` names: a statement, or part `k` of statement `i`.
    fn resolve(&self, id: ElementId) -> Option<(usize, Option<usize>)> {
        for (i, e) in self.entries.iter().enumerate() {
            if e.id == id {
                return Some((i, None));
            }
            if let Some(k) = e.parts.iter().position(|p| *p == id) {
                return Some((i, Some(k)));
            }
        }
        None
    }

    /// The statement and part index behind an element id.
    #[must_use]
    pub fn locate(&self, id: ElementId) -> Option<(usize, Option<usize>)> {
        self.resolve(id)
    }

    /// The header statement.
    #[must_use]
    pub fn header(&self) -> &G::Item {
        &self.entries[0].item
    }

    /// Index of the entry with `id`.
    #[must_use]
    pub fn index_of(&self, id: ElementId) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    /// The entry with `id`.
    #[must_use]
    pub fn entry(&self, id: ElementId) -> Option<&Entry<G::Item>> {
        self.index_of(id).map(|i| &self.entries[i])
    }

    /// One past the last entry of the subtree rooted at `i` (the entry plus deeper ones after it).
    #[must_use]
    pub fn subtree_end(&self, i: usize) -> usize {
        if i == 0 {
            return 1;
        }
        let d = self.entries[i].depth;
        let mut j = i + 1;
        while j < self.entries.len() && self.entries[j].depth > d {
            j += 1;
        }
        j
    }

    /// Index of the parent of entry `i`, or `None` at the top level.
    #[must_use]
    pub fn parent_of(&self, i: usize) -> Option<usize> {
        let d = self.entries[i].depth;
        (1..i).rev().find(|&j| self.entries[j].depth < d)
    }

    /// Statements (not the header), in source order.
    pub fn statements(&self) -> impl Iterator<Item = &Entry<G::Item>> {
        self.entries.iter().skip(1)
    }

    fn index(&self, id: ElementId) -> Result<usize, ModelError> {
        match self.index_of(id) {
            Some(0) | None => Err(ModelError::UnknownElement),
            Some(i) => Ok(i),
        }
    }

    /// Moves the subtree of `id` to the end of `parent`'s children (or the top level).
    fn reparent_one(&mut self, id: ElementId, parent: Option<ElementId>) -> Result<(), ModelError> {
        let i = self.index(id)?;
        let (new_top, p_idx) = match parent {
            Some(pid) => {
                let pi = self.index(pid)?;
                if pi >= i && pi < self.subtree_end(i) {
                    return Err(ModelError::Invalid(
                        "cannot move an element into itself".to_owned(),
                    ));
                }
                (self.entries[pi].depth + 1, Some(pi))
            }
            None => (0, None),
        };
        let block_len = self.subtree_end(i) - i;
        let end_target = match p_idx {
            Some(pi) => self.subtree_end(pi),
            None => self.entries.len(),
        };
        let at = if end_target > i {
            end_target - block_len
        } else {
            end_target
        };
        let block = self.take_subtree(i);
        self.insert_subtree(at, block, new_top);
        Ok(())
    }

    fn insert_subtree(&mut self, at: usize, mut block: Vec<Entry<G::Item>>, new_top: usize) {
        let old_top = block.first().map_or(0, |e| e.depth);
        for e in &mut block {
            e.depth = e.depth - old_top + new_top;
            e.span = 0..0;
        }
        let tail = self.entries.split_off(at.min(self.entries.len()));
        self.entries.extend(block);
        self.entries.extend(tail);
    }

    fn take_subtree(&mut self, i: usize) -> Vec<Entry<G::Item>> {
        let end = self.subtree_end(i);
        self.entries.drain(i..end).collect()
    }

    fn apply_one(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        match cmd {
            ModelCommand::AddElement {
                kind,
                props,
                parent,
                ..
            } => {
                let p = match parent {
                    Some(id) => Some(self.index(*id)?),
                    None => None,
                };
                if let Some(pi) = p {
                    let done = self.entries[pi]
                        .item
                        .add_part(&kind.0, props)
                        .map_err(ModelError::Invalid)?;
                    if done {
                        return Ok(());
                    }
                }
                let (item, depth) =
                    G::build(&kind.0, props, self, p).map_err(ModelError::Invalid)?;
                let at = G::insert_index(self, &item, p).clamp(1, self.entries.len());
                let mut block = vec![(item.clone(), depth)];
                block.extend(
                    G::trailing(&item)
                        .into_iter()
                        .map(|(i, rel)| (i, depth + rel)),
                );
                for (k, (it, d)) in block.into_iter().enumerate() {
                    let id = if it.kind() == "raw" {
                        self.next_raw += 1;
                        ElementId(self.next_raw)
                    } else {
                        self.alloc_id()
                    };
                    self.entries.insert(
                        at + k,
                        Entry {
                            id,
                            item: it,
                            depth: d,
                            span: 0..0,
                            parts: Vec::new(),
                        },
                    );
                }
            }
            ModelCommand::RemoveElements { ids, keep_children } => {
                let mut idx = Vec::new();
                let mut part_hits: Vec<(usize, usize)> = Vec::new();
                for id in ids {
                    match self.resolve(*id) {
                        Some((0, _)) | None => return Err(ModelError::UnknownElement),
                        Some((i, None)) => idx.push(i),
                        Some((i, Some(k))) => part_hits.push((i, k)),
                    }
                }
                // Parts of one statement go from the highest index down so indices stay valid.
                part_hits.sort_unstable();
                for &(i, k) in part_hits.iter().rev() {
                    if idx.contains(&i) {
                        continue;
                    }
                    self.entries[i]
                        .item
                        .remove_part(k)
                        .map_err(ModelError::Invalid)?;
                    let n = self.entries[i].parts.len();
                    if n > 0 {
                        self.entries[i].parts.remove(k.min(n - 1));
                    }
                }
                idx.sort_unstable();
                idx.dedup();
                for &i in idx.iter().rev() {
                    if i >= self.entries.len() {
                        continue;
                    }
                    if *keep_children {
                        let end = self.subtree_end(i);
                        for e in &mut self.entries[i + 1..end] {
                            e.depth = e.depth.saturating_sub(1);
                        }
                        self.entries.remove(i);
                    } else {
                        let end = self.subtree_end(i);
                        self.entries.drain(i..end);
                    }
                }
            }
            ModelCommand::SetProperty { ids, key, value } => {
                let targets = ids
                    .iter()
                    .map(|id| self.resolve(*id).ok_or(ModelError::UnknownElement))
                    .collect::<Result<Vec<_>, _>>()?;
                for (i, part) in targets {
                    let r = match part {
                        None => match G::set_hook(self, i, key, value) {
                            Some(r) => r,
                            None => self.entries[i].item.set(key, value),
                        },
                        Some(k) => match G::set_part_hook(self, i, k, key, value) {
                            Some(r) => r,
                            None => self.entries[i].item.set_part(k, key, value),
                        },
                    };
                    r.map_err(ModelError::Invalid)?;
                }
            }
            ModelCommand::SetDiagramProperty { key, value } => {
                self.entries[0]
                    .item
                    .set(key, value)
                    .map_err(ModelError::Invalid)?;
            }
            ModelCommand::Connect { from, to, props } => {
                let end = |id: ElementId| match self.resolve(id) {
                    Some((0, _)) | None => Err(ModelError::UnknownElement),
                    Some(r) => Ok(r),
                };
                let (f, t) = (end(*from)?, end(*to)?);
                if G::branches() {
                    if f.1.is_some() || t.1.is_some() {
                        return Err(ModelError::Invalid(
                            "a branch connects whole nodes".to_owned(),
                        ));
                    }
                    let (fi, ti) = (f.0, t.0);
                    if fi == ti {
                        return Err(ModelError::Invalid(
                            "a node cannot branch to itself".to_owned(),
                        ));
                    }
                    if fi > ti && fi < self.subtree_end(ti) {
                        return Err(ModelError::Invalid(
                            "that would make the node its own ancestor".to_owned(),
                        ));
                    }
                    if self.parent_of(ti) == Some(fi) {
                        return Err(ModelError::Invalid(
                            "already a branch of this node".to_owned(),
                        ));
                    }
                    G::can_branch(self, fi, ti).map_err(ModelError::Invalid)?;
                    let (pid, cid) = (self.entries[fi].id, self.entries[ti].id);
                    return self.reparent_one(cid, Some(pid));
                }
                let (item, depth) = G::connect(self, f, t, props).map_err(ModelError::Invalid)?;
                let at = G::insert_index(self, &item, None);
                let id = self.alloc_id();
                self.entries.insert(
                    at.clamp(1, self.entries.len()),
                    Entry {
                        id,
                        item,
                        depth,
                        span: 0..0,
                        parts: Vec::new(),
                    },
                );
            }
            ModelCommand::Reconnect { .. } => return Err(ModelError::Unsupported),
            ModelCommand::Reorder { id, before } => {
                let i = self.index(*id)?;
                let top = self.entries[i].depth;
                let target_before = match before {
                    Some(b) => {
                        let bi = self.index(*b)?;
                        if bi >= i && bi < self.subtree_end(i) {
                            return Err(ModelError::Invalid(
                                "cannot move an element before itself".to_owned(),
                            ));
                        }
                        Some(bi)
                    }
                    None => None,
                };
                // Where the block goes, measured after it is lifted out.
                let block_len = self.subtree_end(i) - i;
                let depth;
                let mut at = match target_before {
                    Some(bi) => {
                        depth = self.entries[bi].depth;
                        if bi > i {
                            bi - block_len
                        } else {
                            bi
                        }
                    }
                    None => {
                        depth = top;
                        match self.parent_of(i) {
                            Some(p) => {
                                let e = self.subtree_end(p);
                                if e > i {
                                    e - block_len
                                } else {
                                    e
                                }
                            }
                            None => self.entries.len() - block_len,
                        }
                    }
                };
                let block = self.take_subtree(i);
                at = at.min(self.entries.len());
                self.insert_subtree(at, block, depth);
            }
            ModelCommand::Reparent { ids, parent } => {
                for id in ids {
                    self.reparent_one(*id, *parent)?;
                }
            }
            ModelCommand::Batch(cmds) => {
                for c in cmds {
                    self.apply_one(c)?;
                }
            }
        }
        Ok(())
    }
}

impl<G: Grammar> Default for LineModel<G> {
    fn default() -> Self {
        Self::new()
    }
}

impl<G: Grammar> DiagramModel for LineModel<G> {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId(G::id())
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        let step = style.indent.max(1);
        let mut out = String::new();
        for e in &self.entries {
            if e.item.is_header() {
                out.push_str(&e.item.format());
            } else {
                let level = e.depth + 1 - usize::from(e.item.outdent() && e.depth > 0);
                out.push_str(&" ".repeat(step * level));
                out.push_str(&e.item.format());
            }
            out.push('\n');
        }
        out
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        let backup = (self.entries.clone(), self.next_id);
        let r = self.apply_one(cmd).and_then(|()| {
            G::normalize(self);
            G::check(self).map_err(ModelError::Invalid)
        });
        match r {
            Ok(()) => {
                self.rebuild_spans();
                Ok(())
            }
            Err(e) => {
                self.entries = backup.0;
                self.next_id = backup.1;
                Err(e)
            }
        }
    }

    fn elements(&self) -> Vec<ElementRef> {
        let name_to_id: HashMap<String, ElementId> = self
            .statements()
            .filter_map(|e| e.item.mermaid_id().map(|n| (n, e.id)))
            .collect();
        let mut seen: HashMap<(&'static str, String), usize> = HashMap::new();
        let mut ordinals: HashMap<&'static str, u32> = HashMap::new();
        let mut out = Vec::new();
        for (i, e) in self.entries.iter().enumerate().skip(1) {
            let kind = e.item.kind();
            if kind == "raw" {
                continue;
            }
            let label = e.item.label();
            let occ = seen.entry((kind, label.clone())).or_insert(0);
            let layout_key = format!("{kind}:{label}#{occ}");
            *occ += 1;
            let ord = ordinals.entry(kind).or_insert(0);
            let ordinal = *ord;
            *ord += 1;
            let ends = e
                .item
                .ends()
                .and_then(|(a, b)| Some((*name_to_id.get(&a)?, *name_to_id.get(&b)?)));
            let entry_key = layout_key.clone();
            out.push(ElementRef {
                id: e.id,
                kind: ElementKind::new(kind),
                mermaid_id: e.item.mermaid_id(),
                label,
                layout_key,
                parent: self.parent_of(i).map(|p| self.entries[p].id),
                ends,
                ordinal,
                is_container: self.subtree_end(i) > i + 1,
            });
            for (k, (pid, info)) in e.parts.iter().zip(e.item.parts()).enumerate() {
                let ord = ordinals.entry(info.kind).or_insert(0);
                let ordinal = *ord;
                *ord += 1;
                out.push(ElementRef {
                    id: *pid,
                    kind: ElementKind::new(info.kind),
                    mermaid_id: None,
                    label: info.label,
                    layout_key: format!("{entry_key}/{}:{k}", info.kind),
                    parent: Some(e.id),
                    ends: None,
                    ordinal,
                    is_container: false,
                });
            }
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        match self.resolve(id)? {
            (i, None) => self.entries[i].item.get(key),
            (i, Some(k)) => self.entries[i].item.get_part(k, key),
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        self.entries[0].item.get(key)
    }

    fn validate(&self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.spans
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let map: HashMap<ElementId, ElementId> =
            self.elements().iter().map(|r| (r.id, choose(r))).collect();
        for e in &mut self.entries {
            if let Some(&n) = map.get(&e.id) {
                e.id = n;
            }
            for p in &mut e.parts {
                if let Some(&n) = map.get(p) {
                    *p = n;
                }
            }
        }
        let max = self
            .entries
            .iter()
            .flat_map(|e| std::iter::once(e.id.0).chain(e.parts.iter().map(|p| p.0)))
            .filter(|v| *v < RAW_BASE)
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(max + 1);
        self.rebuild_spans();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

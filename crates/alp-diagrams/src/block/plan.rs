//! Minimal text edits for Block commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. A plan is only
//! returned after [`checked_plan`] has re-parsed the edited text and compared its canonical form
//! with the model after the command, so a plan that does not match becomes `None` and the engine
//! regenerates the body. Batches, reparenting composites and keeping the children of a removed
//! composite have no minimal plan.

use super::model::{Block, Kind};
use super::parser;
use super::serialize::{item_lines, quoted};
use super::syntax::{delimiters, dirs_text};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use std::collections::HashSet;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let b = before.as_any().downcast_ref::<Block>()?;
    let mut after = b.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx {
        b,
        after: &after,
        text: &cst.text,
        eol: cst.eol(),
    };
    let edits = normalise(cx.raw(cmd)?)?;
    if edits.is_empty() {
        return None;
    }
    checked_plan(&cst.text, edits, &expected, canonical_of)
}

/// The canonical body of `text`, or `None` when it has errors or no model.
pub(super) fn canonical_of(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out
                .diagnostics
                .iter()
                .any(|d| d.severity == alp_mermaid_common::Severity::Error)
            {
                return None;
            }
            out.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

fn normalise(mut edits: Vec<TextEdit>) -> Option<Vec<TextEdit>> {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    for w in edits.windows(2) {
        let touching = w[0].range.is_empty() && w[1].range.is_empty() && w[0].range.start == w[1].range.start;
        if w[1].range.start < w[0].range.end || touching {
            return None;
        }
    }
    Some(edits)
}

pub(super) fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit {
        range: range.clone(),
        new_text: text.into(),
    }
}

/// Planning context: the model before and after the command, and the source text.
pub(super) struct Cx<'a> {
    pub b: &'a Block,
    pub after: &'a Block,
    pub text: &'a str,
    pub eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, value } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_property(*id, key, value)?);
                }
                Some(all)
            }
            ModelCommand::SetDiagramProperty { key, .. } if key == "columns" => {
                self.set_columns(None)
            }
            ModelCommand::AddElement { parent, .. } => self.add_element(*parent),
            ModelCommand::Connect { .. } => {
                let e = self.after.edges.last()?;
                let a = self.after.mermaid_id(e.from)?;
                let t = self.after.mermaid_id(e.to)?;
                let line = super::serialize::link_text(a, t, e.style, e.label.as_deref());
                Some(vec![self.append_lines(None, &[line])?])
            }
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to),
            ModelCommand::RemoveElements {
                ids,
                keep_children: false,
            } => self.remove(ids),
            ModelCommand::Reparent { ids, parent } => self.reparent(ids, *parent),
            ModelCommand::Reorder { id, before } => self.reorder(*id, *before),
            _ => None,
        }
    }

    // ---- text helpers ------------------------------------------------------------------

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())]
            .rfind('\n')
            .map_or(0, |i| i + 1)
    }

    fn line_end(&self, pos: usize) -> usize {
        let pos = pos.min(self.text.len());
        match self.text[pos..].find('\n') {
            Some(i) => {
                let end = pos + i;
                if end > 0 && self.text.as_bytes()[end - 1] == b'\r' {
                    end - 1
                } else {
                    end
                }
            }
            None => self.text.len(),
        }
    }

    fn indent_at(&self, pos: usize) -> String {
        let s = self.line_start(pos);
        self.text[s..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    }

    /// The whole lines a span occupies when nothing else is on them.
    fn whole_lines(&self, span: &Span) -> Option<Span> {
        let ls = self.line_start(span.start);
        if !self.text[ls..span.start].trim().is_empty() {
            return None;
        }
        let le = self.line_end(span.end);
        if !self.text[span.end..le].trim().is_empty() {
            return None;
        }
        let next = if le < self.text.len() {
            le + if self.text[le..].starts_with("\r\n") { 2 } else { 1 }
        } else {
            le
        };
        if next == le && ls > 0 {
            let cut = if self.text[..ls].ends_with("\r\n") { 2 } else { 1 };
            return Some(ls - cut..le);
        }
        Some(ls..next)
    }

    /// Delete a statement: its whole lines when alone on them, else the token and the blanks
    /// that separate it from its neighbour.
    fn delete_span(&self, s: &Span) -> TextEdit {
        if let Some(w) = self.whole_lines(s) {
            return replace(&w, "");
        }
        let bytes = self.text.as_bytes();
        let mut end = s.end;
        while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
            end += 1;
        }
        let at_line_end = end >= bytes.len() || matches!(bytes[end], b'\n' | b'\r');
        let mut start = s.start;
        if at_line_end {
            while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
                start -= 1;
            }
            end = s.end;
        }
        replace(&(start..end), "")
    }

    /// The indent of statements at the top level.
    fn root_indent(&self) -> String {
        let after_header = self.b.header_span.end;
        self.text[self.line_end(after_header).min(self.text.len())..]
            .lines()
            .skip(1)
            .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("%%"))
            .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').collect())
            .unwrap_or_else(|| "    ".to_owned())
    }

    /// New lines at the end of a container (`None` is the top level).
    fn append_lines(&self, parent: Option<ElementId>, lines: &[String]) -> Option<TextEdit> {
        match parent {
            None => {
                let at = self.text.trim_end().len().max(self.b.header_span.end);
                let indent = self.root_indent();
                let mut s = String::new();
                for l in lines {
                    s.push_str(self.eol);
                    s.push_str(&indent);
                    s.push_str(l);
                }
                Some(replace(&(at..at), s))
            }
            Some(p) => {
                let c = self.b.items.get(&p)?.comp.as_ref()?;
                if c.end_kw.is_empty() {
                    return None;
                }
                let ls = self.line_start(c.end_kw.start);
                if !self.text[ls..c.end_kw.start].trim().is_empty() {
                    return None;
                }
                let end_indent = self.indent_at(c.end_kw.start);
                let child_indent = self
                    .b
                    .items
                    .get(&p)?
                    .scope
                    .children
                    .first()
                    .and_then(|k| self.decl_start(*k))
                    .filter(|s| self.text[self.line_start(*s)..*s].trim().is_empty())
                    .map(|s| self.indent_at(s))
                    .unwrap_or_else(|| format!("{end_indent}    "));
                let mut s = String::new();
                for l in lines {
                    s.push_str(&child_indent);
                    s.push_str(l);
                    s.push_str(self.eol);
                }
                Some(replace(&(ls..ls), s))
            }
        }
    }

    /// Where the declaration of an item starts.
    fn decl_start(&self, id: ElementId) -> Option<usize> {
        let it = self.b.items.get(&id)?;
        match it.kind {
            Kind::Space => Some(it.site.start),
            Kind::Composite => it.comp.as_ref().map(|c| c.block.start),
            _ => it.mentions.first().map(|m| m.span.start),
        }
    }

    // ---- properties --------------------------------------------------------------------

    fn set_property(&self, id: ElementId, key: &str, value: &PropValue) -> Option<Vec<TextEdit>> {
        let _ = value;
        if let Some((i, e)) = self.b.edge_by_eid(id) {
            let ae = self.after.edges.get(i)?;
            if e.op.is_empty() {
                return None;
            }
            let _ = key;
            let text = match ae.label.as_deref().filter(|l| !l.is_empty()) {
                Some(l) => format!(
                    "{} {} {}",
                    ae.style.opener_text(),
                    quoted(l),
                    ae.style.closer_text()
                ),
                None => ae.style.op_text(),
            };
            return Some(vec![replace(&e.op, text)]);
        }
        let it = self.b.items.get(&id)?;
        let af = self.after.items.get(&id)?;
        match key {
            "label" => self.set_label(it, af),
            "shape" => self.set_shape(it, af),
            "span" => self.set_span(it, af),
            "direction" => {
                let a = it.mentions.first()?.arrow.as_ref()?;
                Some(vec![replace(&a.dirs, dirs_text(&af.dirs))])
            }
            "columns" => self.set_columns(Some(id)),
            "id" => self.rename(it, af),
            _ => None,
        }
    }

    /// The mention whose shape and label count: the last one with a shape, else the first.
    fn shape_mention<'b>(&self, it: &'b super::model::Item) -> Option<&'b super::model::Mention> {
        it.mentions
            .iter()
            .rev()
            .find(|m| m.shape.is_some())
            .or_else(|| it.mentions.first())
    }

    fn set_label(&self, it: &super::model::Item, af: &super::model::Item) -> Option<Vec<TextEdit>> {
        let id = it.id.as_deref()?;
        match it.kind {
            Kind::Arrow => {
                let a = it.mentions.first()?.arrow.as_ref()?;
                Some(vec![replace(&a.quoted, quoted(af.label.as_deref().unwrap_or("")))])
            }
            Kind::Node => {
                let m = self.shape_mention(it)?;
                let text = quoted(af.label.as_deref().unwrap_or(id));
                match &m.shape {
                    Some(s) => Some(vec![replace(&s.quoted, text)]),
                    None if af.label.is_some() => {
                        Some(vec![replace(&(m.id.end..m.id.end), format!("[{text}]"))])
                    }
                    None => None,
                }
            }
            _ => None,
        }
    }

    fn set_shape(&self, it: &super::model::Item, af: &super::model::Item) -> Option<Vec<TextEdit>> {
        let id = it.id.as_deref()?;
        let (open, close) = delimiters(&af.shape)?;
        let m = self.shape_mention(it)?;
        match &m.shape {
            Some(s) => Some(vec![replace(&s.open, open), replace(&s.close, close)]),
            None => {
                let text = quoted(af.label.as_deref().unwrap_or(id));
                Some(vec![replace(&(m.id.end..m.id.end), format!("{open}{text}{close}"))])
            }
        }
    }

    fn set_span(&self, it: &super::model::Item, af: &super::model::Item) -> Option<Vec<TextEdit>> {
        let (colon, at): (Option<Span>, usize) = match it.kind {
            Kind::Space => {
                let text = match af.span {
                    Some(n) => format!("space:{n}"),
                    None => "space".to_owned(),
                };
                return Some(vec![replace(&it.site, text)]);
            }
            Kind::Composite => {
                let c = it.comp.as_ref()?;
                (c.colon.clone(), c.id.as_ref()?.end)
            }
            _ => {
                let m = it.mentions.first()?;
                (m.colon.clone(), m.span.end)
            }
        };
        match (colon, af.span) {
            (Some(c), Some(n)) => Some(vec![replace(&c, format!(":{n}"))]),
            (Some(c), None) => {
                let bytes = self.text.as_bytes();
                let mut start = c.start;
                while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
                    start -= 1;
                }
                Some(vec![replace(&(start..c.end), "")])
            }
            (None, Some(n)) => Some(vec![replace(&(at..at), format!(":{n}"))]),
            (None, None) => None,
        }
    }

    /// `columns` of the composite `id`, or of the top level for `None`.
    fn set_columns(&self, id: Option<ElementId>) -> Option<Vec<TextEdit>> {
        let (stmts, new, header_end) = match id {
            None => (
                &self.b.root.col_stmts,
                self.after.root.columns,
                self.b.header_span.end,
            ),
            Some(i) => {
                let it = self.b.items.get(&i)?;
                (
                    &it.scope.col_stmts,
                    self.after.items.get(&i)?.scope.columns,
                    it.comp.as_ref()?.header.end,
                )
            }
        };
        match new {
            Some(c) if !stmts.is_empty() => {
                let last = stmts.last()?;
                Some(vec![replace(&last.value, c.text())])
            }
            Some(c) => {
                let at = self.line_end(header_end);
                let indent = match id {
                    None => self.root_indent(),
                    Some(i) => {
                        let it = self.b.items.get(&i)?;
                        let first = it.scope.children.first().and_then(|k| self.decl_start(*k));
                        match first {
                            Some(s) if self.text[self.line_start(s)..s].trim().is_empty() => {
                                self.indent_at(s)
                            }
                            _ => format!("{}    ", self.indent_at(it.comp.as_ref()?.header.start)),
                        }
                    }
                };
                Some(vec![replace(
                    &(at..at),
                    format!("{}{indent}columns {}", self.eol, c.text()),
                )])
            }
            None => Some(stmts.iter().map(|s| self.delete_span(&s.stmt)).collect()),
        }
    }

    fn rename(&self, it: &super::model::Item, af: &super::model::Item) -> Option<Vec<TextEdit>> {
        let new = af.id.as_deref()?;
        let mut out = Vec::new();
        match (&it.id, it.kind) {
            (None, Kind::Composite) => {
                let c = it.comp.as_ref()?;
                out.push(replace(&(c.kw.end..c.kw.end), format!(":{new}")));
                return Some(out);
            }
            (None, _) => return None,
            _ => {}
        }
        let old = it.id.as_deref()?;
        for m in &it.mentions {
            out.push(replace(&m.id, new));
        }
        if let Some(c) = it.comp.as_ref().and_then(|c| c.id.clone()) {
            out.push(replace(&c, new));
        }
        for c in &self.b.class_assigns {
            out.extend(c.targets.iter().filter(|t| t.0 == old).map(|t| replace(&t.1, new)));
        }
        for s in &self.b.styles {
            out.extend(s.targets.iter().filter(|t| t.0 == old).map(|t| replace(&t.1, new)));
        }
        Some(out)
    }

    // ---- structure ---------------------------------------------------------------------

    fn add_element(&self, parent: Option<ElementId>) -> Option<Vec<TextEdit>> {
        let mut new: Vec<ElementId> = self
            .after
            .items
            .values()
            .filter(|i| !self.b.items.contains_key(&i.eid) && i.parent == parent)
            .map(|i| i.eid)
            .collect();
        if new.len() != 1 {
            return None;
        }
        let lines = item_lines(self.after, new.pop()?, 0);
        Some(vec![self.append_lines(parent, &lines)?])
    }

    fn reconnect(
        &self,
        edge: ElementId,
        end: alp_core::model::EdgeEnd,
        to: ElementId,
    ) -> Option<Vec<TextEdit>> {
        let (_, e) = self.b.edge_by_eid(edge)?;
        let (item, idx) = match end {
            alp_core::model::EdgeEnd::From => e.left,
            alp_core::model::EdgeEnd::To => e.right,
        };
        let m = self.b.items.get(&item)?.mentions.get(idx)?;
        if idx == 0 || m.shape.is_some() || m.arrow.is_some() || m.colon.is_some() || m.span != m.id {
            return None;
        }
        let new = self.after.mermaid_id(to)?;
        Some(vec![replace(&m.id, new)])
    }

    /// Every item removed by deleting `ids`, with their descendants.
    fn removed_set(&self, ids: &[ElementId]) -> HashSet<ElementId> {
        let mut gone: HashSet<ElementId> = HashSet::new();
        for id in ids {
            if self.b.items.contains_key(id) {
                gone.insert(*id);
                gone.extend(self.b.descendants(*id));
            }
        }
        gone
    }

    fn remove(&self, ids: &[ElementId]) -> Option<Vec<TextEdit>> {
        let gone = self.removed_set(ids);
        let direct: HashSet<ElementId> = ids.iter().copied().collect();
        // Composites that disappear with their whole text block.
        let blocks: Vec<Span> = gone
            .iter()
            .filter_map(|i| self.b.items.get(i))
            .filter(|i| i.kind == Kind::Composite && direct.contains(&i.eid))
            .filter_map(|i| i.comp.as_ref().map(|c| c.block.clone()))
            .collect();
        let inside = |s: &Span| blocks.iter().any(|b| b.start <= s.start && s.end <= b.end);
        let mut out = Vec::new();
        for b in &blocks {
            if !blocks.iter().any(|o| o != b && o.start <= b.start && b.end <= o.end) {
                self.whole_lines(b)?;
                out.push(self.delete_span(b));
            }
        }
        for it in self.b.items.values().filter(|i| gone.contains(&i.eid)) {
            match it.kind {
                Kind::Composite => {}
                Kind::Space => {
                    if !inside(&it.site) {
                        out.push(self.delete_span(&it.site));
                    }
                }
                _ => {
                    for m in it.mentions.iter().filter(|m| !m.in_link) {
                        if !inside(&m.span) {
                            out.push(self.delete_span(&m.span));
                        }
                    }
                }
            }
        }
        for e in &self.b.edges {
            let removed = direct.contains(&e.eid) || gone.contains(&e.from) || gone.contains(&e.to);
            if !removed {
                continue;
            }
            let (l, r) = (
                self.b.items.get(&e.left.0)?.mentions.get(e.left.1)?,
                self.b.items.get(&e.right.0)?.mentions.get(e.right.1)?,
            );
            if inside(&l.span) && inside(&r.span) {
                continue;
            }
            if e.chained {
                return None;
            }
            let keep = |item: ElementId, idx: usize| idx == 0 && !gone.contains(&item);
            let (kl, kr) = (keep(e.left.0, e.left.1), keep(e.right.0, e.right.1));
            out.push(match (kl, kr) {
                (false, false) => self.delete_span(&(l.span.start..r.span.end)),
                (true, false) => replace(&(l.span.end..r.span.end), ""),
                (false, true) => replace(&(l.span.start..r.span.start), ""),
                (true, true) => replace(&(l.span.end..r.span.start), " "),
            });
        }
        Some(out)
    }

    /// The text of an item's standalone declaration and its span.
    fn movable(&self, id: ElementId) -> Option<(Span, String)> {
        let it = self.b.items.get(&id)?;
        let span = match it.kind {
            Kind::Space => it.site.clone(),
            Kind::Composite => return None,
            _ => {
                let m = it.mentions.first()?;
                if m.in_link {
                    return None;
                }
                m.span.clone()
            }
        };
        Some((span.clone(), self.text.get(span)?.to_owned()))
    }

    fn reparent(&self, ids: &[ElementId], parent: Option<ElementId>) -> Option<Vec<TextEdit>> {
        let mut out = Vec::new();
        let mut lines = Vec::new();
        for id in ids {
            let (span, text) = self.movable(*id)?;
            out.push(self.delete_span(&span));
            lines.push(text);
        }
        out.push(self.append_lines(parent, &lines)?);
        Some(out)
    }

    fn reorder(&self, id: ElementId, before: Option<ElementId>) -> Option<Vec<TextEdit>> {
        let (span, text) = self.movable(id)?;
        let parent = self.b.items.get(&id)?.parent;
        let mut out = vec![self.delete_span(&span)];
        match before {
            None => out.push(self.append_lines(parent, &[text])?),
            Some(t) => {
                let ti = self.b.items.get(&t)?;
                if ti.mentions.first().is_some_and(|_| {
                    self.b
                        .edges
                        .iter()
                        .any(|e| e.right == (t, 0) && ti.kind != Kind::Space)
                }) {
                    return None;
                }
                let at = self.decl_start(t)?;
                let ls = self.line_start(at);
                if self.text[ls..at].trim().is_empty() {
                    let indent = self.indent_at(at);
                    out.push(replace(&(ls..ls), format!("{indent}{text}{}", self.eol)));
                } else {
                    out.push(replace(&(at..at), format!("{text} ")));
                }
            }
        }
        Some(out)
    }
}

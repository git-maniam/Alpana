//! Minimal text edits for Kanban commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. The result is
//! only returned after [`checked_plan`] has re-parsed the edited text and compared its canonical
//! form with the model after the command, so a wrong plan becomes `None` (the engine regenerates
//! the body). Commands without a plan here (`Batch`) return `None`.

use super::model::{Board, Loc, Node};
use super::parser;
use super::plan_move::moves;
use super::serialize::node_text;
use super::syntax::{render_meta, render_title, scalar, META_LABEL};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::meta::{parse_meta, Quote};
use alp_mermaid_common::preamble::parse_preamble;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Board>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx {
        m,
        after: &after,
        text: &cst.text,
        eol: cst.eol(),
    };
    let edits = normalise(cx.raw(cmd)?)?;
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

/// Sort, drop exact duplicates, reject overlaps.
fn normalise(mut edits: Vec<TextEdit>) -> Option<Vec<TextEdit>> {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    for w in edits.windows(2) {
        let touching =
            w[0].range.is_empty() && w[1].range.is_empty() && w[0].range.start == w[1].range.start;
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
    pub m: &'a Board,
    pub after: &'a Board,
    pub text: &'a str,
    pub eol: &'static str,
}

fn render_value(v: &str, like: Quote) -> String {
    match like {
        Quote::Single => format!("'{}'", v.replace('\'', "''")),
        Quote::Double => format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")),
        Quote::Bare => scalar(v),
    }
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, value } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_prop(*id, key, value)?);
                }
                Some(all)
            }
            ModelCommand::AddElement { .. } => self.add(),
            ModelCommand::RemoveElements { ids, .. } => self.remove(ids),
            ModelCommand::Reorder { .. } | ModelCommand::Reparent { .. } => moves(self, cmd),
            _ => None,
        }
    }

    // ---- text helpers ------------------------------------------------------------------

    pub fn ends_with_newline(&self, end: usize) -> bool {
        self.text.get(..end).is_some_and(|t| t.ends_with('\n'))
    }

    /// Delete `span` (whole lines); a last line without a terminator takes the one before it.
    pub fn delete_span(&self, span: &Span) -> TextEdit {
        if !self.ends_with_newline(span.end) && span.start > 0 {
            let cut = if self.text[..span.start].ends_with("\r\n") { 2 } else { 1 };
            return replace(&(span.start - cut..span.end), "");
        }
        replace(span, "")
    }

    /// Insert `line` as a new line after the one that ends at `end`.
    pub fn insert_after(&self, end: usize, line: &str) -> TextEdit {
        if self.ends_with_newline(end) {
            replace(&(end..end), format!("{line}{}", self.eol))
        } else {
            replace(&(end..end), format!("{}{line}", self.eol))
        }
    }

    /// Insert `line` as a new line before the one that starts at `start`.
    pub fn insert_before(&self, start: usize, line: &str) -> TextEdit {
        replace(&(start..start), format!("{line}{}", self.eol))
    }

    pub fn indent_text(&self, n: &Node) -> &str {
        self.text.get(n.spans.indent.clone()).unwrap_or("")
    }

    /// The indentation of the columns (four spaces when there is none).
    pub fn col_indent(&self) -> String {
        self.m
            .columns
            .first()
            .map_or_else(|| "    ".to_owned(), |c| self.indent_text(&c.node).to_owned())
    }

    /// One level of task indentation under a column.
    fn unit(&self) -> String {
        for c in &self.m.columns {
            let ci = self.indent_text(&c.node);
            if let Some(t) = c.tasks.first() {
                if let Some(rest) = self.indent_text(t).strip_prefix(ci) {
                    if !rest.is_empty() {
                        return rest.to_owned();
                    }
                }
            }
        }
        "    ".to_owned()
    }

    /// The indentation for a task in column `ci`, ignoring `skip`.
    pub fn task_indent(&self, ci: usize, skip: Option<ElementId>) -> String {
        let Some(c) = self.m.columns.get(ci) else {
            return self.col_indent() + &self.unit();
        };
        match c.tasks.iter().find(|t| Some(t.eid) != skip) {
            Some(t) => self.indent_text(t).to_owned(),
            None => self.indent_text(&c.node).to_owned() + &self.unit(),
        }
    }

    // ---- properties --------------------------------------------------------------------

    fn set_prop(&self, id: ElementId, key: &str, _v: &PropValue) -> Option<Vec<TextEdit>> {
        let n = self.m.node(id)?;
        let a = self.after.node(id)?;
        match key {
            "id" => self.set_id(n, a),
            "label" if n.meta_get(META_LABEL).is_some() => self.meta_edit(n, a, META_LABEL),
            "label" => self.set_label(n, a),
            k => self.meta_edit(n, a, k),
        }
    }

    fn set_label(&self, n: &Node, a: &Node) -> Option<Vec<TextEdit>> {
        if n.title == a.title {
            return Some(Vec::new());
        }
        let rendered = render_title(a.title.as_deref()?)?;
        match (&n.spans.title, &n.spans.id) {
            (Some(t), _) => Some(vec![replace(t, rendered)]),
            (None, Some(id)) => {
                let end = n.spans.meta.as_ref().map_or(id.end, |m| m.start);
                Some(vec![replace(
                    &(id.end..end),
                    format!("{}{rendered}{}", n.delim.open(), n.delim.close()),
                )])
            }
            _ => None,
        }
    }

    fn set_id(&self, n: &Node, a: &Node) -> Option<Vec<TextEdit>> {
        if n.id == a.id {
            return Some(Vec::new());
        }
        if let (None, Some(id)) = (&n.spans.shape, &n.spans.id) {
            // Bare form: the id was also the title, which now needs its own brackets.
            let title = render_title(a.title.as_deref()?)?;
            let end = n.spans.meta.as_ref().map_or(id.end, |m| m.start);
            let new_id = a.id.clone().unwrap_or_default();
            return Some(vec![replace(
                &(id.start..end),
                format!("{new_id}{}{title}{}", a.delim.open(), a.delim.close()),
            )]);
        }
        let shape = n.spans.shape.as_ref()?;
        match (&n.spans.id, &a.id) {
            (Some(old), Some(new)) => Some(vec![replace(old, new.clone())]),
            (None, Some(new)) => Some(vec![replace(&(shape.start..shape.start), new.clone())]),
            (Some(old), None) => Some(vec![replace(&(old.start..shape.start), "")]),
            (None, None) => Some(Vec::new()),
        }
    }

    fn meta_edit(&self, n: &Node, a: &Node, key: &str) -> Option<Vec<TextEdit>> {
        let (cur, want) = (n.meta_get(key), a.meta_get(key));
        if cur == want {
            return Some(Vec::new());
        }
        let Some(span) = &n.spans.meta else {
            let block = render_meta(&a.meta)?;
            return Some(vec![replace(&(n.spans.stmt.end..n.spans.stmt.end), block)]);
        };
        if !n.flow_meta {
            return Some(vec![replace(span, render_meta(&a.meta).unwrap_or_default())]);
        }
        let meta = parse_meta(self.text, span.start).ok()?;
        if meta.span != *span {
            return None;
        }
        match want {
            Some(v) => match meta.entry(key) {
                Some(e) => Some(vec![replace(&e.value_span, render_value(v, e.value_quote))]),
                None => match meta.entries.last() {
                    Some(last) => Some(vec![replace(
                        &(last.entry.end..last.entry.end),
                        format!(", {key}: {}", scalar(v)),
                    )]),
                    None => Some(vec![replace(
                        &(meta.inner_start..meta.inner_end),
                        format!(" {key}: {} ", scalar(v)),
                    )]),
                },
            },
            None if meta.entries.len() <= 1 => Some(vec![replace(span, "")]),
            None => Some(vec![meta.remove(self.text, key)?]),
        }
    }

    // ---- add and remove -----------------------------------------------------------------

    fn add(&self) -> Option<Vec<TextEdit>> {
        let (loc, node) = self
            .after
            .nodes()
            .find(|(_, n)| self.m.locate(n.eid).is_none())?;
        let line = node_text(node);
        let m = self.m;
        match loc {
            Loc::Column(ci) => {
                let line = format!("{}{line}", self.col_indent());
                if let Some(c) = m.columns.get(ci) {
                    return Some(vec![self.insert_before(c.node.spans.full.start, &line)]);
                }
                match m.columns.len().checked_sub(1).and_then(|l| m.block_span(l)) {
                    Some(block) => Some(vec![self.insert_after(block.end, &line)]),
                    None => Some(vec![self.insert_after(m.header_full.end, &line)]),
                }
            }
            Loc::Task(ci, ti) => {
                let col = m.columns.get(ci)?;
                let line = format!("{}{line}", self.task_indent(ci, None));
                if let Some(t) = col.tasks.get(ti) {
                    return Some(vec![self.insert_before(t.spans.full.start, &line)]);
                }
                let end = col
                    .tasks
                    .last()
                    .map_or(col.node.spans.full.end, |t| t.spans.full.end);
                Some(vec![self.insert_after(end, &line)])
            }
        }
    }

    fn remove(&self, ids: &[ElementId]) -> Option<Vec<TextEdit>> {
        let mut spans: Vec<Span> = Vec::new();
        for id in ids {
            match self.m.locate(*id)? {
                Loc::Column(ci) => spans.push(self.m.block_span(ci)?),
                Loc::Task(c, t) => spans.push(self.m.columns[c].tasks[t].spans.full.clone()),
            }
        }
        spans.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
        let mut merged: Vec<Span> = Vec::new();
        for s in spans {
            match merged.last_mut() {
                Some(last) if s.start <= last.end => last.end = last.end.max(s.end),
                _ => merged.push(s),
            }
        }
        Some(merged.iter().map(|s| self.delete_span(s)).collect())
    }
}

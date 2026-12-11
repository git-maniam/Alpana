//! Minimal text edits for Requirement commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. A plan is only
//! returned after [`checked_plan`] has re-parsed the edited text and compared its canonical form
//! with the model after the command; a plan that does not match becomes `None` and the engine
//! regenerates the body. Commands without a minimal plan (class marks, batches, reordering) return
//! `None` directly.

use super::model::{Node, NodeKind, Relation, Requirement};
use super::parser;
use super::serialize::{field_line, name_text, node_lines, rel_text};
use super::syntax::{canon_req_type, Key};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{EdgeEnd, ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use std::collections::HashSet;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Requirement>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx { m, after: &after, text: &cst.text, eol: cst.eol() };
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
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src: text, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out.diagnostics.iter().any(|d| d.severity == alp_mermaid_common::Severity::Error) {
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
        let touching = w[0].range.is_empty() && w[1].range.is_empty() && w[0].range.start == w[1].range.start;
        if w[1].range.start < w[0].range.end || touching {
            return None;
        }
    }
    Some(edits)
}

fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit { range: range.clone(), new_text: text.into() }
}

fn text_of(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::Str(s) => Some(s.as_str()),
        PropValue::None => Some(""),
        _ => None,
    }
}

/// Planning context: the model before and after the command, and the source text.
struct Cx<'a> {
    m: &'a Requirement,
    after: &'a Requirement,
    text: &'a str,
    eol: &'static str,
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
            ModelCommand::SetDiagramProperty { key, value } if key == "direction" => self.direction(text_of(value)?),
            ModelCommand::AddElement { .. } => self.add_node(),
            ModelCommand::Connect { .. } => self.add_relation(),
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to),
            ModelCommand::RemoveElements { .. } => self.remove(),
            _ => None,
        }
    }

    // ---- text helpers ------------------------------------------------------------------

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())].rfind('\n').map_or(0, |i| i + 1)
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
        self.text[s..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
    }

    /// The whole lines (with their line break) a statement occupies, when nothing else is on them.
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

    /// An insertion of `lines` as new lines after the line that contains `anchor_end`.
    fn insert_lines_after(&self, anchor_end: usize, indent: &str, lines: &[String]) -> TextEdit {
        let at = self.line_end(anchor_end);
        let mut s = String::new();
        for l in lines {
            s.push_str(self.eol);
            s.push_str(indent);
            s.push_str(l);
        }
        TextEdit { range: at..at, new_text: s }
    }

    /// Every statement span of the model.
    fn statement_spans(&self) -> Vec<Span> {
        let m = self.m;
        let mut v = vec![m.header_span.clone()];
        v.extend(m.nodes.values().map(|n| n.spans.stmt.clone()));
        v.extend(m.relations.iter().map(|r| r.spans.stmt.clone()));
        v.extend(m.dirs.iter().map(|d| d.stmt.clone()));
        v.extend(m.class_defs.iter().map(|c| c.span.clone()));
        v.extend(m.class_assigns.iter().map(|c| c.span.clone()));
        v.extend(m.styles.iter().map(|c| c.span.clone()));
        v.extend(m.passthrough.iter().map(|p| p.span.clone()));
        v
    }

    /// One level of indentation as used in the file (four spaces when it has none).
    fn indent_unit(&self) -> String {
        self.statement_spans()
            .iter()
            .filter(|s| **s != self.m.header_span)
            .map(|s| self.indent_at(s.start))
            .find(|i| !i.is_empty())
            .unwrap_or_else(|| "    ".to_owned())
    }

    fn last_statement_end(&self) -> usize {
        self.statement_spans().iter().map(|s| s.end).max().unwrap_or(self.m.header_span.end)
    }

    // ---- properties --------------------------------------------------------------------

    fn set_property(&self, id: ElementId, key: &str, v: &PropValue) -> Option<Vec<TextEdit>> {
        if let Some(n) = self.m.node_by_eid(id) {
            return self.set_node(n, id, key, v);
        }
        let (_, r) = self.m.rel_by_eid(id)?;
        let a = self.after.rel_by_eid(id)?.1;
        self.set_rel(r, a, key)
    }

    fn set_node(&self, n: &Node, id: ElementId, key: &str, v: &PropValue) -> Option<Vec<TextEdit>> {
        let a = self.after.node_by_eid(id)?;
        match key {
            "name" | "label" => {
                if a.name == n.name {
                    return None;
                }
                let new = name_text(&a.name);
                let mut out = vec![replace(&n.spans.name, new.clone())];
                for r in &self.m.relations {
                    if r.from == n.name {
                        out.push(replace(r.source_span(), new.clone()));
                    }
                    if r.to == n.name {
                        out.push(replace(r.target_span(), new.clone()));
                    }
                }
                // The styling statements take names without quotes.
                let plain = new == a.name;
                for c in &self.m.class_assigns {
                    for t in c.targets.iter().filter(|t| t.0 == n.name) {
                        out.push(replace(&t.1, plain.then_some(&a.name[..])?));
                    }
                }
                for s in self.m.styles.iter().filter(|s| s.target.0 == n.name) {
                    out.push(replace(&s.target.1, plain.then_some(&a.name[..])?));
                }
                Some(out)
            }
            "type" if n.kind == NodeKind::Requirement => {
                let t = canon_req_type(text_of(v)?)?;
                (canon_req_type(&n.kw) != Some(t)).then(|| vec![replace(&n.spans.kw, t)])
            }
            _ => {
                let k = Key::parse(key).filter(|k| n.keys().contains(k))?;
                self.set_field(n, a, k)
            }
        }
    }

    fn set_field(&self, n: &Node, a: &Node, k: Key) -> Option<Vec<TextEdit>> {
        let new = a.value(k);
        let sites: Vec<_> = n.sites.iter().filter(|s| s.key == k).collect();
        match (sites.last(), new) {
            (Some(_), None) => sites.iter().map(|s| self.whole_lines(&s.stmt).map(|l| replace(&l, ""))).collect(),
            (Some(last), Some(val)) => {
                if last.value == val {
                    return None;
                }
                let text = super::serialize::field_value(k, val);
                Some(vec![replace(&last.value_span, text)])
            }
            (None, Some(val)) => {
                let unit = self.indent_unit();
                let (anchor, indent) = match n.sites.last() {
                    Some(s) => (s.stmt.end, self.indent_at(s.stmt.start)),
                    None => (n.spans.open.end, format!("{}{unit}", self.indent_at(n.spans.stmt.start))),
                };
                Some(vec![self.insert_lines_after(anchor, &indent, &[field_line(k, val)])])
            }
            (None, None) => None,
        }
    }

    fn set_rel(&self, r: &Relation, a: &Relation, key: &str) -> Option<Vec<TextEdit>> {
        match key {
            "type" | "label" => (r.rel != a.rel).then(|| vec![replace(&r.spans.rel, a.rel.clone())]),
            "direction" => (r.backward != a.backward).then(|| vec![flip_edit(self.text, r)]),
            _ => None,
        }
    }

    fn direction(&self, _value: &str) -> Option<Vec<TextEdit>> {
        let m = self.m;
        match (m.dirs.last(), self.after.direction) {
            (Some(last), Some(d)) => Some(vec![replace(&last.value, d.as_str())]),
            (Some(_), None) => m.dirs.iter().map(|d| self.whole_lines(&d.stmt).map(|l| replace(&l, ""))).collect(),
            (None, Some(d)) => {
                let indent = self.indent_unit();
                Some(vec![self.insert_lines_after(m.header_span.end, &indent, &[format!("direction {}", d.as_str())])])
            }
            (None, None) => None,
        }
    }

    // ---- structure ---------------------------------------------------------------------

    fn add_node(&self) -> Option<Vec<TextEdit>> {
        let n = self.after.nodes.values().find(|n| !self.m.nodes.contains_key(&n.name))?;
        let unit = self.indent_unit();
        let lines: Vec<String> = node_lines(n)
            .into_iter()
            .enumerate()
            .map(|(i, l)| if i == 0 || l == "}" { l } else { format!("{unit}{l}") })
            .collect();
        Some(vec![self.insert_lines_after(self.last_statement_end(), &unit, &lines)])
    }

    fn add_relation(&self) -> Option<Vec<TextEdit>> {
        if self.after.relations.len() != self.m.relations.len() + 1 {
            return None;
        }
        let new = self.after.relations.last()?;
        let anchor = self.m.relations.iter().map(|r| r.spans.stmt.end).max().unwrap_or_else(|| self.last_statement_end());
        Some(vec![self.insert_lines_after(anchor, &self.indent_unit(), &[rel_text(new)])])
    }

    fn reconnect(&self, edge: ElementId, end: EdgeEnd, to: ElementId) -> Option<Vec<TextEdit>> {
        let (_, r) = self.m.rel_by_eid(edge)?;
        let name = &self.m.node_by_eid(to)?.name;
        let span = match end {
            EdgeEnd::From => r.source_span(),
            EdgeEnd::To => r.target_span(),
        };
        Some(vec![replace(span, name_text(name))])
    }

    fn remove(&self) -> Option<Vec<TextEdit>> {
        let (m, after) = (self.m, self.after);
        let kept: HashSet<ElementId> = after.relations.iter().map(|r| r.eid).collect();
        let gone_nodes: Vec<&Node> = m.nodes.values().filter(|n| !after.nodes.contains_key(&n.name)).collect();
        let names: HashSet<&str> = gone_nodes.iter().map(|n| n.name.as_str()).collect();
        if m.class_assigns.iter().any(|c| c.targets.iter().any(|t| names.contains(t.0.as_str())))
            || m.styles.iter().any(|s| names.contains(s.target.0.as_str()))
        {
            return None;
        }
        let mut edits = Vec::new();
        for r in m.relations.iter().filter(|r| !kept.contains(&r.eid)) {
            edits.push(replace(&self.whole_lines(&r.spans.stmt)?, ""));
        }
        for n in gone_nodes {
            edits.push(replace(&self.whole_lines(&n.spans.stmt)?, ""));
        }
        Some(edits)
    }
}

/// Switch a relation between its forward and backward spelling by rewriting the line.
fn flip_edit(text: &str, r: &Relation) -> TextEdit {
    let (a, b) = (&text[r.spans.first.clone()], &text[r.spans.second.clone()]);
    let rel = &text[r.spans.rel.clone()];
    let new = if r.backward { format!("{b} - {rel} -> {a}") } else { format!("{b} <- {rel} - {a}") };
    replace(&r.spans.stmt, new)
}

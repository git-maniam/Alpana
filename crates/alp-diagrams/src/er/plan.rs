//! Minimal text edits for ER commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. A plan is only
//! returned after [`checked_plan`] has re-parsed the edited text and compared its canonical form
//! with the model after the command; a plan that does not match becomes `None` and the engine
//! regenerates the body. Commands without a minimal plan (reparenting, keeping the children of
//! a removed subgraph, class lists, batches) return `None` directly.

use super::model::Er;
use super::parser;
use super::serialize::{entity_head, name_text, rel_text, subgraph_head};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let er = before.as_any().downcast_ref::<Er>()?;
    let mut after = er.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx {
        er,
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

/// Sort, drop exact duplicates, reject overlaps.
fn normalise(mut edits: Vec<TextEdit>) -> Option<Vec<TextEdit>> {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    for w in edits.windows(2) {
        let touching_inserts = w[0].range.is_empty() && w[1].range.is_empty() && w[0].range.start == w[1].range.start;
        if w[1].range.start < w[0].range.end || touching_inserts {
            return None;
        }
    }
    Some(edits)
}

/// Planning context: the model before and after the command, and the source text.
pub(super) struct Cx<'a> {
    pub er: &'a Er,
    pub after: &'a Er,
    pub text: &'a str,
    pub eol: &'static str,
}

pub(super) fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit {
        range: range.clone(),
        new_text: text.into(),
    }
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
            ModelCommand::SetDiagramProperty { key, value } if key == "direction" => {
                self.diagram_direction(value)
            }
            ModelCommand::AddElement { .. } => self.add_element(),
            ModelCommand::Connect { .. } => self.add_relationship(),
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to),
            ModelCommand::RemoveElements {
                keep_children: false,
                ..
            } => self.remove(),
            _ => None,
        }
    }

    // ---- text helpers ------------------------------------------------------------------

    pub fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())]
            .rfind('\n')
            .map_or(0, |i| i + 1)
    }

    pub fn line_end(&self, pos: usize) -> usize {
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

    pub fn indent_at(&self, pos: usize) -> String {
        let s = self.line_start(pos);
        self.text[s..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    }

    /// The whole lines (with their line break) a statement occupies, when nothing else is on
    /// them.
    pub fn whole_lines(&self, span: &Span) -> Option<Span> {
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
            // The last line has no break of its own: take the one before it.
            let cut = if self.text[..ls].ends_with("\r\n") { 2 } else { 1 };
            return Some(ls - cut..le);
        }
        Some(ls..next)
    }

    /// An insertion of `lines` as new lines after the line that contains `anchor_end`.
    pub fn insert_lines_after(&self, anchor_end: usize, indent: &str, lines: &[String]) -> TextEdit {
        let at = self.line_end(anchor_end);
        let mut s = String::new();
        for l in lines {
            s.push_str(self.eol);
            s.push_str(indent);
            s.push_str(l);
        }
        TextEdit {
            range: at..at,
            new_text: s,
        }
    }

    // ---- where things go ---------------------------------------------------------------

    /// Every statement span of the model.
    fn statement_spans(&self) -> Vec<Span> {
        let er = self.er;
        let mut v = vec![er.header_span.clone()];
        for e in er.entities.values() {
            v.extend(e.mentions.iter().map(|m| m.stmt.clone()));
        }
        v.extend(er.relationships.iter().map(|r| r.spans.stmt.clone()));
        v.extend(er.subgraphs.iter().map(|s| s.spans.block.clone()));
        v.extend(er.dirs.iter().map(|d| d.stmt.clone()));
        v.extend(er.class_defs.iter().map(|c| c.span.clone()));
        v.extend(er.class_assigns.iter().map(|c| c.span.clone()));
        v.extend(er.styles.iter().map(|c| c.span.clone()));
        v.extend(er.passthrough.iter().map(|p| p.span.clone()));
        v
    }

    /// Statements directly in `scope` (nested blocks count as one statement).
    fn statements_in(&self, scope: Option<&str>) -> Vec<Span> {
        let er = self.er;
        let interior = |s: &super::model::Subgraph| s.spans.header.end..s.spans.end_kw.start.max(s.spans.header.end);
        let inside = |sp: &Span, outer: &Span| sp.start >= outer.start && sp.end <= outer.end;
        let all = self.statement_spans();
        match scope {
            None => all
                .into_iter()
                .filter(|sp| !er.subgraphs.iter().any(|s| inside(sp, &interior(s)) && sp.start >= s.spans.header.end))
                .collect(),
            Some(n) => match er.subgraph(n) {
                Some(p) => all
                    .into_iter()
                    .filter(|sp| sp.start >= p.spans.header.end && sp.end <= p.spans.end_kw.start)
                    .collect(),
                None => Vec::new(),
            },
        }
    }

    /// Where a new statement of the container `scope` goes: the end of the last statement in it,
    /// and the indentation to use. `None` when the container's closing `end` shares a line with
    /// other text.
    pub fn container_end(&self, scope: Option<&str>) -> Option<(usize, String)> {
        let unit = self.indent_unit();
        match scope {
            None => {
                let anchor = self
                    .statements_in(None)
                    .iter()
                    .map(|s| s.end)
                    .max()
                    .unwrap_or(self.er.header_span.end);
                Some((anchor, self.top_indent()))
            }
            Some(n) => {
                let p = self.er.subgraph(n)?;
                let kw = &p.spans.end_kw;
                if !self.text[self.line_start(kw.start)..kw.start].trim().is_empty() {
                    return None;
                }
                let anchor = self
                    .statements_in(Some(n))
                    .iter()
                    .map(|s| s.end)
                    .max()
                    .unwrap_or(p.spans.header.end);
                let indent = format!("{}{unit}", self.indent_at(p.spans.header.start));
                Some((anchor, indent))
            }
        }
    }

    /// One level of indentation, as used in the file (four spaces when it has none).
    pub(super) fn indent_unit(&self) -> String {
        self.top_indent()
    }

    pub(super) fn top_indent(&self) -> String {
        let top = self.statements_in(None);
        top.iter()
            .filter(|s| **s != self.er.header_span)
            .map(|s| self.indent_at(s.start))
            .find(|i| !i.is_empty())
            .unwrap_or_else(|| "    ".to_owned())
    }

    // ---- adding ------------------------------------------------------------------------

    fn add_element(&self) -> Option<Vec<TextEdit>> {
        let (new_entity, new_sub) = (
            self.after.entities.values().find(|e| !self.er.entities.contains_key(&e.name)),
            self.after.subgraphs.iter().find(|s| self.er.subgraph(&s.name).is_none()),
        );
        let (scope, lines) = match (new_entity, new_sub) {
            (Some(e), None) => {
                let mut lines = Vec::new();
                let head = entity_head(e);
                if e.attrs.is_empty() {
                    lines.push(head);
                } else {
                    lines.push(format!("{head} {{"));
                    let unit = self.indent_unit();
                    lines.extend(e.attrs.iter().map(|a| format!("{unit}{}", a.text())));
                    lines.push("}".to_owned());
                }
                (e.parent.clone(), lines)
            }
            (None, Some(s)) => {
                let mut lines = vec![subgraph_head(s)];
                if let Some(d) = s.direction {
                    lines.push(format!("{}direction {}", self.indent_unit(), d.as_str()));
                }
                lines.push("end".to_owned());
                (s.parent.clone(), lines)
            }
            _ => return None,
        };
        let (anchor, indent) = self.container_end(scope.as_deref())?;
        Some(vec![self.insert_lines_after(anchor, &indent, &lines)])
    }

    fn add_relationship(&self) -> Option<Vec<TextEdit>> {
        let new = self.after.relationships.last()?;
        if self.after.relationships.len() != self.er.relationships.len() + 1 {
            return None;
        }
        let mut anchor = self
            .er
            .relationships
            .iter()
            .filter(|r| r.scope.is_none())
            .map(|r| r.spans.stmt.end)
            .max();
        // A subgraph end must be complete before the statement.
        for end in [&new.from, &new.to] {
            if end.sub {
                let b = self.er.subgraph(&end.name)?.spans.block.end;
                anchor = anchor.max(Some(b));
            }
        }
        let (default_anchor, indent) = self.container_end(None)?;
        let anchor = anchor.unwrap_or(default_anchor);
        Some(vec![self.insert_lines_after(anchor, &indent, &[rel_text(new)])])
    }

    fn reconnect(
        &self,
        edge: alp_core::ElementId,
        end: alp_core::EdgeEnd,
        to: alp_core::ElementId,
    ) -> Option<Vec<TextEdit>> {
        let (_, r) = self.er.rel_by_eid(edge)?;
        let name = self
            .er
            .entity_by_eid(to)
            .map(|e| e.name.clone())
            .or_else(|| self.er.subgraph_by_eid(to).map(|s| s.name.clone()))?;
        let span = match end {
            alp_core::EdgeEnd::From => &r.spans.from,
            alp_core::EdgeEnd::To => &r.spans.to,
        };
        Some(vec![replace(span, name_text(&name))])
    }
}

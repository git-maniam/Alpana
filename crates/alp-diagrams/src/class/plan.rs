//! `DiagramKind::plan_edits`: minimal text edits for the commands the palette and the inspector
//! produce. Every plan is checked by re-parsing it (`checked_plan`), so a case that is not
//! handled right returns `None` and the engine regenerates the body instead.
//!
//! Minimal: label, generic, id, annotation, members, relation operator, cardinalities and
//! label, `direction`, `AddElement`, `Connect`, `Reconnect` and `RemoveElements` (a class's
//! declaration, member lines, relations, notes and styling lines go with it).
//! Fallback: `Reparent`, `Batch`, `classes`, `Reorder`, and anything on a class that was written
//! in an unusual way (declared twice, annotation inside a one-line block, and so on).

use super::edits::apply;
use super::lex::{fmt_id, op_text};
use super::model::{Class, ClassDiagram, Relation};
use super::parser;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Severity, Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use std::ops::Range;

/// What the planner works from: the model before and after the command, and the text.
pub(super) struct Cx<'a> {
    pub before: &'a ClassDiagram,
    pub after: &'a ClassDiagram,
    pub text: &'a str,
}

pub(super) fn edit(range: Range<usize>, new_text: impl Into<String>) -> TextEdit {
    TextEdit { range, new_text: new_text.into() }
}

impl Cx<'_> {
    pub fn eol(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Start of the line holding `pos`.
    pub fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())].rfind('\n').map_or(0, |i| i + 1)
    }

    /// The end of the line holding `pos`, after its line break (or the end of the text).
    pub fn line_end(&self, pos: usize) -> usize {
        let pos = pos.min(self.text.len());
        self.text[pos..].find('\n').map_or(self.text.len(), |i| pos + i + 1)
    }

    /// The indentation of the line holding `pos`.
    pub fn indent_at(&self, pos: usize) -> &str {
        let s = self.line_start(pos);
        let rest = &self.text[s..];
        &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
    }

    /// The lines that `span` covers, line breaks included.
    pub fn lines_of(&self, span: &Span) -> Range<usize> {
        self.line_start(span.start)..self.line_end(span.end.saturating_sub(1).max(span.start))
    }

    /// Insert `lines` (each indented by `indent`) as new lines after the line holding `pos`.
    pub fn insert_after(&self, pos: usize, indent: &str, lines: &[String]) -> TextEdit {
        let eol = self.eol();
        let at = self.line_end(pos);
        let body: Vec<String> = lines.iter().map(|l| format!("{indent}{l}")).collect();
        if at > 0 && !self.text[..at].ends_with('\n') {
            // The last line has no line break: add one first.
            edit(at..at, format!("{eol}{}", body.join(eol)))
        } else {
            edit(at..at, format!("{}{eol}", body.join(eol)))
        }
    }

    /// The end of the last statement of the document.
    pub fn doc_end(&self) -> usize {
        let m = self.before;
        let ends = [
            Some(m.header_end),
            m.direction_stmt.as_ref().map(|s| s.end),
        ];
        let spans = m
            .classes
            .iter()
            .filter_map(|c| c.sp.decl.as_ref().map(|s| s.end))
            .chain(m.classes.iter().flat_map(|c| c.sp.mem.iter().map(|s| s.stmt.end)))
            .chain(m.classes.iter().flat_map(|c| c.sp.ann.iter().map(|s| s.stmt.end)))
            .chain(m.namespaces.iter().map(|n| n.sp.stmt.end))
            .chain(m.relations.iter().map(|r| r.sp.stmt.end))
            .chain(m.notes.iter().map(|n| n.sp.stmt.end))
            .chain(m.interactions.iter().map(|i| i.stmt.end))
            .chain(m.class_defs.iter().map(|d| d.stmt.end))
            .chain(m.css_classes.iter().map(|d| d.stmt.end))
            .chain(m.styles.iter().map(|d| d.stmt.end))
            .chain(m.passthrough.iter().map(|p| p.span.end))
            .chain(ends.into_iter().flatten());
        spans.max().unwrap_or(0)
    }

    /// The indentation new top-level statements get: that of the statement before them.
    pub fn top_indent(&self, pos: usize) -> String {
        let i = self.indent_at(pos.saturating_sub(1));
        if i.is_empty() {
            "    ".to_owned()
        } else {
            i.to_owned()
        }
    }
}

/// Canonical body of `text`, or `None` when it does not parse cleanly.
pub(super) fn reparse(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src: text, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        alp_core::ParseOutcome::Parsed(o) => {
            if o.diagnostics.iter().any(|d| d.severity == Severity::Error) {
                return None;
            }
            o.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        alp_core::ParseOutcome::NotYetImplemented => None,
    }
}

/// Plan the edits for `cmd`, verified by re-parsing.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let b = before.as_any().downcast_ref::<ClassDiagram>()?;
    let mut after = b.clone();
    apply(&mut after, cmd).ok()?;
    let cx = Cx { before: b, after: &after, text: &cst.text };
    let edits = match cmd {
        ModelCommand::SetProperty { ids, key, value } => match ids.as_slice() {
            [id] => set_property(&cx, *id, key, value)?,
            _ => return None,
        },
        ModelCommand::SetDiagramProperty { key, .. } if key == "direction" => direction(&cx)?,
        ModelCommand::AddElement { .. } => super::plan_ops::add(&cx)?,
        ModelCommand::Connect { .. } => super::plan_ops::connect(&cx)?,
        ModelCommand::Reconnect { edge, end, to } => super::plan_ops::reconnect(&cx, *edge, *end, *to)?,
        ModelCommand::RemoveElements { ids, keep_children: false } => super::plan_ops::remove(&cx, ids)?,
        _ => return None,
    };
    if edits.is_empty() {
        return None;
    }
    let expected = after.serialize(&SerializeStyle::default());
    checked_plan(&cst.text, edits, &expected, reparse)
}

fn direction(cx: &Cx<'_>) -> Option<Vec<TextEdit>> {
    let b = cx.before;
    Some(vec![match (&b.direction_span, &b.direction_stmt, cx.after.direction) {
        (Some(sp), _, Some(d)) => edit(sp.clone(), d.as_str()),
        (_, Some(stmt), None) => edit(cx.lines_of(stmt), ""),
        (None, None, Some(d)) => {
            let indent = cx.top_indent(cx.line_end(b.header_end));
            cx.insert_after(b.header_end, &indent, &[format!("direction {}", d.as_str())])
        }
        _ => return None,
    }])
}

fn set_property(cx: &Cx<'_>, id: ElementId, key: &str, value: &PropValue) -> Option<Vec<TextEdit>> {
    if let Some(c) = cx.before.class_by_eid(id) {
        let a = cx.after.class_by_eid(id)?;
        return match key {
            "label" => optional_part(cx, c, c.sp.label.as_ref(), a.label.as_deref().map(|l| format!("[\"{l}\"]"))),
            "generic" => optional_part(cx, c, c.sp.generic.as_ref(), a.generic.as_deref().map(|g| format!("~{g}~"))),
            "id" => rename(cx, &c.id, &a.id),
            "annotation" => annotation(cx, c, a),
            "members" => super::plan_members::members(cx, c, a),
            _ => None,
        };
    }
    if let Some(n) = cx.before.namespace_by_eid(id) {
        let a = cx.after.namespace_by_eid(id)?;
        return match key {
            "id" => Some(vec![edit(n.sp.name.clone(), fmt_id(&a.id))]),
            "label" => {
                let text = a.label.as_deref().map(|l| format!("[\"{l}\"]"));
                match (&n.sp.label, text) {
                    (Some(sp), Some(t)) => Some(vec![edit(sp.clone(), t)]),
                    (Some(sp), None) => Some(vec![edit(sp.clone(), "")]),
                    (None, Some(t)) => Some(vec![edit(n.sp.name.end..n.sp.name.end, t)]),
                    (None, None) => None,
                }
            }
            _ => None,
        };
    }
    if let Some(n) = cx.before.note_by_eid(id) {
        let a = cx.after.note_by_eid(id)?;
        return match key {
            "label" => Some(vec![edit(n.sp.text.clone(), a.text.clone())]),
            "target" => match (&n.sp.target, &a.target) {
                (Some(sp), Some(t)) => Some(vec![edit(sp.clone(), fmt_id(t))]),
                _ => None,
            },
            _ => None,
        };
    }
    let r = cx.before.relation_by_eid(id)?;
    let a = cx.after.relation_by_eid(id)?;
    let _ = value;
    relation(cx, r, a)
}

/// Replace, insert or delete one optional piece after the class name (`~G~`, `["label"]`).
fn optional_part(cx: &Cx<'_>, c: &Class, old: Option<&Span>, new: Option<String>) -> Option<Vec<TextEdit>> {
    let name = c.sp.name.as_ref()?;
    let _ = cx;
    Some(vec![match (old, new) {
        (Some(sp), Some(t)) => edit(sp.clone(), t),
        (Some(sp), None) => edit(sp.clone(), ""),
        (None, Some(t)) => {
            // Label goes after the generic when there is one.
            let at = if t.starts_with('[') { c.sp.generic.as_ref().map_or(name.end, |g| g.end) } else { name.end };
            edit(at..at, t)
        }
        (None, None) => return None,
    }])
}

fn rename(cx: &Cx<'_>, old: &str, new: &str) -> Option<Vec<TextEdit>> {
    let mut spans: Vec<(Span, bool)> = cx
        .before
        .mentions
        .iter()
        .filter(|m| m.class == old)
        .map(|m| (m.span.clone(), m.bare))
        .collect();
    spans.sort_by_key(|(s, _)| s.start);
    spans.dedup_by_key(|(s, _)| s.start);
    if spans.is_empty() {
        return None;
    }
    let plain = super::lex::is_plain_id(new);
    let mut out = Vec::new();
    for (sp, bare) in spans {
        if bare && !plain {
            return None;
        }
        out.push(edit(sp, if bare { new.to_owned() } else { fmt_id(new) }));
    }
    Some(out)
}

fn annotation(cx: &Cx<'_>, c: &Class, a: &Class) -> Option<Vec<TextEdit>> {
    let new = a.annotations.first();
    match (c.sp.ann.as_slice(), new) {
        ([first, ..], Some(n)) => Some(vec![edit(first.text.clone(), format!("<<{n}>>"))]),
        (anns @ [_, ..], None) => {
            let mut out = Vec::new();
            for s in anns {
                match s.kind {
                    super::model::SrcKind::Inline => {
                        let start = cx.text[..s.text.start].trim_end().len();
                        out.push(edit(start..s.text.end, ""));
                    }
                    _ => out.push(edit(cx.lines_of(&s.stmt), "")),
                }
            }
            Some(out)
        }
        ([], Some(n)) => {
            let line = format!("<<{n}>>");
            match &c.sp.block {
                Some(b) if cx.text[b.start + 1..].trim_start_matches([' ', '\t']).starts_with(['\n', '\r']) => {
                    let indent = format!("{}    ", cx.indent_at(b.start));
                    Some(vec![cx.insert_after(b.start, &indent, &[line])])
                }
                Some(_) => None,
                None => {
                    let at = c.sp.header_end;
                    c.declared.then(|| vec![edit(at..at, format!(" {line}"))])
                }
            }
        }
        ([], None) => None,
    }
}

fn relation(cx: &Cx<'_>, r: &Relation, a: &Relation) -> Option<Vec<TextEdit>> {
    let sp = &r.sp;
    let mut out = Vec::new();
    if (r.left, r.line, r.right) != (a.left, a.line, a.right) {
        out.push(edit(sp.op.clone(), op_text(a.left, a.line, a.right)));
    }
    if r.card_from != a.card_from {
        out.push(match (&sp.card_from, &a.card_from) {
            (Some(s), Some(c)) => edit(s.clone(), format!("\"{c}\"")),
            (Some(s), None) => edit(sp.from_end..s.end, ""),
            (None, Some(c)) => edit(sp.from_end..sp.from_end, format!(" \"{c}\"")),
            (None, None) => return None,
        });
    }
    if r.card_to != a.card_to {
        out.push(match (&sp.card_to, &a.card_to) {
            (Some(s), Some(c)) => edit(s.clone(), format!("\"{c}\"")),
            (Some(s), None) => {
                let end = s.end + cx.text[s.end..].len() - cx.text[s.end..].trim_start().len();
                edit(s.start..end, "")
            }
            (None, Some(c)) => edit(sp.to.start..sp.to.start, format!("\"{c}\" ")),
            (None, None) => return None,
        });
    }
    if r.label != a.label {
        out.push(match (&sp.label, &sp.colon, &a.label) {
            (Some(s), _, Some(l)) => edit(s.clone(), l.clone()),
            (Some(s), Some(colon), None) => {
                let start = cx.text[..colon.start].trim_end().len();
                edit(start..s.end, "")
            }
            (None, _, Some(l)) => edit(sp.stmt.end..sp.stmt.end, format!(" : {l}")),
            _ => return None,
        });
    }
    Some(out)
}

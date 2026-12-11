//! Minimal text edits for Use Case commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the text the CST was built from. The pieces that are
//! rewritten (a name group, a relationship operator) are produced by the same helpers as the
//! canonical serializer, and every plan goes through [`checked_plan`]: the edited text is parsed
//! again and must serialize to the same text as the model after the command. A plan that fails
//! the check is dropped and the engine regenerates the body.

use super::doc::{Found, Usecase};
use super::model::{Entity, Relation};
use super::parser;
use super::serialize::{
    anim_line, boundary_header, boundary_name, entity_line, entity_name, json_line, note_line,
    quote_label, rel_line, rel_op,
};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::{Cst, NodeId};
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Usecase>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let style = SerializeStyle::default();
    let expected = after.serialize(&style);
    let cx = Cx {
        m,
        a: &after,
        cst,
        text: &cst.text,
        eol: cst.eol(),
    };
    let mut edits = cx.raw(cmd)?;
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    checked_plan(&cst.text, edits, &expected, |t| reparse(t, &style))
}

/// The canonical text of `text`, or `None` when it does not parse cleanly.
pub(super) fn reparse(text: &str, style: &SerializeStyle) -> Option<String> {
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
        ParseOutcome::Parsed(o) => {
            if o.diagnostics.iter().any(|d| d.severity == Severity::Error) {
                return None;
            }
            o.model.map(|m| m.serialize(style))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

pub(super) fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit {
        range: range.clone(),
        new_text: text.into(),
    }
}

pub(super) struct Cx<'a> {
    pub m: &'a Usecase,
    /// The model after the command.
    pub a: &'a Usecase,
    pub cst: &'a Cst,
    pub text: &'a str,
    pub eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, .. } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_property(*id, key)?);
                }
                Some(all)
            }
            ModelCommand::AddElement { .. } => self.add_element(),
            ModelCommand::Connect { .. } => self.connect(),
            ModelCommand::RemoveElements {
                ids,
                keep_children: false,
            } => self.remove(ids),
            ModelCommand::Reconnect { edge, end, .. } => self.reconnect(*edge, *end),
            ModelCommand::SetDiagramProperty { key, .. } if key == "direction" => self.direction(),
            _ => None,
        }
    }

    // ---- text helpers --------------------------------------------------------------------

    pub fn node_of(&self, stmt: &Span) -> Option<NodeId> {
        let n = self.cst.node_at_offset(stmt.start)?;
        let s = self.cst.node_span(n);
        (s.start == stmt.start && s.end == stmt.end).then_some(n)
    }

    pub fn delete_stmt(&self, stmt: &Span) -> Option<TextEdit> {
        Some(self.cst.delete_node(self.node_of(stmt)?))
    }

    /// A new line (or lines joined by the line break) after the last top-level node.
    pub fn append(&self, line: &str) -> Option<TextEdit> {
        let last = *self.cst.roots.last()?;
        Some(self.cst.insert_line_after_node(last, line))
    }

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos].rfind('\n').map_or(0, |i| i + 1)
    }

    /// A new line before the `end` of a system boundary.
    fn insert_in_boundary(&self, boundary: &str, line: &str) -> Option<TextEdit> {
        let b = self.m.boundaries.iter().find(|b| b.id == boundary)?;
        let block = self.cst.node_at_offset(b.block.start)?;
        let kids = self.cst.children(block);
        let end = *kids.last()?;
        if self.cst.node_text(end).trim() != "end" {
            return None;
        }
        let at = self.line_start(self.cst.node_span(end).start);
        if !self.text[at..self.cst.node_span(end).start].trim().is_empty() {
            return None;
        }
        let indent = match kids.len() {
            n if n >= 2 => self.cst.indent_of(kids[n - 2]).to_string(),
            _ => format!("{}    ", self.cst.indent_of(block)),
        };
        Some(TextEdit {
            range: at..at,
            new_text: format!("{indent}{line}{}", self.eol),
        })
    }

    /// Every written occurrence of `old` outside the `skip` spans becomes `new`.
    pub fn rename_refs(&self, old: &str, new: &str, skip: &[Span]) -> Vec<TextEdit> {
        self.m
            .refs
            .iter()
            .filter(|r| r.id == old)
            .filter(|r| !skip.iter().any(|s| s.start <= r.span.start && r.span.end <= s.end))
            .map(|r| replace(&r.span, new))
            .collect()
    }

    /// `class` and `style` statements whose targets changed.
    pub fn class_style_edits(&self) -> Option<Vec<TextEdit>> {
        let (m, a) = (self.m, self.a);
        if m.class_assigns.len() != a.class_assigns.len() || m.styles.len() != a.styles.len() {
            return None;
        }
        let mut out = Vec::new();
        for (x, y) in m.class_assigns.iter().zip(&a.class_assigns) {
            if x.targets != y.targets {
                out.push(replace(
                    &x.stmt,
                    format!("class {} {}", y.targets.join(","), y.classes.join(",")),
                ));
            }
        }
        for (x, y) in m.styles.iter().zip(&a.styles) {
            if x.target != y.target {
                out.push(replace(&x.stmt, format!("style {} {}", y.target, y.css)));
            }
        }
        Some(out)
    }

    // ---- set property --------------------------------------------------------------------

    fn set_property(&self, id: ElementId, key: &str) -> Option<Vec<TextEdit>> {
        match (self.m.find(id)?, self.a.find(id)?) {
            (Found::Entity(e), Found::Entity(ae)) => self.entity_edit(e, ae, key),
            (Found::Boundary(b), Found::Boundary(ab)) => {
                // The name group, its metadata and its marks are rewritten together.
                let head = b.name.start..b.header.end;
                let mut out = vec![replace(&head, boundary_name(ab))];
                if ab.id != b.id {
                    out.extend(self.rename_refs(&b.id, &ab.id, std::slice::from_ref(&head)));
                    out.extend(self.class_style_edits()?);
                }
                Some(out)
            }
            (Found::Note(n), Found::Note(an)) => {
                let mut out = Vec::new();
                if an.label != n.label {
                    out.push(replace(&n.label_span, quote_label(&an.label)));
                }
                if an.target != n.target {
                    out.push(replace(&n.target_span, an.target.clone()));
                }
                Some(out)
            }
            (Found::Json(j), Found::Json(aj)) => {
                let mut out = Vec::new();
                if aj.raw != j.raw {
                    out.push(replace(&j.raw_span, aj.raw.clone()));
                }
                if aj.marks != j.marks {
                    out.push(replace(&j.stmt, json_line(aj)));
                }
                if aj.id != j.id {
                    out.extend(self.rename_refs(&j.id, &aj.id, &[]));
                    out.extend(self.class_style_edits()?);
                }
                (out.len() < 3).then_some(out)
            }
            (Found::Rel(r), Found::Rel(ar)) => self.rel_edit(r, ar, key),
            _ => None,
        }
    }

    fn entity_edit(&self, e: &Entity, ae: &Entity, key: &str) -> Option<Vec<TextEdit>> {
        let occ = match e.sole_decl() {
            Some(o) => o,
            None if e.occs.iter().all(|o| !o.declares) => e.occs.first()?,
            None => return None,
        };
        let mut out = vec![replace(&occ.whole, entity_name(ae))];
        if key == "id" && ae.id != e.id {
            out.extend(self.rename_refs(&e.id, &ae.id, std::slice::from_ref(&occ.whole)));
            out.extend(self.class_style_edits()?);
        }
        Some(out)
    }

    fn rel_edit(&self, r: &Relation, ar: &Relation, key: &str) -> Option<Vec<TextEdit>> {
        let op = |ar: &Relation| replace(&r.op, format!(" {} ", rel_op(ar)));
        match key {
            "animation" => self.anim_edit(r, ar),
            "id" => {
                let mut out = vec![op(ar)];
                if let (Some(old), Some(new)) = (&r.id, &ar.id) {
                    out.extend(self.rename_refs(old, new, std::slice::from_ref(&r.op)));
                    out.extend(self.class_style_edits()?);
                }
                Some(out)
            }
            _ => Some(vec![op(ar)]),
        }
    }

    fn anim_edit(&self, r: &Relation, ar: &Relation) -> Option<Vec<TextEdit>> {
        let id = r.id.as_ref()?;
        let assigns: Vec<_> = self.m.meta_assigns.iter().filter(|a| &a.target == id).collect();
        match (assigns.as_slice(), anim_line(ar)) {
            ([], None) => Some(Vec::new()),
            ([], Some(l)) => Some(vec![self.append(&l)?]),
            ([a], Some(l)) => Some(vec![replace(&a.stmt, l)]),
            ([a], None) => Some(vec![self.delete_stmt(&a.stmt)?]),
            _ => None,
        }
    }

    // ---- add and connect -----------------------------------------------------------------

    fn add_element(&self) -> Option<Vec<TextEdit>> {
        let new = ElementId(self.m.next_counters().0);
        let edit = match self.a.find(new)? {
            Found::Entity(e) => match &e.parent {
                Some(p) => self.insert_in_boundary(p, &entity_line(e))?,
                None => self.append(&entity_line(e))?,
            },
            Found::Boundary(b) => self.append(&format!("{}{}end", boundary_header(b), self.eol))?,
            Found::Note(n) => self.append(&note_line(n))?,
            Found::Json(j) => self.append(&json_line(j))?,
            Found::Rel(_) => return None,
        };
        Some(vec![edit])
    }

    fn connect(&self) -> Option<Vec<TextEdit>> {
        let r = self.a.rels.last()?;
        let mut line = rel_line(r);
        if let Some(l) = anim_line(r) {
            line = format!("{line}{}{l}", self.eol);
        }
        Some(vec![self.append(&line)?])
    }

    fn reconnect(&self, edge: ElementId, end: alp_core::EdgeEnd) -> Option<Vec<TextEdit>> {
        let r = self.m.rels.iter().find(|r| r.eid == edge)?;
        let ar = self.a.rels.iter().find(|r| r.eid == edge)?;
        Some(vec![match end {
            alp_core::EdgeEnd::From if !r.from_decl => replace(&r.from_span, ar.from.clone()),
            alp_core::EdgeEnd::To if !r.to_decl => replace(&r.to_span, ar.to.clone()),
            _ => return None,
        }])
    }

    fn direction(&self) -> Option<Vec<TextEdit>> {
        let dir = self.a.direction?;
        let line = format!("direction {}", dir.as_str());
        Some(vec![match &self.m.direction_stmt {
            Some(s) => replace(s, line),
            None => self.cst.insert_line_after_node(*self.cst.roots.first()?, &line),
        }])
    }
}

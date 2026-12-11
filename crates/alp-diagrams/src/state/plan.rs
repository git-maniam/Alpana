//! Minimal text edits for state diagram commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! The command is applied to a copy of the model; the planner then diffs the statement tree
//! before and after. Statements are matched by their uid and scope: a missing one is deleted, a
//! new one is inserted after its predecessor, a changed one is rewritten in place (only the label
//! when only the label changed). A composite is matched as a whole, so its body is diffed in
//! turn. The finished plan is checked by parsing the edited text again (`checked_plan`); a plan
//! that does not reproduce the model becomes `None` and the engine regenerates the body.

use super::model::{ScopeId, StateDiagram, Stmt, ROOT};
use super::parser;
use super::serialize::stmt_lines;
use alp_core::plan_check::checked_plan;
use alp_core::{DiagramModel, ModelCommand, ParseInput, ParseOutcome, SerializeStyle};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::{Cst, NodeId};
use alp_mermaid_common::diag::{Severity, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use std::collections::{HashMap, HashSet};

/// Indentation of one nesting level in new text.
pub(super) const UNIT: &str = "    ";

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let old = before.as_any().downcast_ref::<StateDiagram>()?;
    let mut new = old.clone();
    new.apply(cmd).ok()?;
    let expected = new.serialize(&SerializeStyle::default());
    let mut p = Planner { old, new: &new, cst, eol: cst.eol(), edits: Vec::new(), deleted: Vec::new() };
    p.run()?;
    let edits = p.finish();
    checked_plan(&cst.text, edits, &expected, reparse)
}

/// The canonical text of `text`, or `None` when it has errors.
fn reparse(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src: text, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out.diagnostics.iter().any(|d| d.severity == Severity::Error) {
                return None;
            }
            out.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

/// The composite that owns a scope.
#[derive(Clone)]
pub(super) struct Owner {
    /// Indentation of the composite's line.
    pub indent: String,
    /// Offset of its `{`.
    pub open: usize,
}

pub(super) struct Planner<'a> {
    pub old: &'a StateDiagram,
    pub new: &'a StateDiagram,
    pub cst: &'a Cst,
    pub eol: &'static str,
    pub edits: Vec<TextEdit>,
    deleted: Vec<NodeId>,
}

pub(super) fn replace(range: std::ops::Range<usize>, text: &str) -> TextEdit {
    TextEdit { range, new_text: text.to_string() }
}

impl Planner<'_> {
    fn run(&mut self) -> Option<()> {
        let mut stack: Vec<(ScopeId, Option<Owner>)> = vec![(ROOT, None)];
        while let Some((sid, owner)) = stack.pop() {
            self.scope(sid, owner.as_ref(), &mut stack)?;
        }
        Some(())
    }

    fn finish(mut self) -> Vec<TextEdit> {
        for n in std::mem::take(&mut self.deleted) {
            self.edits.push(self.cst.delete_node(n));
        }
        self.edits
    }

    pub(super) fn mark_delete(&mut self, n: NodeId) {
        if !self.deleted.contains(&n) {
            self.deleted.push(n);
        }
    }

    pub(super) fn delete(&mut self, s: &Stmt) -> Option<()> {
        self.mark_delete(s.src.node?);
        Some(())
    }

    /// The indentation of the statements of a scope.
    pub(super) fn scope_indent(&self, sid: ScopeId, owner: Option<&Owner>) -> String {
        let known = self.old.scopes[sid].stmts.iter().find_map(|s| s.src.node);
        match (known, owner) {
            (Some(n), _) => self.cst.indent_of(n).to_string(),
            (None, Some(o)) => format!("{}{UNIT}", o.indent),
            (None, None) => UNIT.to_string(),
        }
    }

    fn scope(&mut self, sid: ScopeId, owner: Option<&Owner>, stack: &mut Vec<(ScopeId, Option<Owner>)>) -> Option<()> {
        let old = &self.old.scopes[sid].stmts;
        let new = &self.new.scopes[sid].stmts;
        let in_new: HashSet<u64> = new.iter().map(|s| s.uid).collect();
        let in_old: HashMap<u64, &Stmt> = old.iter().map(|s| (s.uid, s)).collect();
        for o in old {
            if !in_new.contains(&o.uid) {
                self.delete(o)?;
            }
        }
        let indent = self.scope_indent(sid, owner);
        let mut prev: Option<NodeId> = None;
        let mut pending: Vec<String> = Vec::new();
        for n in new {
            match in_old.get(&n.uid) {
                Some(o) => {
                    self.flush(sid, owner, prev, &mut pending)?;
                    self.change(o, n, &indent, stack)?;
                    prev = Some(o.src.node?);
                }
                None => stmt_lines(self.new, n, &indent, UNIT, &mut pending),
            }
        }
        self.flush(sid, owner, prev, &mut pending)
    }

    /// Insert the pending lines after `prev`, or at the start of the scope.
    fn flush(&mut self, sid: ScopeId, owner: Option<&Owner>, prev: Option<NodeId>, pending: &mut Vec<String>) -> Option<()> {
        if pending.is_empty() {
            return Some(());
        }
        let text = pending.join(self.eol);
        pending.clear();
        let edit = match (prev, owner) {
            (Some(n), _) => self.cst.insert_line_after_node(n, &text),
            (None, None) => self.cst.insert_line_after_node(self.old.header_src.node?, &text),
            (None, Some(o)) => match self.old.scopes[sid].divider.node {
                Some(d) => self.cst.insert_line_after_node(d, &text),
                None => self.after_open(o.open, &text),
            },
        };
        self.edits.push(edit);
        Some(())
    }

    /// Insert `text` as new lines right after the `{` at `open`.
    fn after_open(&self, open: usize, text: &str) -> TextEdit {
        let t = &self.cst.text;
        let after = (open + 1).min(t.len());
        let line_end = t[after..].find('\n').map_or(t.len(), |i| after + i);
        let rest = t[after..line_end].trim();
        if rest.is_empty() || rest.starts_with("%%") {
            if line_end < t.len() {
                replace(line_end + 1..line_end + 1, &format!("{text}{}", self.eol))
            } else {
                replace(t.len()..t.len(), &format!("{}{text}", self.eol))
            }
        } else {
            replace(after..after, &format!("{}{text}{}", self.eol, self.eol))
        }
    }

    /// Insert `lines` as new lines before the `}` at `close`.
    pub(super) fn before_close(&self, close: usize, owner_indent: &str, lines: &[String]) -> TextEdit {
        let t = &self.cst.text;
        let line_start = t[..close].rfind('\n').map_or(0, |i| i + 1);
        let text = lines.join(self.eol);
        if t[line_start..close].trim().is_empty() {
            replace(line_start..line_start, &format!("{text}{}", self.eol))
        } else {
            replace(close..close, &format!("{}{text}{}{owner_indent}", self.eol, self.eol))
        }
    }
}

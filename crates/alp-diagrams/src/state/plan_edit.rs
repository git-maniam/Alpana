//! The in-place part of the planner: how one matched statement, composite or region list
//! changes.

use super::model::{Form, ScopeId, StateStmt, Stmt, StmtKind};
use super::plan::{replace, Owner, Planner, UNIT};
use super::serialize::{note_is_single_line, state_head, stmt_lines};
use alp_mermaid_common::diag::TextEdit;

type Stack = Vec<(ScopeId, Option<Owner>)>;

impl Planner<'_> {
    /// Edit the text of `o` (old) so it reads as `n` (new).
    pub(super) fn change(&mut self, o: &Stmt, n: &Stmt, indent: &str, stack: &mut Stack) -> Option<()> {
        if let (StmtKind::State(a), StmtKind::State(b)) = (&o.kind, &n.kind) {
            if a.body.is_some() || b.body.is_some() {
                return self.composite(o, a, b, stack);
            }
        }
        if o.kind == n.kind {
            return Some(());
        }
        if let Some(edit) = Self::micro(o, n) {
            self.edits.push(edit);
            return Some(());
        }
        let mut lines = Vec::new();
        stmt_lines(self.new, n, indent, UNIT, &mut lines);
        let text = lines.join(self.eol);
        let text = text.strip_prefix(indent).unwrap_or(&text);
        self.edits.push(replace(o.src.span.clone(), text));
        Some(())
    }

    /// A change that touches only the label, description or text of a statement.
    fn micro(o: &Stmt, n: &Stmt) -> Option<TextEdit> {
        match (&o.kind, &n.kind) {
            (StmtKind::State(a), StmtKind::State(b))
                if a.id == b.id && a.form == b.form && a.stereo == b.stereo && a.marks == b.marks && matches!(a.form, Form::Colon | Form::Alias) =>
            {
                let d = b.desc.as_deref().filter(|d| !d.is_empty())?;
                Some(replace(o.src.label.clone()?, d))
            }
            (StmtKind::Trans(a), StmtKind::Trans(b)) if a.from == b.from && a.to == b.to => {
                let new = b.label.as_deref().filter(|l| !l.is_empty());
                match (&a.label, new) {
                    (Some(_), Some(t)) => Some(replace(o.src.label.clone()?, t)),
                    (None, Some(t)) => Some(replace(o.src.span.end..o.src.span.end, &format!(" : {t}"))),
                    (Some(_), None) => Some(replace(o.src.label_ext.clone()?, "")),
                    (None, None) => None,
                }
            }
            (StmtKind::Note(a), StmtKind::Note(b)) if a.target == b.target && a.side == b.side && note_is_single_line(&b.text) => {
                Some(replace(o.src.label.clone()?, &b.text))
            }
            _ => None,
        }
    }

    /// A composite that stays a composite: its header, its regions and, through the stack, the
    /// statements of its regions.
    fn composite(&mut self, o: &Stmt, a: &StateStmt, b: &StateStmt, stack: &mut Stack) -> Option<()> {
        let (ba, bb) = (a.body.as_ref()?, b.body.as_ref()?);
        let own_indent = self.cst.indent_of(o.src.node?).to_string();
        if state_head(a) != state_head(b) {
            self.edits.push(replace(ba.header.clone(), &state_head(b)));
        }
        let owner = Owner { indent: own_indent.clone(), open: ba.open };
        let kept: Vec<ScopeId> = bb.scopes.iter().copied().filter(|s| ba.scopes.contains(s)).collect();
        if bb.scopes.get(..kept.len()) != Some(&kept[..]) {
            return None;
        }
        let added = &bb.scopes[kept.len()..];
        for &s in &ba.scopes {
            if bb.scopes.contains(&s) {
                stack.push((s, Some(owner.clone())));
            }
        }
        for (i, &r) in ba.scopes.iter().enumerate() {
            if bb.scopes.contains(&r) {
                continue;
            }
            for st in &self.old.scopes[r].stmts {
                self.delete(st)?;
            }
            // A region goes with its `--`; the first one has none, so the next one's goes.
            let divider = match self.old.scopes[r].divider.node {
                Some(d) => Some(d),
                None => ba.scopes.get(i + 1).and_then(|&nx| self.old.scopes[nx].divider.node),
            };
            if let Some(d) = divider {
                self.mark_delete(d);
            }
        }
        if !added.is_empty() {
            if ba.close == 0 {
                return None;
            }
            let inner = self.scope_indent(*ba.scopes.first()?, Some(&owner));
            let mut lines = Vec::new();
            for &s in added {
                lines.push(format!("{inner}--"));
                for st in &self.new.scopes[s].stmts {
                    stmt_lines(self.new, st, &inner, UNIT, &mut lines);
                }
            }
            let edit = self.before_close(ba.close, &own_indent, &lines);
            self.edits.push(edit);
        }
        Some(())
    }
}

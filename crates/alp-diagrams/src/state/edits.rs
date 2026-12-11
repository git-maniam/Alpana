//! `DiagramModel::apply` for state diagrams: what each command does to the statement tree.
//!
//! The planner (`plan.rs`) turns the difference between the tree before and after a command into
//! minimal text edits, so the effect of a command is defined here once. Every command works on a
//! copy and is atomic. Rules that keep the text valid Mermaid are enforced here by refusing the
//! command (`ModelError::Invalid`).

use super::derive::Elem;
use super::model::{
    Body, Dir, End, Form, NoteStmt, ScopeId, Side, StateDiagram, StateStmt, Stereo,
    StmtKind, TransStmt, ROOT, STAR,
};
use alp_core::{ElementId, ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_mermaid_common::ident;

/// Words that start a statement; a state with such an id would be misread.
pub const RESERVED: &[&str] = &[
    "state", "note", "direction", "class", "classDef", "style", "click", "hide", "scale", "accTitle",
    "accDescr", "as", "left", "right", "of", "default",
];

pub(super) fn inv(s: &str) -> ModelError {
    ModelError::Invalid(s.to_string())
}

/// Entry point of `DiagramModel::apply`: all or nothing.
pub fn apply(m: &mut StateDiagram, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut w = m.clone();
    w.run(cmd)?;
    *m = w;
    Ok(())
}

/// `text` without its entity codes (`#35;`, `#quot;`), which Mermaid decodes before parsing, so
/// their `;` is not a statement separator.
fn without_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let n = tail.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(tail.len());
        if n > 0 && tail[n..].starts_with(';') {
            rest = &tail[n + 1..];
        } else {
            out.push('#');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// A description, label or transition text that Mermaid can read back.
pub(super) fn check_text(t: &str) -> Result<(), ModelError> {
    let plain = without_entities(t);
    if plain.contains(['\n', ';']) || plain.contains("::") || plain.ends_with(':') {
        return Err(inv("This text cannot contain a line break, `;` or `::`, or end with `:`."));
    }
    Ok(())
}

pub(super) fn valid_new_id(id: &str) -> bool {
    !id.is_empty()
        && id != STAR
        && !id.chars().any(|c| c.is_whitespace() || matches!(c, ':' | '{' | '}' | ';' | '"' | '-' | '<' | '>' | '[' | ']'))
        && !id.contains("%%")
        && !id.starts_with('#')
        && !RESERVED.iter().any(|r| r.eq_ignore_ascii_case(id))
}

type Loc = (ScopeId, usize);
type Props<'a> = &'a [(PropKey, PropValue)];

fn prop(props: Props<'_>, key: &str) -> Option<String> {
    props.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_str()).map(str::to_string)
}

impl StateDiagram {
    fn run(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        match cmd {
            ModelCommand::Batch(cmds) => {
                for c in cmds {
                    self.run(c)?;
                }
                return Ok(());
            }
            ModelCommand::AddElement { kind, id_hint, props, parent } => self.add(kind, id_hint.as_deref(), props, *parent)?,
            ModelCommand::RemoveElements { ids, keep_children } => self.remove(ids, *keep_children)?,
            ModelCommand::SetProperty { ids, key, value } => {
                for id in ids {
                    self.set_prop(*id, key, value)?;
                    self.rebuild();
                }
            }
            ModelCommand::SetDiagramProperty { key, value } => self.set_diagram(key, value)?,
            ModelCommand::Connect { from, to, props } => self.connect(*from, *to, props)?,
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to)?,
            ModelCommand::Reparent { ids, parent } => self.reparent(ids, *parent)?,
            ModelCommand::Reorder { .. } => return Err(ModelError::Unsupported),
        }
        self.normalize();
        self.rebuild();
        Ok(())
    }

    pub(super) fn elem(&self, id: ElementId) -> Result<Elem, ModelError> {
        self.d.elem_of(id).cloned().ok_or(ModelError::UnknownElement)
    }

    /// Drop empty trailing regions (Mermaid rejects them).
    fn normalize(&mut self) {
        for sid in 0..self.scopes.len() {
            for i in 0..self.scopes[sid].stmts.len() {
                while let Some(StmtKind::State(StateStmt { body: Some(b), .. })) = self.scopes[sid].stmts.get(i).map(|s| &s.kind) {
                    let Some(&last) = b.scopes.last() else { break };
                    if b.scopes.len() < 2 || !self.scopes[last].stmts.is_empty() {
                        break;
                    }
                    if let StmtKind::State(StateStmt { body: Some(b), .. }) = &mut self.scopes[sid].stmts[i].kind {
                        b.scopes.pop();
                    }
                }
            }
        }
    }

    // ---- small helpers -----------------------------------------------------------------------

    /// Index at which a new declaration goes: after the last statement that is not styling.
    pub(super) fn append_pos(&self, scope: ScopeId) -> usize {
        let st = &self.scopes[scope].stmts;
        st.iter()
            .rposition(|s| !matches!(s.kind, StmtKind::ClassDef { .. } | StmtKind::Class { .. } | StmtKind::Style { .. }))
            .map_or(0, |i| i + 1)
    }

    /// Index at which a new transition goes: after the last transition, else like a declaration.
    pub(super) fn trans_pos(&self, scope: ScopeId) -> usize {
        let st = &self.scopes[scope].stmts;
        st.iter()
            .rposition(|s| matches!(s.kind, StmtKind::Trans(_)))
            .map_or_else(|| self.append_pos(scope), |i| i + 1)
    }

    pub(super) fn insert_stmt(&mut self, scope: ScopeId, at: usize, kind: StmtKind) -> u64 {
        let st = self.new_stmt(kind);
        let uid = st.uid;
        let v = &mut self.scopes[scope].stmts;
        let at = at.min(v.len());
        v.insert(at, st);
        uid
    }

    fn pick_id(&self, hint: Option<&str>, prefix: &str) -> String {
        if let Some(h) = hint.filter(|h| valid_new_id(h) && !self.d.states.contains_key(*h)) {
            return h.to_string();
        }
        ident::fresh_id(prefix, &|s| self.d.states.contains_key(s), RESERVED)
    }

    fn last_state_in(&self, scope: ScopeId) -> Option<String> {
        self.scopes[scope].stmts.iter().rev().find_map(|s| match &s.kind {
            StmtKind::State(st) => Some(st.id.clone()),
            StmtKind::Trans(t) => [&t.to, &t.from].into_iter().find(|e| !e.is_star()).map(|e| e.name.clone()),
            StmtKind::Note(n) => Some(n.target.clone()),
            _ => None,
        })
    }

    /// The statement location of the composite that has `scope` in its body.
    fn owner_loc(&self, scope: ScopeId) -> Option<Loc> {
        self.d.order.iter().copied().find(|&(s, i)| {
            matches!(&self.scopes[s].stmts[i].kind, StmtKind::State(StateStmt { body: Some(b), .. }) if b.scopes.contains(&scope))
        })
    }

    /// Insert bare declarations for states left without a mention, at the given positions.
    pub(super) fn ensure_mentions(&mut self, wanted: Vec<(String, ScopeId, usize)>) {
        if wanted.is_empty() {
            return;
        }
        self.rebuild();
        let mut shift: std::collections::HashMap<ScopeId, usize> = std::collections::HashMap::new();
        for (name, scope, pos) in wanted {
            if self.d.states.contains_key(&name) {
                continue;
            }
            let (scope, pos) = if self.d.scopes.get(scope).is_some_and(|s| s.reachable) { (scope, pos) } else { (ROOT, usize::MAX) };
            let k = shift.entry(scope).or_insert(0);
            self.insert_stmt(scope, pos.saturating_add(*k), bare(&name));
            *k += 1;
            self.rebuild();
        }
    }

    // ---- AddElement --------------------------------------------------------------------------

    fn add(&mut self, kind: &ElementKind, hint: Option<&str>, props: Props<'_>, parent: Option<ElementId>) -> Result<(), ModelError> {
        let kind = kind.0.as_str();
        if kind == "region" {
            return self.add_region(parent);
        }
        let scope = self.scope_of_container(parent).ok_or_else(|| inv("Only a composite state can contain other elements."))?;
        let at = self.append_pos(scope);
        match kind {
            "state" => {
                let stereo = prop(props, "kind").and_then(|k| Stereo::parse(&k));
                let id = self.pick_id(hint, stereo.map_or("s", Stereo::as_str));
                let label = prop(props, "label").map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && stereo.is_none());
                if let Some(l) = &label {
                    check_text(l)?;
                }
                let marks = if stereo.is_some() { Vec::new() } else { class_list(&prop(props, "classes").unwrap_or_default()) };
                let form = match (stereo, &label) {
                    (Some(_), _) => Form::Stereo,
                    (None, Some(_)) => Form::Colon,
                    _ => Form::Bare,
                };
                self.insert_stmt(scope, at, StmtKind::State(StateStmt { id, form, desc: label, stereo, marks, body: None }));
            }
            "composite" => {
                let id = self.pick_id(hint, "s");
                let label = prop(props, "label").map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
                if let Some(l) = &label {
                    check_text(l)?;
                    if l.contains('"') {
                        return Err(inv("A composite state title cannot contain a quote."));
                    }
                }
                let sid = self.new_scope();
                if let Some(d) = prop(props, "direction").and_then(|d| Dir::parse(&d)) {
                    let st = self.new_stmt(StmtKind::Direction(d));
                    self.scopes[sid].stmts.push(st);
                }
                let body = Body { scopes: vec![sid], header: 0..0, open: 0, close: 0 };
                let form = if label.is_some() { Form::Alias } else { Form::Keyword };
                self.insert_stmt(scope, at, StmtKind::State(StateStmt { id, form, desc: label, stereo: None, marks: Vec::new(), body: Some(body) }));
            }
            "note" => {
                let text = prop(props, "label").map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).unwrap_or_else(|| "Note".to_string());
                let side = if prop(props, "side").as_deref() == Some("left") { Side::Left } else { Side::Right };
                let mut at = at;
                let target = match prop(props, "target").filter(|t| self.d.states.contains_key(t)).or_else(|| self.last_state_in(scope)) {
                    Some(t) => t,
                    None => {
                        let id = self.pick_id(None, "s");
                        self.insert_stmt(scope, at, bare(&id));
                        at += 1;
                        id
                    }
                };
                self.insert_stmt(scope, at, StmtKind::Note(NoteStmt { eid: ElementId(0), target, side, text }));
            }
            "start" | "end" => {
                let is_start = kind == "start";
                let si = &self.d.scopes[scope];
                if (is_start && si.uses_start) || (!is_start && si.uses_end) {
                    return Err(inv(if is_start { "This level already has a start." } else { "This level already has an end." }));
                }
                let id = self.pick_id(hint, "s");
                let (from, to) = if is_start { (End::star(), End::state(&id)) } else { (End::state(&id), End::star()) };
                let at = self.trans_pos(scope);
                self.insert_stmt(scope, at, StmtKind::Trans(TransStmt { eid: ElementId(0), from, to, label: None }));
            }
            _ => return Err(inv("This kind of element cannot be added to a state diagram.")),
        }
        Ok(())
    }

    fn add_region(&mut self, parent: Option<ElementId>) -> Result<(), ModelError> {
        let id = parent.ok_or_else(|| inv("Drop the divider inside a composite state."))?;
        let loc = match self.elem(id)? {
            Elem::Region(sid) => self.owner_loc(sid),
            Elem::State(n) => self.d.states.get(&n).and_then(|s| s.composite),
            _ => None,
        }
        .ok_or_else(|| inv("Drop the divider inside a composite state."))?;
        let new_id = self.pick_id(None, "s");
        let sid = self.new_scope();
        let st = self.new_stmt(bare(&new_id));
        self.scopes[sid].stmts.push(st);
        if let StmtKind::State(StateStmt { body: Some(b), .. }) = &mut self.scopes[loc.0].stmts[loc.1].kind {
            b.scopes.push(sid);
        }
        Ok(())
    }

    // ---- diagram properties -----------------------------------------------------------------

    fn set_diagram(&mut self, key: &str, value: &PropValue) -> Result<(), ModelError> {
        match key {
            "direction" => self.set_direction(ROOT, value),
            _ => Err(ModelError::Unsupported),
        }
    }

    pub(super) fn set_direction(&mut self, scope: ScopeId, value: &PropValue) -> Result<(), ModelError> {
        let new = match value {
            PropValue::None => None,
            PropValue::Str(s) if s.is_empty() => None,
            PropValue::Str(s) => Some(Dir::parse(s).ok_or_else(|| inv("Direction is TB, BT, RL or LR."))?),
            _ => return Err(inv("Direction is TB, BT, RL or LR.")),
        };
        let st = &mut self.scopes[scope].stmts;
        let pos = st.iter().rposition(|s| matches!(s.kind, StmtKind::Direction(_)));
        match (pos, new) {
            (Some(i), Some(d)) => st[i].kind = StmtKind::Direction(d),
            (None, Some(d)) => {
                let at = st.iter().take_while(|s| matches!(s.kind, StmtKind::AccTitle(_) | StmtKind::AccDescr(_))).count();
                self.insert_stmt(scope, at, StmtKind::Direction(d));
            }
            (_, None) => st.retain(|s| !matches!(s.kind, StmtKind::Direction(_))),
        }
        Ok(())
    }

    // ---- connections -------------------------------------------------------------------------

    /// One end of a new transition: the end and, for `[*]`, the scope it belongs to.
    fn endpoint(&self, id: ElementId, from: bool) -> Result<(End, Option<ScopeId>), ModelError> {
        match self.elem(id)? {
            Elem::State(n) => Ok((End::state(&n), None)),
            Elem::Start(sc) if from => Ok((End::star(), Some(sc))),
            Elem::End(sc) if !from => Ok((End::star(), Some(sc))),
            Elem::Start(_) => Err(inv("Nothing can lead to a start.")),
            Elem::End(_) => Err(inv("Nothing can leave an end.")),
            _ => Err(inv("Only states, starts and ends can be connected.")),
        }
    }

    /// The scope a transition between two ends is written in. A transition between states of
    /// one scope stays in it; any other goes to the top level, where mentioning a state does not
    /// move it out of its composite.
    fn trans_scope(&self, a: &(End, Option<ScopeId>), b: &(End, Option<ScopeId>)) -> Result<ScopeId, ModelError> {
        let home = |e: &End| self.d.home(&e.name).unwrap_or(ROOT);
        match (a.1, b.1) {
            (Some(x), Some(y)) if x == y => Ok(x),
            (Some(_), Some(_)) => Err(inv("A start and an end of different levels cannot be connected.")),
            (Some(x), None) | (None, Some(x)) => {
                let other = if a.1.is_some() { &b.0 } else { &a.0 };
                if home(other) == x {
                    Ok(x)
                } else {
                    Err(inv("A start or end connects only to states of its own level."))
                }
            }
            (None, None) => {
                let (ha, hb) = (home(&a.0), home(&b.0));
                Ok(if ha == hb { ha } else { ROOT })
            }
        }
    }

    fn connect(&mut self, from: ElementId, to: ElementId, props: Props<'_>) -> Result<(), ModelError> {
        let a = self.endpoint(from, true)?;
        let b = self.endpoint(to, false)?;
        let scope = self.trans_scope(&a, &b)?;
        let label = prop(props, "label").map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
        if let Some(l) = &label {
            check_text(l)?;
        }
        let at = self.trans_pos(scope);
        self.insert_stmt(scope, at, StmtKind::Trans(TransStmt { eid: ElementId(0), from: a.0, to: b.0, label }));
        Ok(())
    }

    fn reconnect(&mut self, edge: ElementId, end: alp_core::EdgeEnd, to: ElementId) -> Result<(), ModelError> {
        let Elem::Trans(sc, idx) = self.elem(edge)? else {
            return Err(inv("Only a transition can be reconnected."));
        };
        let StmtKind::Trans(t) = self.scopes[sc].stmts[idx].kind.clone() else {
            return Err(ModelError::UnknownElement);
        };
        let from_side = end == alp_core::EdgeEnd::From;
        let new = self.endpoint(to, from_side)?;
        let keep = if from_side { (t.to.clone(), t.to.is_star().then_some(sc)) } else { (t.from.clone(), t.from.is_star().then_some(sc)) };
        let (a, b) = if from_side { (new.clone(), keep) } else { (keep, new.clone()) };
        let scope = self.trans_scope(&a, &b)?;
        let old_end = if from_side { &t.from } else { &t.to };
        let stranded = (!old_end.is_star()).then(|| old_end.name.clone());
        let nt = TransStmt { eid: t.eid, from: a.0, to: b.0, label: t.label.clone() };
        if scope == sc {
            self.scopes[sc].stmts[idx].kind = StmtKind::Trans(nt);
        } else {
            let mut st = self.scopes[sc].stmts.remove(idx);
            st.kind = StmtKind::Trans(nt);
            let at = self.trans_pos(scope);
            let v = &mut self.scopes[scope].stmts;
            v.insert(at.min(v.len()), st);
        }
        if let Some(n) = stranded {
            self.ensure_mentions(vec![(n, sc, idx)]);
        }
        Ok(())
    }
}

/// A bare mention of a state.
pub(super) fn bare(id: &str) -> StmtKind {
    StmtKind::State(StateStmt { id: id.to_string(), form: Form::Bare, desc: None, stereo: None, marks: Vec::new(), body: None })
}

pub(super) fn class_list(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in s.split_whitespace() {
        if !c.contains([':', ';', ',', '{', '}']) && !out.iter().any(|x| x == c) {
            out.push(c.to_string());
        }
    }
    out
}

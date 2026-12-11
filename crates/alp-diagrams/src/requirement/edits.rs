//! Model mutation for Requirement commands (`DiagramModel::apply`). The text side of the same
//! commands is in [`super::plan`]; the engine checks that both agree (spec §10.3).
//!
//! `apply` works on a clone and replaces the model only on success, so a refused command leaves
//! it untouched.

use super::model::{Node, NodeKind, Relation, Requirement, Site};
use super::syntax::{
    canon_rel, canon_req_type, canon_risk, canon_verify, is_writable, one_line, Dir, Key,
    RESERVED_IDS,
};
use alp_core::model::{EdgeEnd, ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;
use std::collections::HashSet;

type Props = [(PropKey, PropValue)];

/// The relation a new connection gets when the palette has not chosen one.
pub const DEFAULT_REL: &str = "traces";

fn invalid(msg: &str) -> ModelError {
    ModelError::Invalid(msg.to_owned())
}

fn as_str(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::Str(s) => Some(s.as_str()),
        PropValue::None => Some(""),
        _ => None,
    }
}

fn next_eid(m: &Requirement) -> ElementId {
    let max = m
        .nodes
        .values()
        .map(|n| n.eid.0)
        .chain(m.relations.iter().map(|r| r.eid.0))
        .max()
        .unwrap_or(0);
    ElementId(max + 1)
}

/// Apply `cmd` to `m` (atomically).
pub fn apply(m: &mut Requirement, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = m.clone();
    run(&mut work, cmd)?;
    *m = work;
    Ok(())
}

fn run(m: &mut Requirement, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement { kind, id_hint, props, parent } => {
            if parent.is_some() {
                return Err(invalid("Requirements and elements are not nested."));
            }
            add(m, kind, id_hint.as_deref(), props)
        }
        ModelCommand::RemoveElements { ids, .. } => remove(m, ids),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_property(m, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => connect(m, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => reconnect(m, *edge, *end, *to),
        ModelCommand::SetDiagramProperty { key, value } if key == "direction" => {
            m.direction = match as_str(value) {
                Some("") => None,
                Some(s) => Some(Dir::parse(s).ok_or_else(|| invalid("A direction is TB, BT, RL or LR."))?),
                None => return Err(invalid("A direction is TB, BT, RL or LR.")),
            };
            Ok(())
        }
        ModelCommand::Batch(cmds) => cmds.iter().try_for_each(|c| run(m, c)),
        ModelCommand::SetDiagramProperty { .. }
        | ModelCommand::Reparent { .. }
        | ModelCommand::Reorder { .. } => Err(ModelError::Unsupported),
    }
}

// ---- add ----------------------------------------------------------------------------------

fn add(m: &mut Requirement, kind: &ElementKind, hint: Option<&str>, props: &Props) -> Result<(), ModelError> {
    let (nk, prefix, kw) = match kind.0.as_str() {
        "requirement" => (NodeKind::Requirement, "req", "requirement"),
        "element" => (NodeKind::Element, "elem", "element"),
        _ => return Err(invalid("Create relations by connecting two elements.")),
    };
    let ok_hint = hint.filter(|h| {
        super::syntax::is_bare(h)
            && !h.contains(char::is_whitespace)
            && !m.nodes.contains_key(*h)
    });
    let name = match ok_hint {
        Some(h) => h.to_owned(),
        None => fresh_id(prefix, &|s| m.nodes.contains_key(s), RESERVED_IDS),
    };
    let mut node = Node::new(nk, kw, &name);
    node.seq = m.bump_seq();
    node.eid = next_eid(m);
    let id = node.eid;
    m.nodes.insert(name, node);
    for (k, v) in props {
        if k != "name" {
            set_property(m, id, k, v)?;
        }
    }
    if let Some((_, PropValue::Str(n))) = props.iter().find(|(k, _)| k == "name") {
        set_property(m, id, "name", &PropValue::Str(n.clone()))?;
    }
    Ok(())
}

// ---- properties ---------------------------------------------------------------------------

fn set_property(m: &mut Requirement, id: ElementId, key: &str, v: &PropValue) -> Result<(), ModelError> {
    if let Some(name) = m.node_by_eid(id).map(|n| n.name.clone()) {
        return set_node(m, &name, key, v);
    }
    match m.rel_by_eid(id) {
        Some((i, _)) => set_rel(m, i, key, v),
        None => Err(ModelError::UnknownElement),
    }
}

fn set_node(m: &mut Requirement, name: &str, key: &str, v: &PropValue) -> Result<(), ModelError> {
    match key {
        "name" | "label" => {
            let to = as_str(v).ok_or_else(|| invalid("A name must be text."))?.trim().to_owned();
            rename(m, name, &to)
        }
        "type" if m.nodes.get(name).is_some_and(|n| n.kind == NodeKind::Requirement) => {
            let t = as_str(v)
                .and_then(canon_req_type)
                .ok_or_else(|| invalid("Not a requirement type."))?;
            let n = m.nodes.get_mut(name).ok_or(ModelError::UnknownElement)?;
            if canon_req_type(&n.kw) != Some(t) {
                n.kw = t.to_owned();
            }
            Ok(())
        }
        "classes" => {
            let s = as_str(v).ok_or_else(|| invalid("Classes must be text."))?.trim();
            if s.contains(char::is_whitespace) || s.contains([',', ':', '{']) {
                return Err(invalid("A requirement takes at most one class."));
            }
            m.nodes.get_mut(name).ok_or(ModelError::UnknownElement)?.class = (!s.is_empty()).then(|| s.to_owned());
            Ok(())
        }
        _ => {
            let k = Key::parse(key).ok_or(ModelError::Unsupported)?;
            let n = m.nodes.get_mut(name).ok_or(ModelError::UnknownElement)?;
            if !n.keys().contains(&k) {
                return Err(ModelError::Unsupported);
            }
            set_field(n, k, v)
        }
    }
}

/// Set (or, with an empty value, remove) a field.
fn set_field(n: &mut Node, k: Key, v: &PropValue) -> Result<(), ModelError> {
    let raw = as_str(v).ok_or_else(|| invalid("A field value must be text."))?;
    let val = one_line(raw.trim());
    if val.is_empty() {
        n.sites.retain(|s| s.key != k);
        return Ok(());
    }
    let val = match k {
        Key::Risk => canon_risk(&val).ok_or_else(|| invalid("The risk is low, medium or high."))?.to_owned(),
        Key::Verify => canon_verify(&val)
            .ok_or_else(|| invalid("The verification method is analysis, demonstration, inspection or test."))?
            .to_owned(),
        _ => {
            if !is_writable(&val) {
                return Err(invalid("A value cannot contain quotes."));
            }
            val
        }
    };
    match n.sites.iter_mut().rev().find(|s| s.key == k) {
        // The same word in another case keeps the source's spelling.
        Some(s) if s.value.eq_ignore_ascii_case(&val) && k.is_enum() => {}
        Some(s) => s.value = val,
        None => n.sites.push(Site { key: k, value: val, stmt: 0..0, value_span: 0..0 }),
    }
    Ok(())
}

fn rename(m: &mut Requirement, from: &str, to: &str) -> Result<(), ModelError> {
    if from == to {
        return Ok(());
    }
    if !is_writable(to) || to.contains(['\r', '\n']) {
        return Err(invalid("This name cannot be written: it is empty or has quotes or line breaks."));
    }
    if m.nodes.contains_key(to) {
        return Err(invalid("A requirement or element with this name exists."));
    }
    let old = std::mem::take(&mut m.nodes);
    m.nodes = old
        .into_iter()
        .map(|(k, mut n)| {
            if k == from {
                n.name = to.to_owned();
                (to.to_owned(), n)
            } else {
                (k, n)
            }
        })
        .collect();
    for r in &mut m.relations {
        if r.from == from {
            r.from = to.to_owned();
        }
        if r.to == from {
            r.to = to.to_owned();
        }
    }
    for c in &mut m.class_assigns {
        for t in &mut c.targets {
            if t.0 == from {
                t.0 = to.to_owned();
            }
        }
    }
    for s in &mut m.styles {
        if s.target.0 == from {
            s.target.0 = to.to_owned();
        }
    }
    Ok(())
}

fn set_rel(m: &mut Requirement, i: usize, key: &str, v: &PropValue) -> Result<(), ModelError> {
    let r = &mut m.relations[i];
    match key {
        "type" | "label" => {
            let w = as_str(v).and_then(canon_rel).ok_or_else(|| {
                invalid("The relation is contains, copies, derives, satisfies, verifies, refines or traces.")
            })?;
            if !r.rel.eq_ignore_ascii_case(w) {
                r.rel = w.to_owned();
            }
        }
        "direction" => match as_str(v) {
            Some("forward") => r.backward = false,
            Some("backward") => r.backward = true,
            _ => return Err(invalid("A relation is written forward or backward.")),
        },
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

// ---- connections --------------------------------------------------------------------------

fn node_name(m: &Requirement, id: ElementId) -> Result<String, ModelError> {
    match m.node_by_eid(id) {
        Some(n) => Ok(n.name.clone()),
        None if m.rel_by_eid(id).is_some() => Err(invalid("A relation connects requirements and elements.")),
        None => Err(ModelError::UnknownElement),
    }
}

fn connect(m: &mut Requirement, from: ElementId, to: ElementId, props: &Props) -> Result<(), ModelError> {
    let (a, b) = (node_name(m, from)?, node_name(m, to)?);
    let mut rel = DEFAULT_REL;
    let mut backward = false;
    for (k, v) in props {
        match (k.as_str(), v) {
            ("type", PropValue::Str(s)) => {
                rel = canon_rel(s).ok_or_else(|| invalid("Not a relation type."))?;
            }
            ("direction", PropValue::Str(s)) => backward = s == "backward",
            _ => {}
        }
    }
    let seq = m.bump_seq();
    let eid = next_eid(m);
    m.relations.push(Relation {
        eid,
        seq,
        from: a,
        to: b,
        backward,
        rel: rel.to_owned(),
        spans: Default::default(),
    });
    Ok(())
}

fn reconnect(m: &mut Requirement, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
    let name = node_name(m, to)?;
    let (i, _) = m.rel_by_eid(edge).ok_or(ModelError::UnknownElement)?;
    match end {
        EdgeEnd::From => m.relations[i].from = name,
        EdgeEnd::To => m.relations[i].to = name,
    }
    Ok(())
}

fn remove(m: &mut Requirement, ids: &[ElementId]) -> Result<(), ModelError> {
    let mut gone_nodes: HashSet<String> = HashSet::new();
    let mut gone_rels: HashSet<ElementId> = HashSet::new();
    for id in ids {
        if let Some(n) = m.node_by_eid(*id) {
            gone_nodes.insert(n.name.clone());
        } else if m.rel_by_eid(*id).is_some() {
            gone_rels.insert(*id);
        } else {
            return Err(ModelError::UnknownElement);
        }
    }
    m.relations
        .retain(|r| !gone_rels.contains(&r.eid) && !gone_nodes.contains(&r.from) && !gone_nodes.contains(&r.to));
    m.nodes.retain(|k, _| !gone_nodes.contains(k));
    for c in &mut m.class_assigns {
        c.targets.retain(|t| !gone_nodes.contains(&t.0));
    }
    m.class_assigns.retain(|c| !c.targets.is_empty());
    m.styles.retain(|s| !gone_nodes.contains(&s.target.0));
    Ok(())
}

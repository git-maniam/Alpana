//! Model commands for Architecture (`DiagramModel::apply`). Every command is atomic: it works on
//! a copy and replaces the model only on success.
//!
//! - `AddElement` kinds `service`, `group`, `junction`; props `label`, `icon`; the id is the hint
//!   when it is free and valid, else one made from the label or kind (never reserved, never
//!   split by Mermaid's lexer).
//! - `RemoveElements`: edges of removed nodes go too; `align` lines lose removed members and go
//!   when fewer than two remain. A removed group's contents move up a level (`keep_children`) or
//!   go with it.
//! - `SetProperty`: `label`, `icon` (a `"quoted"` value is a text icon); on edges `label`,
//!   `from_port`/`to_port` (`L`, `R`, `T`, `B`) and `from_arrow`/`to_arrow`.
//! - `Connect` between services and junctions (props as on edges; ports default to `R` → `L`),
//!   `Reconnect`, `Reparent` (into a group declared earlier than any group moved), `Batch`.
//!
//! Each statement keeps its `seq` (its identity for the edit planner); new ones get the next.

use super::model::{Align, Architecture, Edge, End, Group, Icon, Junction, Named, Service};
use super::syntax::{is_valid_id, Port};
use alp_core::model::{ModelCommand, ModelError, PropValue};
use alp_core::{EdgeEnd, ElementId};

fn invalid(msg: &str) -> ModelError {
    ModelError::Invalid(msg.to_owned())
}

pub fn apply(m: &mut Architecture, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut w = m.clone();
    apply_one(&mut w, cmd)?;
    w.rebuild_span_map();
    *m = w;
    Ok(())
}

fn apply_one(m: &mut Architecture, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement { kind, id_hint, props, parent } => add(m, &kind.0, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, keep_children } => remove(m, ids, *keep_children),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set(m, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => connect(m, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => reconnect(m, *edge, *end, *to),
        ModelCommand::Reparent { ids, parent } => reparent(m, ids, *parent),
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                apply_one(m, c)?;
            }
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn next_seq(m: &Architecture) -> u32 {
    let all = m.groups.iter().map(|x| x.seq)
        .chain(m.services.iter().map(|x| x.seq))
        .chain(m.junctions.iter().map(|x| x.seq))
        .chain(m.edges.iter().map(|x| x.seq))
        .chain(m.aligns.iter().map(|x| x.seq))
        .chain(m.meta.iter().map(|x| x.seq));
    all.max().unwrap_or(0) + 1
}

fn next_eid(m: &Architecture) -> ElementId {
    let all = m.groups.iter().map(|x| x.eid.0)
        .chain(m.services.iter().map(|x| x.eid.0))
        .chain(m.junctions.iter().map(|x| x.eid.0))
        .chain(m.edges.iter().map(|x| x.eid.0));
    ElementId(all.max().unwrap_or(0) + 1)
}

/// The Mermaid id named by element `id` when it is a group / a service or junction.
fn group_id(m: &Architecture, id: ElementId) -> Option<String> {
    m.group_by_eid(id).map(|g| g.id.clone())
}

fn node_id(m: &Architecture, id: ElementId) -> Option<String> {
    m.service_by_eid(id)
        .map(|s| s.id.clone())
        .or_else(|| m.junctions.iter().find(|j| j.eid == id).map(|j| j.id.clone()))
}

/// A fresh id from `base` (letters, digits, `_`), unique in `m`.
pub fn fresh_id(m: &Architecture, base: &str) -> String {
    let mut stem: String = base
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    stem = stem.trim_matches('_').to_owned();
    while stem.contains("__") {
        stem = stem.replace("__", "_");
    }
    if stem.is_empty() || !stem.as_bytes()[0].is_ascii_alphabetic() || !is_valid_id(&stem) {
        stem = format!("n_{stem}").trim_end_matches('_').to_owned();
    }
    stem.truncate(40);
    let mut id = stem.clone();
    let mut n = 2;
    while m.lookup(&id).is_some() || !is_valid_id(&id) {
        id = format!("{stem}_{n}");
        n += 1;
    }
    id
}

fn str_prop<'a>(props: &'a [(String, PropValue)], key: &str) -> Option<&'a str> {
    props.iter().find(|(k, _)| k == key).and_then(|(_, v)| match v {
        PropValue::Str(s) => Some(s.as_str()),
        _ => None,
    })
}

fn text_value(v: &PropValue) -> Result<Option<String>, ModelError> {
    match v {
        PropValue::Str(s) if s.trim().is_empty() => Ok(None),
        PropValue::Str(s) => {
            if s.contains(['\n', '\r']) {
                return Err(invalid("A label must be one line."));
            }
            Ok(Some(s.trim().to_owned()))
        }
        PropValue::None => Ok(None),
        _ => Err(invalid("Expected text.")),
    }
}

fn icon_value(v: &PropValue) -> Result<Option<Icon>, ModelError> {
    let Some(s) = text_value(v)? else { return Ok(None) };
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        return Ok(Some(Icon::Text(s)));
    }
    let ok = !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b':');
    if !ok {
        return Err(invalid("An icon code uses letters, digits, `-`, `_` and `:` (for example `aws:arch-amazon-ec2`)."));
    }
    Ok(Some(Icon::Code(s)))
}

fn port_value(v: &PropValue) -> Result<Port, ModelError> {
    match v {
        PropValue::Str(s) if s.len() == 1 => Port::parse(s.as_bytes()[0]).ok_or_else(|| invalid("A side is L, R, T or B.")),
        _ => Err(invalid("A side is L, R, T or B.")),
    }
}

fn bool_value(v: &PropValue) -> Result<bool, ModelError> {
    match v {
        PropValue::Bool(b) => Ok(*b),
        PropValue::None => Ok(false),
        _ => Err(invalid("Expected true or false.")),
    }
}

fn add(m: &mut Architecture, kind: &str, hint: Option<&str>, props: &[(String, PropValue)], parent: Option<ElementId>) -> Result<(), ModelError> {
    let parent = match parent {
        Some(p) => Some(group_id(m, p).ok_or_else(|| invalid("Only a group can contain other elements."))?),
        None => None,
    };
    let label = str_prop(props, "label").map(|s| text_value(&PropValue::Str(s.to_owned()))).transpose()?.flatten();
    let id = match hint {
        Some(h) if is_valid_id(h) && m.lookup(h).is_none() => h.to_owned(),
        _ => fresh_id(m, label.as_deref().unwrap_or(kind)),
    };
    let (seq, eid) = (next_seq(m), next_eid(m));
    let icon_prop = props.iter().find(|(k, _)| k == "icon").map(|(_, v)| v);
    match kind {
        "service" => m.services.push(Service {
            eid,
            seq,
            id,
            icon: icon_prop.map(icon_value).transpose()?.flatten(),
            title: label,
            parent,
            span: 0..0,
        }),
        "group" => {
            let icon = match icon_prop.map(icon_value).transpose()?.flatten() {
                Some(Icon::Code(c)) => Some(c),
                Some(Icon::Text(_)) => return Err(invalid("A group's icon must be an icon code.")),
                None => None,
            };
            m.groups.push(Group { eid, seq, id, icon, title: label, parent, span: 0..0 });
        }
        "junction" => m.junctions.push(Junction { eid, seq, id, parent, span: 0..0 }),
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

fn remove(m: &mut Architecture, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
    let mut gone: Vec<String> = Vec::new();
    let mut gone_edges: Vec<ElementId> = Vec::new();
    for id in ids {
        match (m.group_by_eid(*id), node_id(m, *id), m.edge_by_eid(*id)) {
            (Some(g), _, _) => gone.push(g.id.clone()),
            (_, Some(n), _) => gone.push(n),
            (_, _, Some(e)) => gone_edges.push(e.eid),
            _ => return Err(ModelError::UnknownElement),
        }
    }
    // Contents of removed groups: moved up, or removed (transitively).
    let removed_groups: Vec<String> = gone.iter().filter(|g| matches!(m.lookup(g), Some(Named::Group(_)))).cloned().collect();
    if keep_children {
        for gid in &removed_groups {
            let up = m.parent_of(gid).map(str::to_owned);
            // The new parent must not itself be removed.
            let up = up.filter(|u| !removed_groups.contains(u));
            for g in m.groups.iter_mut().filter(|x| x.parent.as_deref() == Some(gid.as_str())) {
                g.parent = up.clone();
            }
            for s in m.services.iter_mut().filter(|x| x.parent.as_deref() == Some(gid.as_str())) {
                s.parent = up.clone();
            }
            for j in m.junctions.iter_mut().filter(|x| x.parent.as_deref() == Some(gid.as_str())) {
                j.parent = up.clone();
            }
        }
    } else {
        let mut i = 0;
        while i < gone.len() {
            let gid = gone[i].clone();
            let inside = m.groups.iter().filter(|x| x.parent.as_deref() == Some(&gid)).map(|x| x.id.clone())
                .chain(m.services.iter().filter(|x| x.parent.as_deref() == Some(&gid)).map(|x| x.id.clone()))
                .chain(m.junctions.iter().filter(|x| x.parent.as_deref() == Some(&gid)).map(|x| x.id.clone()))
                .collect::<Vec<_>>();
            for x in inside {
                if !gone.contains(&x) {
                    gone.push(x);
                }
            }
            i += 1;
        }
    }
    let is_gone = |id: &str| gone.iter().any(|g| g == id);
    m.groups.retain(|x| !is_gone(&x.id));
    m.services.retain(|x| !is_gone(&x.id));
    m.junctions.retain(|x| !is_gone(&x.id));
    m.edges.retain(|e| !gone_edges.contains(&e.eid) && !is_gone(&e.lhs.id) && !is_gone(&e.rhs.id));
    for a in &mut m.aligns {
        a.members.retain(|x| !is_gone(x));
    }
    m.aligns.retain(|a: &Align| a.members.len() >= 2);
    Ok(())
}

fn set(m: &mut Architecture, id: ElementId, key: &str, v: &PropValue) -> Result<(), ModelError> {
    if let Some(s) = m.services.iter_mut().find(|s| s.eid == id) {
        match key {
            "label" => s.title = text_value(v)?,
            "icon" => s.icon = icon_value(v)?,
            _ => return Err(ModelError::Unsupported),
        }
        return Ok(());
    }
    if let Some(g) = m.groups.iter_mut().find(|g| g.eid == id) {
        match key {
            "label" => g.title = text_value(v)?,
            "icon" => {
                g.icon = match icon_value(v)? {
                    Some(Icon::Code(c)) => Some(c),
                    Some(Icon::Text(_)) => return Err(invalid("A group's icon must be an icon code.")),
                    None => None,
                }
            }
            _ => return Err(ModelError::Unsupported),
        }
        return Ok(());
    }
    if let Some(e) = m.edges.iter_mut().find(|e| e.eid == id) {
        match key {
            "label" => e.title = text_value(v)?,
            "from_port" => e.lhs.port = port_value(v)?,
            "to_port" => e.rhs.port = port_value(v)?,
            "from_arrow" => e.lhs.arrow = bool_value(v)?,
            "to_arrow" => e.rhs.arrow = bool_value(v)?,
            _ => return Err(ModelError::Unsupported),
        }
        return Ok(());
    }
    if m.junctions.iter().any(|j| j.eid == id) {
        return Err(ModelError::Unsupported);
    }
    Err(ModelError::UnknownElement)
}

fn connect(m: &mut Architecture, from: ElementId, to: ElementId, props: &[(String, PropValue)]) -> Result<(), ModelError> {
    let not_node = || invalid("Edges connect services and junctions; to reach a group, connect something inside it.");
    let a = node_id(m, from).ok_or_else(not_node)?;
    let b = node_id(m, to).ok_or_else(not_node)?;
    let get = |k: &str| props.iter().find(|(x, _)| x == k).map(|(_, v)| v);
    let lport = get("from_port").map(port_value).transpose()?.unwrap_or(Port::R);
    let rport = get("to_port").map(port_value).transpose()?.unwrap_or(Port::L);
    let title = get("label").map(text_value).transpose()?.flatten();
    let larrow = get("from_arrow").map(bool_value).transpose()?.unwrap_or(false);
    let rarrow = get("to_arrow").map(bool_value).transpose()?.unwrap_or(false);
    let (seq, eid) = (next_seq(m), next_eid(m));
    m.edges.push(Edge {
        eid,
        seq,
        lhs: End { id: a, port: lport, group: false, arrow: larrow },
        rhs: End { id: b, port: rport, group: false, arrow: rarrow },
        title,
        span: 0..0,
    });
    Ok(())
}

fn reconnect(m: &mut Architecture, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
    let n = node_id(m, to).ok_or_else(|| invalid("Edges connect services and junctions."))?;
    let e = m.edges.iter_mut().find(|e| e.eid == edge).ok_or(ModelError::UnknownElement)?;
    let side = match end {
        EdgeEnd::From => &mut e.lhs,
        EdgeEnd::To => &mut e.rhs,
    };
    side.id = n;
    side.group = false;
    Ok(())
}

fn reparent(m: &mut Architecture, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    let p = match parent {
        Some(p) => Some(group_id(m, p).ok_or_else(|| invalid("Only a group can contain other elements."))?),
        None => None,
    };
    for id in ids {
        if let Some(i) = m.groups.iter().position(|g| g.eid == *id) {
            if let Some(pid) = &p {
                // Not into itself or a descendant; Mermaid also needs the parent declared first.
                let mut cur = Some(pid.clone());
                while let Some(c) = cur {
                    if c == m.groups[i].id {
                        return Err(invalid("A group cannot be moved into itself."));
                    }
                    cur = m.parent_of(&c).map(str::to_owned);
                }
                let pi = m.groups.iter().position(|g| &g.id == pid).ok_or(ModelError::UnknownElement)?;
                if pi > i {
                    return Err(invalid("Mermaid needs a group's parent declared before it: move this group's line below its new parent."));
                }
            }
            m.groups[i].parent = p.clone();
        } else if let Some(s) = m.services.iter_mut().find(|s| s.eid == *id) {
            s.parent = p.clone();
        } else if let Some(j) = m.junctions.iter_mut().find(|j| j.eid == *id) {
            j.parent = p.clone();
        } else {
            return Err(ModelError::UnknownElement);
        }
    }
    // `{group}` modifiers that no longer cross two groups would be an error: drop them.
    let parents: Vec<(String, Option<String>)> = m.edges.iter().flat_map(|e| [e.lhs.id.clone(), e.rhs.id.clone()]).map(|id| {
        let p = m.parent_of(&id).map(str::to_owned);
        (id, p)
    }).collect();
    let parent_of = |id: &str| parents.iter().find(|(x, _)| x == id).and_then(|(_, p)| p.clone());
    for e in &mut m.edges {
        let (lp, rp) = (parent_of(&e.lhs.id), parent_of(&e.rhs.id));
        if lp.is_some() && lp == rp {
            e.lhs.group = false;
            e.rhs.group = false;
        }
    }
    Ok(())
}

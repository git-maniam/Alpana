//! Model mutation for ER commands (`DiagramModel::apply`). The text side of the same commands is
//! in [`super::plan`]; the engine checks that both agree (spec §10.3).
//!
//! `apply` works on a clone and replaces the model only on success, so a refused command leaves
//! it untouched. After every command [`normalize`] moves relationships out of subgraphs where
//! writing them would change which subgraph an entity belongs to when the text is read again.

use super::attr::parse_lines;
use super::model::{End, Entity, Er, Relationship, Subgraph};
use super::syntax::{is_name_char, is_quotable, write_name, Card, Dir, Op};
use alp_core::model::{EdgeEnd, ElementKind, ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;
use std::collections::HashSet;

/// Words a generated id must avoid (the lexer reads them as tokens).
pub const RESERVED: &[&str] = &[
    "class", "classDef", "style", "subgraph", "end", "direction", "to", "optionally", "one",
    "many", "only", "zero", "u", "erDiagram",
];

type Props = [(PropKey, PropValue)];

fn invalid(msg: &str) -> ModelError {
    ModelError::Invalid(msg.to_owned())
}

/// What an element id stands for.
enum Target {
    Entity(String),
    Rel(usize),
    Sub(String),
}

fn target(er: &Er, id: ElementId) -> Option<Target> {
    if let Some(e) = er.entity_by_eid(id) {
        return Some(Target::Entity(e.name.clone()));
    }
    if let Some((i, _)) = er.rel_by_eid(id) {
        return Some(Target::Rel(i));
    }
    er.subgraph_by_eid(id).map(|s| Target::Sub(s.name.clone()))
}

fn next_eid(er: &Er) -> ElementId {
    let max = er
        .entities
        .values()
        .map(|e| e.eid.0)
        .chain(er.relationships.iter().map(|r| r.eid.0))
        .chain(er.subgraphs.iter().map(|s| s.eid.0))
        .max()
        .unwrap_or(0);
    ElementId(max + 1)
}

fn taken(er: &Er, name: &str) -> bool {
    er.entities.contains_key(name) || er.subgraph(name).is_some()
}

fn fresh(er: &Er, hint: Option<&str>, prefix: &str) -> String {
    if let Some(h) = hint {
        if write_name(h).is_some() && !taken(er, h) && !RESERVED.iter().any(|r| r.eq_ignore_ascii_case(h)) {
            return h.to_owned();
        }
    }
    fresh_id(prefix, &|s| taken(er, s), RESERVED)
}

fn parent_name(er: &Er, parent: Option<ElementId>) -> Result<Option<String>, ModelError> {
    match parent {
        None => Ok(None),
        Some(p) => er
            .subgraph_by_eid(p)
            .map(|s| Some(s.name.clone()))
            .ok_or_else(|| invalid("Only a subgraph can contain elements.")),
    }
}

fn as_str(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::Str(s) => Some(s.as_str()),
        PropValue::None => Some(""),
        _ => None,
    }
}

/// Apply `cmd` to `er` (atomically).
pub fn apply(er: &mut Er, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = er.clone();
    run(&mut work, cmd)?;
    normalize(&mut work);
    *er = work;
    Ok(())
}

fn run(er: &mut Er, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement { kind, id_hint, props, parent } => {
            add(er, kind, id_hint.as_deref(), props, *parent)
        }
        ModelCommand::RemoveElements { ids, keep_children } => remove(er, ids, *keep_children),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_property(er, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => connect(er, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => reconnect(er, *edge, *end, *to),
        ModelCommand::Reparent { ids, parent } => reparent(er, ids, *parent),
        ModelCommand::SetDiagramProperty { key, value } if key == "direction" => {
            er.direction = dir_of(value)?;
            Ok(())
        }
        ModelCommand::SetDiagramProperty { .. } | ModelCommand::Reorder { .. } => {
            Err(ModelError::Unsupported)
        }
        ModelCommand::Batch(cmds) => cmds.iter().try_for_each(|c| run(er, c)),
    }
}

fn dir_of(v: &PropValue) -> Result<Option<Dir>, ModelError> {
    match v {
        PropValue::None => Ok(None),
        PropValue::Str(s) if s.is_empty() => Ok(None),
        PropValue::Str(s) => Dir::parse(s)
            .map(Some)
            .ok_or_else(|| invalid("A direction is TB, BT, RL or LR.")),
        _ => Err(invalid("A direction is TB, BT, RL or LR.")),
    }
}

// ---- add ----------------------------------------------------------------------------------

fn add(
    er: &mut Er,
    kind: &ElementKind,
    hint: Option<&str>,
    props: &Props,
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let parent = parent_name(er, parent)?;
    match kind.0.as_str() {
        "entity" => {
            let name = fresh(er, hint, "ENTITY");
            let mut e = Entity::new(&name);
            e.seq = er.bump_seq();
            e.eid = next_eid(er);
            e.parent = parent;
            er.entities.insert(name.clone(), e);
            let id = er.entities[&name].eid;
            for (k, v) in props {
                if k != "id" && k != "name" {
                    set_property(er, id, k, v)?;
                }
            }
            Ok(())
        }
        "subgraph" => {
            let name = fresh(er, hint, "GROUP");
            let mut s = Subgraph::new(&name);
            s.seq = er.bump_seq();
            s.eid = next_eid(er);
            s.parent = parent;
            let id = s.eid;
            er.subgraphs.push(s);
            for (k, v) in props {
                if k != "id" {
                    set_property(er, id, k, v)?;
                }
            }
            Ok(())
        }
        _ => Err(invalid("Create relationships by connecting two entities.")),
    }
}

// ---- properties ---------------------------------------------------------------------------

fn text_prop(v: &PropValue, what: &str) -> Result<String, ModelError> {
    let s = as_str(v).ok_or_else(|| invalid(&format!("The {what} must be text.")))?;
    let s = s.trim();
    if !s.is_empty() && !is_quotable(s) {
        return Err(invalid(&format!(
            "The {what} cannot contain quotes, `%`, `\\` or line breaks."
        )));
    }
    Ok(s.to_owned())
}

fn set_property(er: &mut Er, id: ElementId, key: &str, v: &PropValue) -> Result<(), ModelError> {
    match target(er, id).ok_or(ModelError::UnknownElement)? {
        Target::Entity(name) => set_entity(er, &name, key, v),
        Target::Rel(i) => set_rel(er, i, key, v),
        Target::Sub(name) => set_sub(er, &name, key, v),
    }
}

fn set_entity(er: &mut Er, name: &str, key: &str, v: &PropValue) -> Result<(), ModelError> {
    match key {
        "id" | "name" => {
            let to = as_str(v).ok_or_else(|| invalid("A name must be text."))?.trim().to_owned();
            rename_entity(er, name, &to)
        }
        "alias" | "label" => {
            let s = text_prop(v, "alias")?;
            let e = er.entities.get_mut(name).ok_or(ModelError::UnknownElement)?;
            e.alias = (!s.is_empty()).then_some(s);
            Ok(())
        }
        "attributes" => {
            let attrs = parse_lines(as_str(v).ok_or_else(|| invalid("Attributes must be text."))?)
                .map_err(ModelError::Invalid)?;
            er.entities.get_mut(name).ok_or(ModelError::UnknownElement)?.attrs = attrs;
            Ok(())
        }
        "classes" => {
            let s = as_str(v).ok_or_else(|| invalid("Classes must be text."))?;
            let mut classes: Vec<String> = Vec::new();
            for c in s.split([' ', ',']).filter(|c| !c.is_empty()) {
                if !c.chars().all(is_name_char) {
                    return Err(invalid("A class name is letters, digits, `_`, `-`, `*` or `.`."));
                }
                if !classes.iter().any(|x| x == c) {
                    classes.push(c.to_owned());
                }
            }
            er.entities.get_mut(name).ok_or(ModelError::UnknownElement)?.classes = classes;
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn rename_entity(er: &mut Er, from: &str, to: &str) -> Result<(), ModelError> {
    if from == to {
        return Ok(());
    }
    if write_name(to).is_none() {
        return Err(invalid("This name cannot be written: it is empty or has quotes, `%` or `\\`."));
    }
    if taken(er, to) {
        return Err(invalid("An entity or subgraph with this name exists."));
    }
    let old = std::mem::take(&mut er.entities);
    er.entities = old
        .into_iter()
        .map(|(k, mut e)| {
            if k == from {
                e.name = to.to_owned();
                (to.to_owned(), e)
            } else {
                (k, e)
            }
        })
        .collect();
    for r in &mut er.relationships {
        for end in [&mut r.from, &mut r.to] {
            if !end.sub && end.name == from {
                end.name = to.to_owned();
            }
        }
    }
    rename_style_targets(er, from, to);
    Ok(())
}

fn rename_style_targets(er: &mut Er, from: &str, to: &str) {
    for c in &mut er.class_assigns {
        for t in &mut c.targets {
            if t.0 == from {
                t.0 = to.to_owned();
            }
        }
    }
    for s in &mut er.styles {
        if s.target.0 == from {
            s.target.0 = to.to_owned();
        }
    }
}

fn set_rel(er: &mut Er, i: usize, key: &str, v: &PropValue) -> Result<(), ModelError> {
    let r = &mut er.relationships[i];
    match key {
        "label" => {
            let s = as_str(v).ok_or_else(|| invalid("A label must be text."))?;
            r.label = s.replace("\r\n", "\n").replace('\n', "<br/>").replace('"', "");
        }
        "left_card" | "right_card" => {
            let c = as_str(v)
                .and_then(Card::from_key)
                .ok_or_else(|| invalid("Not a cardinality."))?;
            let slot = if key == "left_card" { &mut r.op.left } else { &mut r.op.right };
            if *slot != c {
                *slot = c;
                r.op.words = None;
            }
        }
        "identifying" => {
            let PropValue::Bool(b) = v else {
                return Err(invalid("`identifying` is on or off."));
            };
            if r.op.identifying != *b {
                r.op.identifying = *b;
                r.op.words = None;
            }
        }
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

fn set_sub(er: &mut Er, name: &str, key: &str, v: &PropValue) -> Result<(), ModelError> {
    match key {
        "id" => {
            let to = as_str(v).ok_or_else(|| invalid("An id must be text."))?.trim().to_owned();
            rename_sub(er, name, &to)
        }
        "title" | "label" => {
            let s = text_prop(v, "title")?;
            let sg = er.subgraphs.iter_mut().find(|s| s.name == name).ok_or(ModelError::UnknownElement)?;
            sg.title = (!s.is_empty()).then_some(s);
            Ok(())
        }
        "direction" => {
            let d = dir_of(v)?;
            let sg = er.subgraphs.iter_mut().find(|s| s.name == name).ok_or(ModelError::UnknownElement)?;
            sg.direction = d;
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

fn rename_sub(er: &mut Er, from: &str, to: &str) -> Result<(), ModelError> {
    if from == to {
        return Ok(());
    }
    if write_name(to).is_none() {
        return Err(invalid("This id cannot be written: it is empty or has quotes, `%` or `\\`."));
    }
    if taken(er, to) {
        return Err(invalid("An entity or subgraph with this id exists."));
    }
    let rename = |p: &mut Option<String>| {
        if p.as_deref() == Some(from) {
            *p = Some(to.to_owned());
        }
    };
    for s in &mut er.subgraphs {
        if s.name == from {
            s.name = to.to_owned();
        }
        rename(&mut s.parent);
    }
    for e in er.entities.values_mut() {
        rename(&mut e.parent);
    }
    for r in &mut er.relationships {
        rename(&mut r.scope);
        for end in [&mut r.from, &mut r.to] {
            if end.sub && end.name == from {
                end.name = to.to_owned();
            }
        }
    }
    for p in &mut er.passthrough {
        rename(&mut p.scope);
    }
    for d in &mut er.dirs {
        rename(&mut d.scope);
    }
    rename_style_targets(er, from, to);
    Ok(())
}

// ---- connections --------------------------------------------------------------------------

fn end_of(er: &Er, id: ElementId) -> Result<End, ModelError> {
    match target(er, id).ok_or(ModelError::UnknownElement)? {
        Target::Entity(name) => Ok(End { name, sub: false }),
        Target::Sub(name) => Ok(End { name, sub: true }),
        Target::Rel(_) => Err(invalid("A relationship connects entities or subgraphs.")),
    }
}

fn connect(er: &mut Er, from: ElementId, to: ElementId, props: &Props) -> Result<(), ModelError> {
    let (a, b) = (end_of(er, from)?, end_of(er, to)?);
    let mut op = Op::new(Card::ExactlyOne, Card::ZeroOrMore, true);
    let mut label = String::new();
    for (k, v) in props {
        match (k.as_str(), v) {
            ("left_card", PropValue::Str(s)) => op.left = Card::from_key(s).ok_or_else(|| invalid("Not a cardinality."))?,
            ("right_card", PropValue::Str(s)) => op.right = Card::from_key(s).ok_or_else(|| invalid("Not a cardinality."))?,
            ("identifying", PropValue::Bool(b)) => op.identifying = *b,
            ("label", PropValue::Str(s)) => label = s.replace('\n', "<br/>").replace('"', ""),
            _ => {}
        }
    }
    let seq = er.bump_seq();
    let eid = next_eid(er);
    er.relationships.push(Relationship {
        eid,
        seq,
        from: a,
        to: b,
        op,
        label,
        scope: None,
        spans: Default::default(),
    });
    Ok(())
}

fn reconnect(er: &mut Er, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
    let new = end_of(er, to)?;
    let Some(Target::Rel(i)) = target(er, edge) else {
        return Err(ModelError::UnknownElement);
    };
    let r = &mut er.relationships[i];
    match end {
        EdgeEnd::From => r.from = new,
        EdgeEnd::To => r.to = new,
    }
    Ok(())
}

// ---- structure ----------------------------------------------------------------------------

fn reparent(er: &mut Er, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    let p = parent_name(er, parent)?;
    for id in ids {
        match target(er, *id).ok_or(ModelError::UnknownElement)? {
            Target::Entity(name) => {
                if let Some(e) = er.entities.get_mut(&name) {
                    e.parent.clone_from(&p);
                }
                // Mentions in other subgraphs would make the entity belong there.
                for r in &mut er.relationships {
                    let touches = [&r.from, &r.to].iter().any(|e| !e.sub && e.name == name);
                    if touches && r.scope.is_some() && r.scope != p {
                        r.scope = None;
                    }
                }
            }
            Target::Sub(name) => {
                if let Some(pn) = &p {
                    if er.is_within(pn, &name) {
                        return Err(invalid("A subgraph cannot go inside itself."));
                    }
                }
                if let Some(s) = er.subgraphs.iter_mut().find(|s| s.name == name) {
                    s.parent.clone_from(&p);
                }
            }
            Target::Rel(i) => er.relationships[i].scope.clone_from(&p),
        }
    }
    Ok(())
}

fn remove(er: &mut Er, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
    let mut gone_entities: HashSet<String> = HashSet::new();
    let mut gone_subs: HashSet<String> = HashSet::new();
    let mut gone_rels: HashSet<usize> = HashSet::new();
    for id in ids {
        match target(er, *id).ok_or(ModelError::UnknownElement)? {
            Target::Entity(n) => {
                gone_entities.insert(n);
            }
            Target::Sub(n) => {
                gone_subs.insert(n);
            }
            Target::Rel(i) => {
                gone_rels.insert(i);
            }
        }
    }
    // Everything inside a removed subgraph goes too, unless its contents are kept.
    let mut moved_up: Vec<(String, Option<String>)> = Vec::new();
    for sg in &gone_subs.clone() {
        let up = er.subgraph(sg).and_then(|s| s.parent.clone());
        moved_up.push((sg.clone(), up));
    }
    if !keep_children {
        let mut grew = true;
        while grew {
            grew = false;
            for s in &er.subgraphs {
                if s.parent.as_ref().is_some_and(|p| gone_subs.contains(p)) && gone_subs.insert(s.name.clone()) {
                    grew = true;
                }
            }
        }
        for e in er.entities.values() {
            if e.parent.as_ref().is_some_and(|p| gone_subs.contains(p)) {
                gone_entities.insert(e.name.clone());
            }
        }
        for (i, r) in er.relationships.iter().enumerate() {
            if r.scope.as_ref().is_some_and(|p| gone_subs.contains(p)) {
                gone_rels.insert(i);
            }
        }
    }
    for (i, r) in er.relationships.iter().enumerate() {
        let hit = |e: &End| if e.sub { gone_subs.contains(&e.name) } else { gone_entities.contains(&e.name) };
        if hit(&r.from) || hit(&r.to) {
            gone_rels.insert(i);
        }
    }
    if keep_children {
        let up_of = |p: &Option<String>| {
            p.as_ref()
                .and_then(|n| moved_up.iter().find(|(g, _)| g == n))
                .map(|(_, up)| up.clone())
        };
        for s in &mut er.subgraphs {
            if let Some(up) = up_of(&s.parent) {
                s.parent = up;
            }
        }
        for e in er.entities.values_mut() {
            if let Some(up) = up_of(&e.parent) {
                e.parent = up;
            }
        }
        for r in &mut er.relationships {
            if let Some(up) = up_of(&r.scope) {
                r.scope = up;
            }
        }
        for p in &mut er.passthrough {
            if let Some(up) = up_of(&p.scope) {
                p.scope = up;
            }
        }
    }
    let rels = std::mem::take(&mut er.relationships);
    er.relationships = rels
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !gone_rels.contains(i))
        .map(|(_, r)| r)
        .collect();
    er.entities.retain(|k, _| !gone_entities.contains(k));
    er.subgraphs.retain(|s| !gone_subs.contains(&s.name));
    er.dirs.retain(|d| d.scope.as_ref().is_none_or(|s| !gone_subs.contains(s)));
    er.passthrough.retain(|p| p.scope.as_ref().is_none_or(|s| !gone_subs.contains(s)));
    let removed = |n: &str| gone_entities.contains(n) || gone_subs.contains(n);
    for c in &mut er.class_assigns {
        c.targets.retain(|t| !removed(&t.0));
    }
    er.class_assigns.retain(|c| !c.targets.is_empty());
    er.styles.retain(|s| !removed(&s.target.0));
    Ok(())
}

/// The subgraph ids in the order they end in the canonical text: children before their parent,
/// siblings in model order.
fn completion_order(er: &Er) -> Vec<String> {
    fn walk(er: &Er, scope: Option<&str>, out: &mut Vec<String>, depth: usize) {
        if depth > 2000 {
            return;
        }
        for s in er.subgraphs.iter().filter(|s| s.parent.as_deref() == scope) {
            walk(er, Some(&s.name), out, depth + 1);
            out.push(s.name.clone());
        }
    }
    let mut out = Vec::new();
    walk(er, None, &mut out, 0);
    out
}

/// Move relationships to the top level where being written inside their subgraph would change
/// how the text reads back: an entity end that belongs to a subgraph ending later (or to none),
/// or a subgraph end that is not complete yet.
pub(super) fn normalize(er: &mut Er) {
    let order = completion_order(er);
    let post = |n: &str| order.iter().position(|o| o == n);
    let entity_parent: Vec<(String, Option<String>)> =
        er.entities.values().map(|e| (e.name.clone(), e.parent.clone())).collect();
    let mut moves = Vec::new();
    for (i, r) in er.relationships.iter().enumerate() {
        let Some(scope) = r.scope.as_deref() else { continue };
        let Some(s_post) = post(scope) else {
            moves.push(i);
            continue;
        };
        let bad = [&r.from, &r.to].iter().any(|end| {
            if end.sub {
                let inside = er.is_within(scope, &end.name);
                inside || post(&end.name).is_none_or(|p| p > s_post)
            } else {
                match entity_parent.iter().find(|(n, _)| *n == end.name).map(|(_, p)| p) {
                    Some(Some(p)) => post(p).is_none_or(|p| p > s_post),
                    _ => true,
                }
            }
        });
        if bad {
            moves.push(i);
        }
    }
    for i in moves {
        er.relationships[i].scope = None;
    }
}

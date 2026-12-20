//! `DiagramModel::apply` for Block: every command the palette, the inspector and the placement
//! hook can produce. The structure stays valid but the source spans do not follow (the planner
//! works on a freshly parsed model). Each command is atomic: it runs on a copy.

use super::model::{Block, Edge, Item, Kind, Scope};
use super::syntax::{block_shape, is_id_char, parse_dirs, ArrowDir, Cols, Head, Line, RESERVED};
use alp_core::model::{ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;
use std::collections::HashSet;

type Res<T> = Result<T, ModelError>;

fn invalid<T>(msg: &str) -> Res<T> {
    Err(ModelError::Invalid(msg.to_owned()))
}

/// Largest column span the model accepts.
pub const MAX_SPAN: i64 = 1000;

/// A label that Mermaid's quoted string can hold: `"` becomes `'`, a line break `<br/>`.
pub fn sanitize_label(s: &str) -> String {
    s.replace('"', "'")
        .replace("\r\n", "<br/>")
        .replace(['\n', '\r'], "<br/>")
}

/// True when `id` can be written as a block id and is not a keyword.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().all(is_id_char)
        && !id.starts_with("%%")
        && !RESERVED.iter().any(|r| r.eq_ignore_ascii_case(id))
}

/// Apply `cmd` to `b`; on error `b` is unchanged.
pub fn apply(b: &mut Block, cmd: &ModelCommand) -> Res<()> {
    let mut c = b.clone();
    run(&mut c, cmd)?;
    c.reindex();
    *b = c;
    Ok(())
}

fn fresh_eid(b: &Block) -> ElementId {
    let m = b
        .items
        .keys()
        .copied()
        .chain(b.edges.iter().map(|e| e.eid))
        .map(|e| e.0)
        .max()
        .unwrap_or(0);
    ElementId(m + 1)
}

fn run(b: &mut Block, cmd: &ModelCommand) -> Res<()> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => add(b, kind, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, keep_children } => remove(b, ids, *keep_children),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_property(b, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => connect(b, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => {
            check_ref(b, *to)?;
            let e = b
                .edges
                .iter_mut()
                .find(|e| e.eid == *edge)
                .ok_or(ModelError::UnknownElement)?;
            match end {
                alp_core::model::EdgeEnd::From => e.from = *to,
                alp_core::model::EdgeEnd::To => e.to = *to,
            }
            Ok(())
        }
        ModelCommand::Reparent { ids, parent } => {
            for id in ids {
                reparent(b, *id, *parent)?;
            }
            Ok(())
        }
        ModelCommand::SetDiagramProperty { key, value } => match key.as_str() {
            "columns" => {
                b.root.columns = parse_cols(value)?;
                Ok(())
            }
            _ => invalid("unknown diagram property"),
        },
        ModelCommand::Reorder { id, before } => reorder(b, *id, *before),
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                run(b, c)?;
            }
            Ok(())
        }
    }
}

fn parse_cols(v: &PropValue) -> Res<Option<Cols>> {
    match v {
        PropValue::None => Ok(None),
        PropValue::Str(s) if s == "auto" => Ok(Some(Cols::Auto)),
        PropValue::Int(n) if (1..=MAX_SPAN).contains(n) => Ok(Some(Cols::N(*n as u32))),
        _ => invalid("columns is a whole number from 1, or auto"),
    }
}

fn check_ref(b: &Block, id: ElementId) -> Res<()> {
    match b.items.get(&id) {
        Some(it) if it.id.is_some() => Ok(()),
        Some(_) => invalid("this element has no id; give it one first"),
        None => Err(ModelError::UnknownElement),
    }
}

// ---- add ---------------------------------------------------------------------------------

fn free_id(b: &Block, hint: Option<&str>, prefix: &str) -> String {
    if let Some(h) = hint.filter(|h| valid_id(h) && !b.by_id.contains_key(*h)) {
        return h.to_owned();
    }
    fresh_id(prefix, &|c| b.by_id.contains_key(c), RESERVED)
}

fn insert_item(b: &mut Block, mut it: Item, parent: Option<ElementId>) -> ElementId {
    let eid = fresh_eid(b);
    it.eid = eid;
    it.seq = b.bump_seq();
    it.parent = parent;
    if let Some(id) = &it.id {
        b.by_id.insert(id.clone(), eid);
    }
    b.items.insert(eid, it);
    if let Some(s) = b.scope_mut(parent) {
        s.children.push(eid);
    }
    eid
}

fn add(
    b: &mut Block,
    kind: &ElementKind,
    hint: Option<&str>,
    props: &[(String, PropValue)],
    parent: Option<ElementId>,
) -> Res<()> {
    if b.scope_of(parent).is_none() {
        return invalid("a block can only be added to the top level or to a composite block");
    }
    let (k, prefix) = match kind.0.as_str() {
        "block" | "node" => (Kind::Node, "b"),
        "arrow" => (Kind::Arrow, "arrow"),
        "space" => (Kind::Space, ""),
        "composite" => (Kind::Composite, "blk"),
        _ => return Err(ModelError::Unsupported),
    };
    let mut it = Item::new(k);
    if k != Kind::Space {
        it.id = Some(free_id(b, hint, prefix));
    }
    if k == Kind::Arrow {
        it.dirs = vec![ArrowDir::Right];
        // mmdc rejects an empty arrow label, so a blank one is a single space.
        it.label = Some(" ".to_owned());
    }
    let eid = insert_item(b, it, parent);
    for (key, v) in props {
        if key == "id" {
            continue;
        }
        if key == "before" {
            // Where among its siblings the new item goes (default: the end).
            if let (PropValue::Int(t), Some(s)) = (v, b.scope_mut(parent)) {
                let t = ElementId(u64::try_from(*t).unwrap_or(0));
                if let Some(at) = s.children.iter().position(|c| *c == t) {
                    s.children.retain(|c| *c != eid);
                    s.children.insert(at.min(s.children.len()), eid);
                }
            }
            continue;
        }
        set_item_prop(b, eid, key, v)?;
    }
    if k == Kind::Composite {
        // Mermaid rejects an empty `block … end`, so a new composite starts with one block.
        let id = free_id(b, None, "b");
        let mut child = Item::new(Kind::Node);
        child.id = Some(id);
        insert_item(b, child, Some(eid));
    }
    Ok(())
}

// ---- remove ------------------------------------------------------------------------------

fn remove(b: &mut Block, ids: &[ElementId], keep_children: bool) -> Res<()> {
    let mut gone: HashSet<ElementId> = HashSet::new();
    let mut gone_edges: HashSet<ElementId> = HashSet::new();
    for id in ids {
        if b.items.contains_key(id) {
            gone.insert(*id);
        } else if b.edges.iter().any(|e| e.eid == *id) {
            gone_edges.insert(*id);
        } else {
            return Err(ModelError::UnknownElement);
        }
    }
    let mut promoted: Vec<(ElementId, ElementId)> = Vec::new();
    for id in gone.clone() {
        let Some(it) = b.items.get(&id) else { continue };
        if it.kind == Kind::Composite {
            if keep_children {
                for c in &it.scope.children {
                    if !gone.contains(c) {
                        promoted.push((id, *c));
                    }
                }
            } else {
                gone.extend(b.descendants(id));
            }
        }
    }
    // Promote survivors into the composite's parent, at the composite's position.
    for (comp, child) in promoted {
        let parent = b.items.get(&comp).and_then(|i| i.parent);
        if let Some(s) = b.scope_mut(parent) {
            let at = s.children.iter().position(|c| *c == comp).unwrap_or(s.children.len());
            s.children.insert(at, child);
        }
        if let Some(c) = b.items.get_mut(&child) {
            c.parent = parent;
        }
    }
    let had_children: HashSet<ElementId> = b
        .items
        .values()
        .filter(|i| i.kind == Kind::Composite && !i.scope.children.is_empty())
        .map(|i| i.eid)
        .collect();
    for s in std::iter::once(&mut b.root).chain(b.items.values_mut().map(|i| &mut i.scope)) {
        s.children.retain(|c| !gone.contains(c));
    }
    b.edges
        .retain(|e| !gone_edges.contains(&e.eid) && !gone.contains(&e.from) && !gone.contains(&e.to));
    b.items.retain(|k, _| !gone.contains(k));
    for id in had_children {
        if b.items.get(&id).is_some_and(|i| i.scope.children.is_empty()) {
            return invalid("a composite block needs at least one block inside");
        }
    }
    Ok(())
}

// ---- properties --------------------------------------------------------------------------

fn set_property(b: &mut Block, id: ElementId, key: &str, v: &PropValue) -> Res<()> {
    if b.items.contains_key(&id) {
        return set_item_prop(b, id, key, v);
    }
    let e = b
        .edges
        .iter_mut()
        .find(|e| e.eid == id)
        .ok_or(ModelError::UnknownElement)?;
    match (key, v) {
        ("label", PropValue::None) => e.label = None,
        ("label", PropValue::Str(s)) => {
            e.label = (!s.is_empty()).then(|| sanitize_label(s));
        }
        ("line", PropValue::Str(s)) => {
            e.style.line = Line::from_key(s).ok_or_else(|| ModelError::Invalid(format!("`{s}` is not a line style here")))?;
        }
        ("start_marker", PropValue::Str(s)) => match Head::from_key(s) {
            Some(Head::None) => e.style.start_arrow = false,
            Some(Head::Arrow) => e.style.start_arrow = true,
            _ => return invalid("a link can only start with an arrow or nothing"),
        },
        ("end_marker", PropValue::Str(s)) => {
            e.style.end = Head::from_key(s).ok_or_else(|| ModelError::Invalid(format!("`{s}` is not a link end")))?;
        }
        _ => return invalid("unknown link property"),
    }
    Ok(())
}

fn set_item_prop(b: &mut Block, id: ElementId, key: &str, v: &PropValue) -> Res<()> {
    let kind = b.items.get(&id).ok_or(ModelError::UnknownElement)?.kind;
    match (key, v) {
        ("id", PropValue::Str(s)) => rename(b, id, s),
        ("label", _) if matches!(kind, Kind::Node | Kind::Arrow) => {
            let text = match v {
                PropValue::Str(s) => sanitize_label(s),
                PropValue::None => String::new(),
                _ => return invalid("a label is text"),
            };
            let it = b.items.get_mut(&id).ok_or(ModelError::UnknownElement)?;
            it.label = match kind {
                // mmdc rejects `""`, so a blank label is a single space. A block with no label
                // at all shows its id, so clearing must keep an explicit blank one.
                _ if text.trim().is_empty() => Some(" ".to_owned()),
                _ => Some(text),
            };
            Ok(())
        }
        ("shape", _) if kind == Kind::Node => {
            let it = b.items.get_mut(&id).ok_or(ModelError::UnknownElement)?;
            let new = match v {
                PropValue::None => "rect",
                PropValue::Str(s) => block_shape(s).ok_or_else(|| ModelError::Invalid(format!("`{s}` is not a block shape")))?,
                _ => return invalid("a shape is a name"),
            };
            if new != it.shape {
                it.bracketed = new == "rect";
                it.shape = new.to_owned();
            }
            Ok(())
        }
        ("span", _) if kind != Kind::Composite || b.items.get(&id).is_some_and(|i| i.id.is_some()) => {
            let n = match v {
                PropValue::None => None,
                PropValue::Int(n) if (0..=MAX_SPAN).contains(n) => (*n >= 2).then_some(*n as u32),
                _ => return invalid("a span is a whole number from 1"),
            };
            if let Some(it) = b.items.get_mut(&id) {
                it.span = n;
            }
            Ok(())
        }
        ("columns", _) if kind == Kind::Composite => {
            let c = parse_cols(v)?;
            if let Some(it) = b.items.get_mut(&id) {
                it.scope.columns = c;
            }
            Ok(())
        }
        ("direction", PropValue::Str(s)) if kind == Kind::Arrow => {
            let d = parse_dirs(s).ok_or_else(|| ModelError::Invalid("directions are right, left, up, down, x and y".to_owned()))?;
            if let Some(it) = b.items.get_mut(&id) {
                it.dirs = d;
            }
            Ok(())
        }
        _ => invalid("this property does not apply here"),
    }
}

fn rename(b: &mut Block, id: ElementId, new: &str) -> Res<()> {
    if !valid_id(new) {
        return invalid("this is not a valid block id");
    }
    let old = b.items.get(&id).and_then(|i| i.id.clone());
    let Some(old) = old else {
        // An anonymous composite gets its first id.
        if b.by_id.contains_key(new) {
            return invalid("another block already has this id");
        }
        if let Some(it) = b.items.get_mut(&id) {
            it.id = Some(new.to_owned());
        }
        return Ok(());
    };
    if old == new {
        return Ok(());
    }
    if b.by_id.contains_key(new) {
        return invalid("another block already has this id");
    }
    if let Some(it) = b.items.get_mut(&id) {
        it.id = Some(new.to_owned());
    }
    for c in &mut b.class_assigns {
        for t in &mut c.targets {
            if t.0 == old {
                t.0 = new.to_owned();
            }
        }
    }
    for s in &mut b.styles {
        for t in &mut s.targets {
            if t.0 == old {
                t.0 = new.to_owned();
            }
        }
    }
    Ok(())
}

// ---- structure ---------------------------------------------------------------------------

fn connect(b: &mut Block, from: ElementId, to: ElementId, props: &[(String, PropValue)]) -> Res<()> {
    check_ref(b, from)?;
    check_ref(b, to)?;
    let eid = fresh_eid(b);
    let seq = b.bump_seq();
    b.edges.push(Edge {
        eid,
        seq,
        from,
        to,
        style: Default::default(),
        label: None,
        left: (from, 0),
        right: (to, 0),
        chained: false,
        op: 0..0,
        label_span: None,
    });
    for (k, v) in props {
        set_property(b, eid, k, v)?;
    }
    Ok(())
}

fn detach(b: &mut Block, id: ElementId) -> Res<()> {
    let parent = b.items.get(&id).ok_or(ModelError::UnknownElement)?.parent;
    if let Some(s) = b.scope_mut(parent) {
        s.children.retain(|c| *c != id);
        if parent.is_some() && s.children.is_empty() {
            return invalid("a composite block needs at least one block inside");
        }
    }
    Ok(())
}

fn reparent(b: &mut Block, id: ElementId, parent: Option<ElementId>) -> Res<()> {
    if b.scope_of(parent).is_none() {
        return invalid("a block can only be moved into a composite block");
    }
    if parent.is_some_and(|p| b.is_within(p, id)) {
        return invalid("a block cannot be moved into itself");
    }
    if b.items.get(&id).ok_or(ModelError::UnknownElement)?.parent == parent {
        return Ok(());
    }
    detach(b, id)?;
    if let Some(it) = b.items.get_mut(&id) {
        it.parent = parent;
    }
    if let Some(s) = b.scope_mut(parent) {
        s.children.push(id);
    }
    Ok(())
}

fn reorder(b: &mut Block, id: ElementId, before: Option<ElementId>) -> Res<()> {
    let parent = b.items.get(&id).ok_or(ModelError::UnknownElement)?.parent;
    if let Some(t) = before {
        if t == id {
            return Ok(());
        }
        if b.items.get(&t).ok_or(ModelError::UnknownElement)?.parent != parent {
            return invalid("the target is in another container");
        }
    }
    let s: &mut Scope = b.scope_mut(parent).ok_or(ModelError::UnknownElement)?;
    s.children.retain(|c| *c != id);
    let at = before
        .and_then(|t| s.children.iter().position(|c| *c == t))
        .unwrap_or(s.children.len());
    s.children.insert(at, id);
    Ok(())
}

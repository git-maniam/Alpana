//! Model mutation for flowchart commands (`DiagramModel::apply`). The text side of the same
//! commands is in [`super::plan`]; the engine checks that both agree (spec §10.3).

use super::model::{
    Direction, Edge, EdgeSpans, Flowchart, Label, LineStyle, LinkTarget, Marker, MetaValue, Node,
    NodeSpans, Subgraph, SubgraphSpans,
};
use super::shapes;
use alp_core::ElementId;
use alp_core::model::{EdgeEnd, ModelCommand, ModelError, PropValue};
use indexmap::IndexMap;

/// Words that must not be used as generated or renamed ids.
const RESERVED: &[&str] = &[
    "end", "graph", "flowchart", "flowchart-elk", "subgraph", "style", "class", "classDef", "click",
    "linkStyle", "direction", "default", "call", "href", "interpolate",
];

/// True when `id` can be used as a node or subgraph id.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !RESERVED.contains(&id)
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '$' | '#' | '*' | '+' | '!' | '?'))
        && !id.starts_with(['-', '.'])
}

/// A free id: `hint` when valid and unused, else `A`, `B`, … `Z`, `A1`, `B1`, …
pub fn fresh_id(f: &Flowchart, hint: Option<&str>) -> String {
    let taken = |s: &str| f.nodes.contains_key(s) || f.is_subgraph(s) || f.edges.iter().any(|e| e.name.as_deref() == Some(s));
    if let Some(h) = hint {
        if valid_id(h) && !taken(h) {
            return h.to_string();
        }
    }
    for round in 0u32.. {
        for c in b'A'..=b'Z' {
            let id = if round == 0 {
                (c as char).to_string()
            } else {
                format!("{}{round}", c as char)
            };
            if valid_id(&id) && !taken(&id) {
                return id;
            }
        }
    }
    unreachable!("the id space is unbounded")
}

fn next_eid(f: &Flowchart) -> ElementId {
    let max = f
        .nodes
        .values()
        .map(|n| n.eid.0)
        .chain(f.edges.iter().map(|e| e.eid.0))
        .chain(f.subgraphs.iter().map(|s| s.eid.0))
        .max()
        .unwrap_or(0);
    ElementId(max + 1)
}

/// Apply `cmd` to the model.
pub fn apply(f: &mut Flowchart, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::Batch(cmds) => {
            let backup = f.clone();
            for c in cmds {
                if let Err(e) = apply(f, c) {
                    *f = backup;
                    return Err(e);
                }
            }
            Ok(())
        }
        ModelCommand::AddElement { kind, id_hint, props, parent } => {
            add_element(f, &kind.0, id_hint.as_deref(), props, *parent)
        }
        ModelCommand::RemoveElements { ids, keep_children } => remove(f, ids, *keep_children),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_property(f, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => connect(f, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => reconnect(f, *edge, *end, *to),
        ModelCommand::Reparent { ids, parent } => reparent(f, ids, *parent),
        ModelCommand::SetDiagramProperty { key, value } => set_diagram(f, key, value),
        // Implemented with subgraph blocks in M4 (U-G).
        ModelCommand::Reorder { .. } => Err(ModelError::Unsupported),
    }
}

fn name_of(f: &Flowchart, id: ElementId) -> Option<String> {
    f.node_by_eid(id)
        .map(|n| n.name.clone())
        .or_else(|| f.subgraph_by_eid(id).map(|s| s.name.clone()))
}

fn container_name(f: &Flowchart, parent: Option<ElementId>) -> Result<Option<String>, ModelError> {
    match parent {
        None => Ok(None),
        Some(p) => f
            .subgraph_by_eid(p)
            .map(|s| Some(s.name.clone()))
            .ok_or(ModelError::UnknownElement),
    }
}

fn marker_of(v: &PropValue) -> Result<Marker, ModelError> {
    v.as_str()
        .and_then(Marker::parse)
        .ok_or_else(|| ModelError::Invalid("unknown marker".into()))
}

fn meta_value(v: &PropValue) -> Option<MetaValue> {
    match v {
        PropValue::None => None,
        PropValue::Str(s) => Some(MetaValue::quoted(s.clone())),
        PropValue::Bool(b) => Some(MetaValue::bare(b.to_string())),
        PropValue::Int(i) => Some(MetaValue::bare(i.to_string())),
        PropValue::Num(n) => Some(MetaValue::bare(n.to_string())),
    }
}

/// Meta values are written bare when they are simple words, quoted otherwise.
fn meta_for(key: &str, v: &PropValue) -> Option<MetaValue> {
    let mut m = meta_value(v)?;
    if let PropValue::Str(s) = v {
        let quote = matches!(key, "icon" | "img" | "label")
            || s.is_empty()
            || s.chars().any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        m.quoted = quote;
    }
    Some(m)
}

fn label_from(text: &str, markdown: bool) -> Label {
    if markdown {
        Label::markdown(text)
    } else {
        Label::plain(text)
    }
}

fn add_element(
    f: &mut Flowchart,
    kind: &str,
    hint: Option<&str>,
    props: &[(String, PropValue)],
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let parent = container_name(f, parent)?;
    let seq = f.bump_seq();
    let eid = next_eid(f);
    let name = fresh_id(f, hint);
    match kind {
        "node" => {
            let mut node = Node {
                eid,
                seq,
                name: name.clone(),
                label: None,
                shape: shapes::DEFAULT_SHAPE.to_string(),
                meta: IndexMap::new(),
                classes: Vec::new(),
                parent,
                spans: NodeSpans::default(),
            };
            let mut markdown = false;
            let mut text: Option<String> = None;
            for (k, v) in props {
                match (k.as_str(), v) {
                    ("label", PropValue::Str(s)) => text = Some(s.clone()),
                    ("markdown", PropValue::Bool(b)) => markdown = *b,
                    ("shape", PropValue::Str(s)) => {
                        node.shape = shapes::canonical_key(s).unwrap_or(s.as_str()).to_string();
                    }
                    (_, PropValue::None) => {}
                    (k, v) => {
                        if let Some(m) = meta_for(k, v) {
                            node.meta.insert(k.to_string(), m);
                        }
                    }
                }
            }
            node.label = text.map(|t| label_from(&t, markdown));
            f.nodes.insert(name, node);
        }
        "subgraph" => {
            let mut title = Label::plain(name.clone());
            let mut markdown = false;
            let mut text = None;
            for (k, v) in props {
                match (k.as_str(), v) {
                    ("title" | "label", PropValue::Str(s)) => text = Some(s.clone()),
                    ("markdown", PropValue::Bool(b)) => markdown = *b,
                    _ => {}
                }
            }
            if let Some(t) = text {
                title = label_from(&t, markdown);
            }
            f.subgraphs.push(Subgraph {
                eid,
                seq,
                name,
                explicit_id: true,
                title,
                direction: None,
                parent,
                meta: IndexMap::new(),
                classes: Vec::new(),
                spans: SubgraphSpans::default(),
            });
        }
        _ => return Err(ModelError::Invalid(format!("unknown element kind `{kind}`"))),
    }
    Ok(())
}

/// Every subgraph id that is `root` or nested inside it.
fn subtree(f: &Flowchart, root: &str) -> Vec<String> {
    let mut out = vec![root.to_string()];
    let mut i = 0;
    while i < out.len() && out.len() <= f.subgraphs.len() + 1 {
        let cur = out[i].clone();
        for s in &f.subgraphs {
            if s.parent.as_deref() == Some(cur.as_str()) && !out.contains(&s.name) {
                out.push(s.name.clone());
            }
        }
        i += 1;
    }
    out
}

fn remove(f: &mut Flowchart, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
    let mut gone_nodes: Vec<String> = Vec::new();
    let mut gone_subs: Vec<String> = Vec::new();
    let mut gone_edges: Vec<ElementId> = Vec::new();
    for &id in ids {
        if let Some(n) = f.node_by_eid(id) {
            gone_nodes.push(n.name.clone());
        } else if let Some(s) = f.subgraph_by_eid(id) {
            if keep_children {
                gone_subs.push(s.name.clone());
            } else {
                for name in subtree(f, &s.name) {
                    for n in f.nodes.values().filter(|n| n.parent.as_deref() == Some(name.as_str())) {
                        gone_nodes.push(n.name.clone());
                    }
                    gone_subs.push(name);
                }
            }
        } else if f.edge_by_eid(id).is_some() {
            gone_edges.push(id);
        } else {
            return Err(ModelError::UnknownElement);
        }
    }
    if keep_children {
        for name in &gone_subs {
            let up = f.subgraph(name).and_then(|s| s.parent.clone());
            for n in f.nodes.values_mut().filter(|n| n.parent.as_deref() == Some(name.as_str())) {
                n.parent = up.clone();
            }
            for s in f.subgraphs.iter_mut().filter(|s| s.parent.as_deref() == Some(name.as_str())) {
                s.parent = up.clone();
            }
            for e in f.edges.iter_mut().filter(|e| e.scope.as_deref() == Some(name.as_str())) {
                e.scope = up.clone();
            }
        }
    }
    let ends_gone = |e: &Edge| {
        gone_nodes.iter().chain(gone_subs.iter()).any(|g| *g == e.from || *g == e.to)
            || (!keep_children && e.scope.as_ref().is_some_and(|s| gone_subs.contains(s)))
    };
    // linkStyle indices follow the surviving edges.
    let mut new_index: Vec<Option<usize>> = Vec::with_capacity(f.edges.len());
    let mut next = 0usize;
    for e in &f.edges {
        if gone_edges.contains(&e.eid) || ends_gone(e) {
            new_index.push(None);
        } else {
            new_index.push(Some(next));
            next += 1;
        }
    }
    let removed_edge_names: Vec<String> = f
        .edges
        .iter()
        .zip(&new_index)
        .filter(|(_, ix)| ix.is_none())
        .filter_map(|(e, _)| e.name.clone())
        .collect();
    let mut keep = new_index.iter();
    f.edges.retain(|_| keep.next().is_some_and(Option::is_some));
    for ls in &mut f.link_styles {
        if let LinkTarget::Indices(ix) = &mut ls.target {
            *ix = ix.iter().filter_map(|&i| new_index.get(i).copied().flatten()).collect();
        }
    }
    f.link_styles
        .retain(|l| !matches!(&l.target, LinkTarget::Indices(ix) if ix.is_empty()));
    f.nodes.retain(|name, _| !gone_nodes.contains(name));
    f.subgraphs.retain(|s| !gone_subs.contains(&s.name));
    let dead = |t: &String| gone_nodes.contains(t) || gone_subs.contains(t) || removed_edge_names.contains(t);
    for a in &mut f.class_assigns {
        a.targets.retain(|t| !dead(t));
    }
    f.class_assigns.retain(|a| !a.targets.is_empty());
    f.styles.retain(|s| !dead(&s.target));
    f.clicks.retain(|c| !dead(&c.target));
    Ok(())
}

/// Rename a node or subgraph everywhere in the model.
fn rename(f: &mut Flowchart, old: &str, new: &str) -> Result<(), ModelError> {
    if old == new {
        return Ok(());
    }
    if !valid_id(new) {
        return Err(ModelError::Invalid(format!("`{new}` is not a valid id")));
    }
    if f.nodes.contains_key(new) || f.is_subgraph(new) {
        return Err(ModelError::Invalid(format!("the id `{new}` is already used")));
    }
    if f.nodes.contains_key(old) {
        let mut rebuilt: IndexMap<String, Node> = IndexMap::with_capacity(f.nodes.len());
        for (k, mut v) in std::mem::take(&mut f.nodes) {
            if k == old {
                v.name = new.to_string();
                rebuilt.insert(new.to_string(), v);
            } else {
                rebuilt.insert(k, v);
            }
        }
        f.nodes = rebuilt;
    } else if let Some(s) = f.subgraphs.iter_mut().find(|s| s.name == old) {
        s.name = new.to_string();
        if s.title.text == old && s.title.raw.is_empty() {
            s.title = Label::plain(new);
        }
        s.explicit_id = true;
    } else {
        return Err(ModelError::UnknownElement);
    }
    let fix = |s: &mut String| {
        if s == old {
            *s = new.to_string();
        }
    };
    for n in f.nodes.values_mut() {
        if n.parent.as_deref() == Some(old) {
            n.parent = Some(new.to_string());
        }
    }
    for s in &mut f.subgraphs {
        if s.parent.as_deref() == Some(old) {
            s.parent = Some(new.to_string());
        }
    }
    for e in &mut f.edges {
        fix(&mut e.from);
        fix(&mut e.to);
        if e.scope.as_deref() == Some(old) {
            e.scope = Some(new.to_string());
        }
    }
    for a in &mut f.class_assigns {
        a.targets.iter_mut().for_each(fix);
    }
    for s in &mut f.styles {
        fix(&mut s.target);
    }
    for c in &mut f.clicks {
        fix(&mut c.target);
    }
    Ok(())
}

fn set_property(f: &mut Flowchart, id: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
    if let Some(name) = f.node_by_eid(id).map(|n| n.name.clone()) {
        return set_node_property(f, &name, key, value);
    }
    if let Some(i) = f.edges.iter().position(|e| e.eid == id) {
        return set_edge_property(f, i, key, value);
    }
    if let Some(name) = f.subgraph_by_eid(id).map(|s| s.name.clone()) {
        return set_subgraph_property(f, &name, key, value);
    }
    Err(ModelError::UnknownElement)
}

fn str_of(v: &PropValue) -> Result<&str, ModelError> {
    v.as_str().ok_or_else(|| ModelError::Invalid("expected text".into()))
}

fn set_label(slot: &mut Option<Label>, value: &PropValue) -> Result<(), ModelError> {
    match value {
        PropValue::None => *slot = None,
        v => {
            let markdown = slot.as_ref().is_some_and(|l| l.markdown);
            *slot = Some(label_from(str_of(v)?, markdown));
        }
    }
    Ok(())
}

fn set_markdown(label: &mut Label, on: bool) {
    if label.markdown != on {
        *label = label_from(&label.text.clone(), on);
    }
}

fn set_node_property(f: &mut Flowchart, name: &str, key: &str, value: &PropValue) -> Result<(), ModelError> {
    match key {
        "id" => return rename(f, name, str_of(value)?),
        "classes" => {
            let list: Vec<String> = match value {
                PropValue::None => Vec::new(),
                v => str_of(v)?.split_whitespace().map(str::to_string).collect(),
            };
            for a in &mut f.class_assigns {
                a.targets.retain(|t| t != name);
            }
            f.class_assigns.retain(|a| !a.targets.is_empty());
            let n = f.nodes.get_mut(name).ok_or(ModelError::UnknownElement)?;
            n.classes = list;
            return Ok(());
        }
        _ => {}
    }
    let n = f.nodes.get_mut(name).ok_or(ModelError::UnknownElement)?;
    match key {
        "label" => set_label(&mut n.label, value)?,
        "markdown" => {
            if let (PropValue::Bool(b), Some(l)) = (value, n.label.as_mut()) {
                set_markdown(l, *b);
            }
        }
        "shape" => {
            let s = str_of(value)?;
            n.shape = shapes::canonical_key(s)
                .ok_or_else(|| ModelError::Invalid(format!("unknown shape `{s}`")))?
                .to_string();
        }
        k => match meta_for(k, value) {
            Some(m) => {
                n.meta.insert(k.to_string(), m);
            }
            None => {
                n.meta.shift_remove(k);
            }
        },
    }
    Ok(())
}

fn set_edge_property(f: &mut Flowchart, i: usize, key: &str, value: &PropValue) -> Result<(), ModelError> {
    if key == "id" {
        let new = match value {
            PropValue::None => None,
            v => {
                let s = str_of(v)?;
                if !valid_id(s) {
                    return Err(ModelError::Invalid(format!("`{s}` is not a valid id")));
                }
                if f.nodes.contains_key(s)
                    || f.is_subgraph(s)
                    || f.edges.iter().enumerate().any(|(j, e)| j != i && e.name.as_deref() == Some(s))
                {
                    return Err(ModelError::Invalid(format!("the id `{s}` is already used")));
                }
                Some(s.to_string())
            }
        };
        let old = f.edges[i].name.take();
        if let (Some(o), Some(n)) = (&old, &new) {
            for a in &mut f.class_assigns {
                a.targets.iter_mut().filter(|t| *t == o).for_each(|t| *t = n.clone());
            }
        }
        f.edges[i].name = new;
        if f.edges[i].name.is_none() {
            f.edges[i].meta.clear();
        }
        return Ok(());
    }
    let e = &mut f.edges[i];
    match key {
        "label" => set_label(&mut e.label, value)?,
        "markdown" => {
            if let (PropValue::Bool(b), Some(l)) = (value, e.label.as_mut()) {
                set_markdown(l, *b);
            }
        }
        "line" => {
            e.line = LineStyle::parse(str_of(value)?).ok_or_else(|| ModelError::Invalid("unknown line style".into()))?;
        }
        "start_marker" => e.start = marker_of(value)?,
        "end_marker" => e.end = marker_of(value)?,
        "min_len" => match value {
            PropValue::Int(n) if (1..=64).contains(n) => e.min_len = *n as u32,
            _ => return Err(ModelError::Invalid("length must be 1 to 64".into())),
        },
        k => match meta_for(k, value) {
            Some(m) if e.name.is_some() => {
                e.meta.insert(k.to_string(), m);
            }
            Some(_) => return Err(ModelError::Invalid("give the edge an id before setting metadata".into())),
            None => {
                e.meta.shift_remove(k);
            }
        },
    }
    Ok(())
}

fn set_subgraph_property(f: &mut Flowchart, name: &str, key: &str, value: &PropValue) -> Result<(), ModelError> {
    if key == "id" {
        return rename(f, name, str_of(value)?);
    }
    let s = f.subgraphs.iter_mut().find(|s| s.name == name).ok_or(ModelError::UnknownElement)?;
    match key {
        "title" | "label" => {
            let text = match value {
                PropValue::None => s.name.clone(),
                v => str_of(v)?.to_string(),
            };
            s.title = label_from(&text, s.title.markdown);
        }
        "markdown" => {
            if let PropValue::Bool(b) = value {
                set_markdown(&mut s.title, *b);
            }
        }
        "direction" => {
            s.direction = match value {
                PropValue::None => None,
                v => Some(Direction::parse(str_of(v)?).ok_or_else(|| ModelError::Invalid("unknown direction".into()))?),
            };
        }
        "collapsed" => match value {
            PropValue::Bool(true) => {
                s.meta.insert("view".into(), MetaValue::bare("collapsed"));
            }
            _ => {
                s.meta.shift_remove("view");
            }
        },
        k => match meta_for(k, value) {
            Some(m) => {
                s.meta.insert(k.to_string(), m);
            }
            None => {
                s.meta.shift_remove(k);
            }
        },
    }
    Ok(())
}

/// The scope an edge between two endpoints is written in: their common parent subgraph.
pub fn common_scope(f: &Flowchart, from: &str, to: &str) -> Option<String> {
    let parent = |n: &str| {
        f.nodes
            .get(n)
            .and_then(|x| x.parent.clone())
            .or_else(|| f.subgraph(n).and_then(|s| s.parent.clone()))
    };
    match (parent(from), parent(to)) {
        (Some(a), Some(b)) if a == b => Some(a),
        _ => None,
    }
}

fn connect(f: &mut Flowchart, from: ElementId, to: ElementId, props: &[(String, PropValue)]) -> Result<(), ModelError> {
    let a = name_of(f, from).ok_or(ModelError::UnknownElement)?;
    let b = name_of(f, to).ok_or(ModelError::UnknownElement)?;
    let seq = f.bump_seq();
    let eid = next_eid(f);
    let scope = common_scope(f, &a, &b);
    let e = Edge {
        eid,
        seq,
        name: None,
        from: a,
        to: b,
        line: LineStyle::Solid,
        start: Marker::None,
        end: Marker::Arrow,
        label: None,
        min_len: 1,
        meta: IndexMap::new(),
        scope,
        spans: EdgeSpans::default(),
    };
    f.edges.push(e);
    let i = f.edges.len() - 1;
    for (k, v) in props {
        if matches!(v, PropValue::None) {
            continue;
        }
        set_edge_property(f, i, k, v)?;
    }
    Ok(())
}

fn reconnect(f: &mut Flowchart, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
    let target = name_of(f, to).ok_or(ModelError::UnknownElement)?;
    let e = f.edges.iter_mut().find(|e| e.eid == edge).ok_or(ModelError::UnknownElement)?;
    match end {
        EdgeEnd::From => e.from = target,
        EdgeEnd::To => e.to = target,
    }
    Ok(())
}

fn reparent(f: &mut Flowchart, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    let new_parent = container_name(f, parent)?;
    for &id in ids {
        if let Some(name) = f.node_by_eid(id).map(|n| n.name.clone()) {
            if let Some(n) = f.nodes.get_mut(&name) {
                n.parent = new_parent.clone();
            }
        } else if let Some(name) = f.subgraph_by_eid(id).map(|s| s.name.clone()) {
            if let Some(p) = &new_parent {
                if subtree(f, &name).contains(p) {
                    return Err(ModelError::Invalid("a subgraph cannot be moved into itself".into()));
                }
            }
            if let Some(s) = f.subgraphs.iter_mut().find(|s| s.name == name) {
                s.parent = new_parent.clone();
            }
        } else {
            return Err(ModelError::UnknownElement);
        }
    }
    // Edge scopes follow their endpoints.
    for i in 0..f.edges.len() {
        let (a, b) = (f.edges[i].from.clone(), f.edges[i].to.clone());
        if ids.iter().any(|id| name_of(f, *id).is_some_and(|n| n == a || n == b)) {
            f.edges[i].scope = common_scope(f, &a, &b);
        }
    }
    Ok(())
}

fn set_diagram(f: &mut Flowchart, key: &str, value: &PropValue) -> Result<(), ModelError> {
    match key {
        "direction" => {
            f.direction = match value {
                PropValue::None => None,
                v => Some(Direction::parse(str_of(v)?).ok_or_else(|| ModelError::Invalid("unknown direction".into()))?),
            };
        }
        "acc_title" | "accTitle" | "acc_descr" | "accDescr" => {
            let acc = match value {
                PropValue::None => None,
                v => Some(super::model::Acc {
                    text: str_of(v)?.to_string(),
                    span: 0..0,
                }),
            };
            if key.to_ascii_lowercase().contains("title") {
                f.acc_title = acc;
            } else {
                f.acc_descr = acc;
            }
        }
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

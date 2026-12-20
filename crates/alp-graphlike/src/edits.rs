//! Model mutation for graph-like commands (`DiagramModel::apply`). The text side of the same
//! commands is in [`super::plan`]; the engine checks that both agree (spec §10.3).

use super::dialect::Dialect;
use super::model::{
    Direction, Edge, EdgeSpans, GraphModel, Label, LabelSite, LineStyle, LinkTarget, Marker,
    MetaValue, Node, NodeSpans, Subgraph, SubgraphSpans,
};
use super::serialize;
use super::shapes;
use alp_core::model::{EdgeEnd, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use indexmap::IndexMap;

/// True when `id` can be used as a node or container id in `d`.
pub fn valid_id(d: &Dialect, id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !d.reserved_ids.contains(&id)
        && id.chars().all(|c| {
            c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '$' | '#' | '*' | '+' | '!' | '?')
        })
        && !id.starts_with(['-', '.'])
}

/// A free id: `hint` when valid and unused, else the dialect's generated form: `A`, `B`, ...
/// `Z`, `A1`, `B1`, ... without a prefix, or the prefix and a counter (`n1`, `lane1`).
/// `container` selects the container prefix.
pub fn fresh_id(f: &GraphModel, hint: Option<&str>, container: bool) -> String {
    let d = f.dialect;
    let taken = |s: &str| {
        f.nodes.contains_key(s)
            || f.is_subgraph(s)
            || f.edges.iter().any(|e| e.name.as_deref() == Some(s))
    };
    if let Some(h) = hint {
        if valid_id(d, h) && !taken(h) {
            return h.to_string();
        }
    }
    let prefix = if container {
        d.id_prefix.1
    } else {
        d.id_prefix.0
    };
    if !prefix.is_empty() {
        for n in 1u64.. {
            let id = format!("{prefix}{n}");
            if valid_id(d, &id) && !taken(&id) {
                return id;
            }
        }
    }
    for round in 0u32.. {
        for c in b'A'..=b'Z' {
            let id = if round == 0 {
                (c as char).to_string()
            } else {
                format!("{}{round}", c as char)
            };
            if valid_id(d, &id) && !taken(&id) {
                return id;
            }
        }
    }
    unreachable!("the id space is unbounded")
}

fn next_eid(f: &GraphModel) -> ElementId {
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
pub fn apply(f: &mut GraphModel, cmd: &ModelCommand) -> Result<(), ModelError> {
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
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => add_element(f, &kind.0, id_hint.as_deref(), props, *parent),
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
        ModelCommand::Reorder { id, before } => reorder(f, *id, *before),
    }
}

/// Move a container (or a node) within its parent's statement order: directly before the
/// sibling `before`, or after the last sibling when `None`.
fn reorder(f: &mut GraphModel, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
    if let Some(from) = f.subgraphs.iter().position(|s| s.eid == id && s.semantic) {
        let parent = f.subgraphs[from].parent.clone();
        if before == Some(id) {
            return Ok(());
        }
        let s = f.subgraphs.remove(from);
        let at = match before {
            Some(b) => f
                .subgraphs
                .iter()
                .position(|x| x.eid == b && x.semantic && x.parent == parent)
                .ok_or_else(|| {
                    ModelError::Invalid("the sibling is not in the same container".into())
                })?,
            None => f
                .subgraphs
                .iter()
                .rposition(|x| x.semantic && x.parent == parent)
                .map_or(f.subgraphs.len(), |i| i + 1),
        };
        f.subgraphs.insert(at, s);
        return Ok(());
    }
    if let Some(from) = f.nodes.values().position(|n| n.eid == id) {
        let parent = f.nodes[from].parent.clone();
        if before == Some(id) {
            return Ok(());
        }
        let mut order: Vec<String> = f.nodes.keys().cloned().collect();
        let name = order.remove(from);
        let at = match before {
            Some(b) => order
                .iter()
                .position(|k| f.nodes[k].eid == b && f.nodes[k].parent == parent)
                .ok_or_else(|| {
                    ModelError::Invalid("the sibling is not in the same container".into())
                })?,
            None => order
                .iter()
                .rposition(|k| f.nodes[k].parent == parent)
                .map_or(order.len(), |i| i + 1),
        };
        order.insert(at, name);
        let mut nodes = std::mem::take(&mut f.nodes);
        f.nodes = order
            .into_iter()
            .filter_map(|k| nodes.shift_remove(&k).map(|v| (k, v)))
            .collect();
        return Ok(());
    }
    Err(ModelError::UnknownElement)
}

fn name_of(f: &GraphModel, id: ElementId) -> Option<String> {
    f.node_by_eid(id)
        .map(|n| n.name.clone())
        .or_else(|| f.subgraph_by_eid(id).map(|s| s.name.clone()))
}

fn container_name(f: &GraphModel, parent: Option<ElementId>) -> Result<Option<String>, ModelError> {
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
pub(crate) fn meta_for(key: &str, v: &PropValue) -> Option<MetaValue> {
    let mut m = meta_value(v)?;
    if let PropValue::Str(s) = v {
        let quote = matches!(key, "icon" | "img" | "label")
            || s.is_empty()
            || s.chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        m.quoted = quote;
    }
    Some(m)
}

fn label_from(text: &str, markdown: bool) -> Label {
    // An empty label is written `" "`, which reads back as plain text.
    if markdown && !text.is_empty() {
        Label::markdown(text)
    } else {
        Label::plain(text)
    }
}

/// The `region` prop of an add command: the keyword of the non-semantic block to add into.
fn region_prop(props: &[(String, PropValue)]) -> Option<&str> {
    props.iter().find_map(|(k, v)| match (k.as_str(), v) {
        ("region", PropValue::Str(s)) => Some(s.as_str()),
        _ => None,
    })
}

/// The name of the first region block written with `keyword`, created (empty, at top level) when
/// the document has none. The generated name follows the parser's rule for id-less containers.
fn region_for(f: &mut GraphModel, keyword: &str) -> Result<String, ModelError> {
    let Some(c) = f
        .dialect
        .containers
        .iter()
        .find(|c| !c.semantic && c.keyword == keyword)
    else {
        return Err(ModelError::Invalid(format!(
            "this diagram type has no `{keyword}` block"
        )));
    };
    if let Some(s) = f
        .subgraphs
        .iter()
        .find(|s| !s.semantic && s.keyword == c.keyword)
    {
        return Ok(s.name.clone());
    }
    let name = (0u32..)
        .map(|n| format!("{}{n}", c.keyword))
        .find(|n| !f.is_subgraph(n) && !f.nodes.contains_key(n))
        .expect("an unused name");
    let seq = f.bump_seq();
    let eid = next_eid(f);
    f.subgraphs.push(Subgraph {
        eid,
        seq,
        name: name.clone(),
        keyword: c.keyword,
        semantic: false,
        explicit_id: false,
        title: Label::plain(name.clone()),
        direction: None,
        parent: None,
        meta: IndexMap::new(),
        classes: Vec::new(),
        spans: SubgraphSpans::default(),
    });
    Ok(name)
}

fn add_element(
    f: &mut GraphModel,
    kind: &str,
    hint: Option<&str>,
    props: &[(String, PropValue)],
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let d = f.dialect;
    // A `region` prop puts the node into a non-semantic block (`global`), top level only.
    let region = region_prop(props);
    let (props, parent, region) = match region {
        Some(kw) => {
            if kind != "node" {
                return Err(ModelError::Invalid(
                    "only a node can be placed in a region".into(),
                ));
            }
            let name = region_for(f, kw)?;
            let rest: Vec<(String, PropValue)> = props
                .iter()
                .filter(|(k, _)| k != "region")
                .cloned()
                .collect();
            (std::borrow::Cow::Owned(rest), None, Some(name))
        }
        None => (std::borrow::Cow::Borrowed(props), parent, None),
    };
    let props = props.as_ref();
    let keyword_node = d.keyword_nodes.iter().find(|k| k.element_kind == kind);
    let container = d.container_of_kind(kind).filter(|c| c.semantic);
    if keyword_node.is_none() && container.is_none() && kind != "node" {
        return Err(ModelError::Invalid(format!(
            "unknown element kind `{kind}`"
        )));
    }
    let parent = container_name(f, parent)?;
    let seq = f.bump_seq();
    let eid = next_eid(f);
    let name = fresh_id(f, hint, container.is_some());
    match (kind, container) {
        (_, None) => {
            let mut node = Node {
                eid,
                seq,
                name: name.clone(),
                label: None,
                shape: keyword_node
                    .map_or(shapes::DEFAULT_SHAPE, |k| k.shape)
                    .to_string(),
                meta: IndexMap::new(),
                classes: Vec::new(),
                parent,
                region,
                alias: None,
                keyword: keyword_node.map(|k| k.keyword),
                spans: NodeSpans::default(),
            };
            let mut markdown = false;
            let mut text: Option<String> = None;
            for (k, v) in props {
                match (k.as_str(), v) {
                    ("label", PropValue::Str(s)) => text = Some(s.clone()),
                    ("markdown", PropValue::Bool(b)) => markdown = *b,
                    ("shape", PropValue::Str(s)) => {
                        let resolved = d.resolve_alias(s);
                        node.alias = (resolved != s.as_str()).then(|| s.clone());
                        node.shape = shapes::canonical_key(resolved)
                            .unwrap_or(resolved)
                            .to_string();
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
        (_, Some(c)) => {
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
                keyword: c.keyword,
                semantic: true,
                explicit_id: true,
                title,
                direction: None,
                parent,
                meta: IndexMap::new(),
                classes: Vec::new(),
                spans: SubgraphSpans::default(),
            });
        }
    }
    Ok(())
}

/// Every subgraph id that is `root` or nested inside it.
fn subtree(f: &GraphModel, root: &str) -> Vec<String> {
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

fn remove(f: &mut GraphModel, ids: &[ElementId], keep_children: bool) -> Result<(), ModelError> {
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
                    for n in f
                        .nodes
                        .values()
                        .filter(|n| n.parent.as_deref() == Some(name.as_str()))
                    {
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
            for n in f
                .nodes
                .values_mut()
                .filter(|n| n.parent.as_deref() == Some(name.as_str()))
            {
                n.parent = up.clone();
            }
            for s in f
                .subgraphs
                .iter_mut()
                .filter(|s| s.parent.as_deref() == Some(name.as_str()))
            {
                s.parent = up.clone();
            }
            for e in f
                .edges
                .iter_mut()
                .filter(|e| e.scope.as_deref() == Some(name.as_str()))
            {
                e.scope = up.clone();
            }
        }
    }
    let ends_gone = |e: &Edge| {
        gone_nodes
            .iter()
            .chain(gone_subs.iter())
            .any(|g| *g == e.from || *g == e.to)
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
            *ix = ix
                .iter()
                .filter_map(|&i| new_index.get(i).copied().flatten())
                .collect();
        }
    }
    f.link_styles
        .retain(|l| !matches!(&l.target, LinkTarget::Indices(ix) if ix.is_empty()));
    // A region that loses its last node goes with it.
    let touched: Vec<String> = f
        .nodes
        .values()
        .filter(|n| gone_nodes.contains(&n.name))
        .filter_map(|n| n.region.clone())
        .collect();
    f.nodes.retain(|name, _| !gone_nodes.contains(name));
    for r in touched {
        if !f
            .nodes
            .values()
            .any(|n| n.region.as_deref() == Some(r.as_str()))
        {
            gone_subs.push(r);
        }
    }
    f.subgraphs.retain(|s| !gone_subs.contains(&s.name));
    let dead = |t: &String| {
        gone_nodes.contains(t) || gone_subs.contains(t) || removed_edge_names.contains(t)
    };
    for a in &mut f.class_assigns {
        a.targets.retain(|t| !dead(t));
    }
    f.class_assigns.retain(|a| !a.targets.is_empty());
    f.styles.retain(|s| !dead(&s.target));
    f.clicks.retain(|c| !dead(&c.target));
    Ok(())
}

/// Rename a node or subgraph everywhere in the model.
fn rename(f: &mut GraphModel, old: &str, new: &str) -> Result<(), ModelError> {
    if old == new {
        return Ok(());
    }
    if !valid_id(f.dialect, new) {
        return Err(ModelError::Invalid(format!("`{new}` is not a valid id")));
    }
    if f.nodes.contains_key(new) || f.is_subgraph(new) {
        return Err(ModelError::Invalid(format!(
            "the id `{new}` is already used"
        )));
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

fn set_property(
    f: &mut GraphModel,
    id: ElementId,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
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
    v.as_str()
        .ok_or_else(|| ModelError::Invalid("expected text".into()))
}

/// Set a node label. Clearing it (empty text or `None`, which is what an emptied inspector field
/// sends) gives an explicit empty label, never the id.
fn set_label(slot: &mut Option<Label>, value: &PropValue) -> Result<(), ModelError> {
    let text = match value {
        PropValue::None => "",
        v => str_of(v)?,
    };
    let markdown = slot.as_ref().is_some_and(|l| l.markdown);
    *slot = Some(label_from(text, markdown));
    Ok(())
}

/// Set an edge label. An edge without a label shows nothing, so clearing removes it.
fn set_edge_label(slot: &mut Option<Label>, value: &PropValue) -> Result<(), ModelError> {
    match value {
        PropValue::None => *slot = None,
        v => {
            let text = str_of(v)?;
            let markdown = slot.as_ref().is_some_and(|l| l.markdown);
            *slot = (!text.is_empty()).then(|| label_from(text, markdown));
        }
    }
    Ok(())
}

fn set_markdown(label: &mut Label, on: bool) {
    if label.markdown != on {
        *label = label_from(&label.text.clone(), on);
    }
}

fn set_node_property(
    f: &mut GraphModel,
    name: &str,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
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
    let dialect = f.dialect;
    let n = f.nodes.get_mut(name).ok_or(ModelError::UnknownElement)?;
    match key {
        "label" => {
            set_label(&mut n.label, value)?;
            if matches!(n.spans.label, LabelSite::Data(_)) {
                // A label inside `@{ }` is always written quoted; the model keeps that form so
                // it matches what is read back from the edited text.
                if let Some(l) = n.label.as_mut() {
                    l.raw = if l.markdown {
                        serialize::quote_if_needed(&l.text, true)
                    } else {
                        serialize::quote_always(&l.text)
                    };
                    l.quoted = true;
                }
            }
        }
        "markdown" => {
            if let (PropValue::Bool(b), Some(l)) = (value, n.label.as_mut()) {
                set_markdown(l, *b);
            }
        }
        "shape" => {
            let s = str_of(value)?;
            let resolved = dialect.resolve_alias(s);
            n.shape = shapes::canonical_key(resolved)
                .ok_or_else(|| ModelError::Invalid(format!("unknown shape `{s}`")))?
                .to_string();
            n.alias = (resolved != s).then(|| s.to_string());
        }
        "extra_meta" => {
            // Rows `key: value` for the keys the dialect has no field of its own for.
            let text = match value {
                PropValue::None => "",
                v => str_of(v)?,
            };
            let mut wanted: Vec<(String, String)> = Vec::new();
            for row in text.lines().map(str::trim).filter(|r| !r.is_empty()) {
                let (k, v) = row
                    .split_once(':')
                    .ok_or_else(|| ModelError::Invalid(format!("write `{row}` as `key: value`")))?;
                let (k, v) = (k.trim(), v.trim().trim_matches('"'));
                let ok = k
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && k.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                if !ok {
                    return Err(ModelError::Invalid(format!(
                        "`{k}` is not a valid metadata key"
                    )));
                }
                if !super::model::is_extra_meta(dialect, k) {
                    return Err(ModelError::Invalid(format!("`{k}` has its own field")));
                }
                if wanted.iter().any(|(w, _)| w == k) {
                    return Err(ModelError::Invalid(format!("`{k}` is listed twice")));
                }
                wanted.push((k.to_owned(), v.to_owned()));
            }
            n.meta
                .retain(|k, _| !super::model::is_extra_meta(dialect, k));
            for (k, v) in wanted {
                if let Some(m) = meta_for(&k, &PropValue::Str(v)) {
                    n.meta.insert(k, m);
                }
            }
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

fn set_edge_property(
    f: &mut GraphModel,
    i: usize,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
    if key == "id" {
        let new = match value {
            PropValue::None => None,
            v => {
                let s = str_of(v)?;
                if !valid_id(f.dialect, s) {
                    return Err(ModelError::Invalid(format!("`{s}` is not a valid id")));
                }
                if f.nodes.contains_key(s)
                    || f.is_subgraph(s)
                    || f.edges
                        .iter()
                        .enumerate()
                        .any(|(j, e)| j != i && e.name.as_deref() == Some(s))
                {
                    return Err(ModelError::Invalid(format!("the id `{s}` is already used")));
                }
                Some(s.to_string())
            }
        };
        let old = f.edges[i].name.take();
        if let (Some(o), Some(n)) = (&old, &new) {
            for a in &mut f.class_assigns {
                a.targets
                    .iter_mut()
                    .filter(|t| *t == o)
                    .for_each(|t| *t = n.clone());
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
        "label" => set_edge_label(&mut e.label, value)?,
        "markdown" => {
            if let (PropValue::Bool(b), Some(l)) = (value, e.label.as_mut()) {
                set_markdown(l, *b);
            }
        }
        "line" => {
            e.line = LineStyle::parse(str_of(value)?)
                .ok_or_else(|| ModelError::Invalid("unknown line style".into()))?;
            snap_operator(f.dialect, &mut f.edges[i], key)?;
        }
        "start_marker" => {
            let start = marker_of(value)?;
            check_markers(start, e.end)?;
            e.start = start;
            snap_operator(f.dialect, &mut f.edges[i], key)?;
        }
        "end_marker" => {
            let end = marker_of(value)?;
            // Changing the end of a two-headed edge changes both ends together.
            if e.start != Marker::None && e.start == e.end {
                e.start = end;
            }
            check_markers(e.start, end)?;
            e.end = end;
            snap_operator(f.dialect, &mut f.edges[i], key)?;
        }
        "min_len" => match value {
            PropValue::Int(n) if (1..=64).contains(n) => e.min_len = *n as u32,
            _ => return Err(ModelError::Invalid("length must be 1 to 64".into())),
        },
        k => match meta_for(k, value) {
            Some(m) if e.name.is_some() => {
                e.meta.insert(k.to_string(), m);
            }
            Some(_) => {
                return Err(ModelError::Invalid(
                    "give the edge an id before setting metadata".into(),
                ))
            }
            None => {
                e.meta.shift_remove(k);
            }
        },
    }
    Ok(())
}

/// Mermaid draws a start marker only when it equals the end marker (`<-->`, `o--o`, `x--x`); the
/// parser rejects any other pair, so an edit may not produce one.
fn check_markers(start: Marker, end: Marker) -> Result<(), ModelError> {
    if start != Marker::None && start != end {
        return Err(ModelError::Invalid(
            "Mermaid only supports a start marker equal to the end marker (`<-->`, `o--o`, `x--x`): set the end marker first."
                .into(),
        ));
    }
    Ok(())
}

fn set_subgraph_property(
    f: &mut GraphModel,
    name: &str,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
    if key == "id" {
        return rename(f, name, str_of(value)?);
    }
    let s = f
        .subgraphs
        .iter_mut()
        .find(|s| s.name == name)
        .ok_or(ModelError::UnknownElement)?;
    match key {
        "title" | "label" => {
            // Clearing the title leaves it empty; it does not fall back to the id.
            let text = match value {
                PropValue::None => String::new(),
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
                v => Some(
                    Direction::parse(str_of(v)?)
                        .ok_or_else(|| ModelError::Invalid("unknown direction".into()))?,
                ),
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
pub fn common_scope(f: &GraphModel, from: &str, to: &str) -> Option<String> {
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

fn connect(
    f: &mut GraphModel,
    from: ElementId,
    to: ElementId,
    props: &[(String, PropValue)],
) -> Result<(), ModelError> {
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

fn reconnect(
    f: &mut GraphModel,
    edge: ElementId,
    end: EdgeEnd,
    to: ElementId,
) -> Result<(), ModelError> {
    let target = name_of(f, to).ok_or(ModelError::UnknownElement)?;
    let e = f
        .edges
        .iter_mut()
        .find(|e| e.eid == edge)
        .ok_or(ModelError::UnknownElement)?;
    match end {
        EdgeEnd::From => e.from = target,
        EdgeEnd::To => e.to = target,
    }
    Ok(())
}

fn reparent(
    f: &mut GraphModel,
    ids: &[ElementId],
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let new_parent = container_name(f, parent)?;
    for &id in ids {
        if let Some(name) = f.node_by_eid(id).map(|n| n.name.clone()) {
            if let Some(n) = f.nodes.get_mut(&name) {
                n.parent = new_parent.clone();
                n.region = None;
            }
        } else if let Some(name) = f.subgraph_by_eid(id).map(|s| s.name.clone()) {
            if let Some(p) = &new_parent {
                if subtree(f, &name).contains(p) {
                    return Err(ModelError::Invalid(
                        "a subgraph cannot be moved into itself".into(),
                    ));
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
        if ids
            .iter()
            .any(|id| name_of(f, *id).is_some_and(|n| n == a || n == b))
        {
            f.edges[i].scope = common_scope(f, &a, &b);
        }
    }
    Ok(())
}

fn set_diagram(f: &mut GraphModel, key: &str, value: &PropValue) -> Result<(), ModelError> {
    match key {
        "direction" => {
            f.direction = match value {
                PropValue::None => None,
                v => Some(
                    Direction::parse(str_of(v)?)
                        .ok_or_else(|| ModelError::Invalid("unknown direction".into()))?,
                ),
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

/// A dialect with a fixed set of edge operators (Agentflow has `-->`, `-.-` and `--x`) cannot
/// write every combination of line and markers. After the part named `changed` was set, a
/// combination outside the list snaps to the first listed operator that keeps the changed part, or
/// the change is refused.
fn snap_operator(dialect: &Dialect, e: &mut Edge, changed: &str) -> Result<(), ModelError> {
    let Some(ops) = dialect.edge_operators else {
        return Ok(());
    };
    let now = (e.line, e.start, e.end);
    if ops.contains(&now) {
        return Ok(());
    }
    let keeps = |op: &&(LineStyle, Marker, Marker)| match changed {
        "line" => op.0 == e.line,
        "start_marker" => op.1 == e.start,
        _ => op.2 == e.end,
    };
    match ops.iter().find(keeps) {
        Some(&(line, start, end)) => {
            e.line = line;
            e.start = start;
            e.end = end;
            Ok(())
        }
        None => Err(ModelError::Invalid(
            "this diagram type has no edge operator with that style".into(),
        )),
    }
}

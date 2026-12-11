//! `DiagramModel::apply` for the Class diagram: every command the palette and the inspector
//! can produce, applied atomically (on a copy that replaces the model only when it succeeds).

use super::lex::is_valid_id;
use super::model::{
    Class, ClassDiagram, Direction, End, Line, Namespace, Note, Relation, RelSpans, NoteSpans,
    NsSpans, RESERVED,
};
use super::props::set_prop;
use alp_core::model::{EdgeEnd, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;

pub use super::props::property;

fn invalid<T>(msg: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(msg.to_owned()))
}

/// Apply `cmd`. On error the model is unchanged.
pub fn apply(m: &mut ClassDiagram, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = m.clone();
    run(&mut work, cmd)?;
    work.normalize();
    *m = work;
    Ok(())
}

fn run(m: &mut ClassDiagram, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => add_element(m, kind, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, keep_children } => {
            let exists = |m: &ClassDiagram, id: ElementId| {
                m.class_by_eid(id).is_some()
                    || m.namespace_by_eid(id).is_some()
                    || m.relation_by_eid(id).is_some()
                    || m.note_by_eid(id).is_some()
            };
            if ids.iter().any(|id| !exists(m, *id)) {
                return Err(ModelError::UnknownElement);
            }
            // Removing a class also removes its relations, so later ids may be gone already.
            for id in ids {
                if exists(m, *id) {
                    remove(m, *id, *keep_children)?;
                }
            }
            Ok(())
        }
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_prop(m, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, props } => connect(m, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => reconnect(m, *edge, *end, *to),
        ModelCommand::Reparent { ids, parent } => reparent(m, ids, *parent),
        ModelCommand::SetDiagramProperty { key, value } => match (key.as_str(), value) {
            ("direction", PropValue::None) => {
                m.direction = None;
                Ok(())
            }
            ("direction", PropValue::Str(s)) => {
                m.direction = Some(Direction::parse(s).ok_or_else(|| {
                    ModelError::Invalid("a direction is TB, BT, LR or RL".to_owned())
                })?);
                Ok(())
            }
            _ => invalid("unknown diagram property"),
        },
        ModelCommand::Reorder { .. } => Err(ModelError::Unsupported),
        ModelCommand::Batch(cmds) => cmds.iter().try_for_each(|c| run(m, c)),
    }
}

impl ClassDiagram {
    /// Drop what the text cannot hold: classes that are only mentioned and no longer mentioned,
    /// and namespaces with nothing inside (Mermaid rejects an empty namespace).
    pub fn normalize(&mut self) {
        let used: Vec<String> = self
            .relations
            .iter()
            .flat_map(|r| [r.from.clone(), r.to.clone()])
            .chain(self.notes.iter().filter_map(|n| n.target.clone()))
            .collect();
        self.classes.retain(|c| c.is_emitted() || used.contains(&c.id));
        loop {
            let before = self.namespaces.len();
            let ids: Vec<String> = self.namespaces.iter().map(|n| n.id.clone()).collect();
            let keep: Vec<bool> = ids
                .iter()
                .map(|id| {
                    self.classes.iter().any(|c| c.namespace.as_deref() == Some(id))
                        || self.notes.iter().any(|n| n.namespace.as_deref() == Some(id))
                        || self.namespaces.iter().any(|n| n.parent.as_deref() == Some(id))
                })
                .collect();
            let mut k = keep.into_iter();
            self.namespaces.retain(|_| k.next().unwrap_or(true));
            if self.namespaces.len() == before {
                break;
            }
        }
    }

    fn ns_id(&self, parent: Option<ElementId>) -> Result<Option<String>, ModelError> {
        match parent {
            None => Ok(None),
            Some(p) => self
                .namespace_by_eid(p)
                .map(|n| Some(n.id.clone()))
                .ok_or_else(|| ModelError::Invalid("only a namespace can contain elements".to_owned())),
        }
    }

    fn fresh(&self, prefix: &str) -> String {
        fresh_id(prefix, &|s| self.id_taken(s), RESERVED)
    }
}

fn add_class(m: &mut ClassDiagram, hint: Option<&str>, namespace: Option<String>) -> ElementId {
    let id = match hint {
        Some(h) if is_valid_id(h) && !m.id_taken(h) && !RESERVED.contains(&h) => h.to_owned(),
        _ => m.fresh("Class"),
    };
    let eid = m.next_eid();
    let mut c = Class::implicit(&id, m.next_seq());
    c.eid = eid;
    c.declared = true;
    c.namespace = namespace;
    m.classes.push(c);
    eid
}

fn add_element(
    m: &mut ClassDiagram,
    kind: &ElementKind,
    hint: Option<&str>,
    props: &[(String, PropValue)],
    parent: Option<ElementId>,
) -> Result<(), ModelError> {
    let ns = m.ns_id(parent)?;
    let eid = match kind.0.as_str() {
        "class" => add_class(m, hint, ns),
        "namespace" => {
            let id = match hint {
                Some(h) if is_valid_id(h) && !m.id_taken(h) && !RESERVED.contains(&h) => h.to_owned(),
                _ => m.fresh("ns"),
            };
            let eid = m.next_eid();
            let seq = m.next_seq();
            m.namespaces.push(Namespace {
                eid,
                id: id.clone(),
                label: None,
                parent: ns,
                seq,
                sp: NsSpans::default(),
            });
            // Mermaid rejects an empty namespace, so a new one starts with a class.
            add_class(m, None, Some(id));
            eid
        }
        "note" => {
            let eid = m.next_eid();
            let seq = m.next_seq();
            m.notes.push(Note {
                eid,
                text: "Note".to_owned(),
                target: None,
                namespace: ns,
                seq,
                sp: NoteSpans::default(),
            });
            eid
        }
        _ => return invalid("this diagram has classes, namespaces, notes and relations"),
    };
    for (k, v) in props {
        if k == "target" && matches!(v, PropValue::Str(s) if s.is_empty()) {
            // "A note for a class": the first class when none is chosen.
            let first = m.classes.iter().find(|c| c.declared).map(|c| c.id.clone());
            if let (Some(f), Some(n)) = (first, m.notes.iter_mut().find(|n| n.eid == eid)) {
                n.target = Some(f);
            }
            continue;
        }
        set_prop(m, eid, k, v)?;
    }
    Ok(())
}

fn remove(m: &mut ClassDiagram, id: ElementId, keep_children: bool) -> Result<(), ModelError> {
    if let Some(c) = m.class_by_eid(id) {
        let cid = c.id.clone();
        remove_class(m, &cid);
    } else if let Some(n) = m.namespace_by_eid(id) {
        let nid = n.id.clone();
        remove_namespace(m, &nid, keep_children);
    } else if m.relation_by_eid(id).is_some() {
        m.relations.retain(|r| r.eid != id);
    } else if m.note_by_eid(id).is_some() {
        m.notes.retain(|n| n.eid != id);
    } else {
        return Err(ModelError::UnknownElement);
    }
    Ok(())
}

fn remove_class(m: &mut ClassDiagram, id: &str) {
    m.classes.retain(|c| c.id != id);
    m.relations.retain(|r| r.from != id && r.to != id);
    m.notes.retain(|n| n.target.as_deref() != Some(id));
    m.interactions.retain(|i| i.target != id);
    m.styles.retain(|s| s.target != id);
    for cc in &mut m.css_classes {
        cc.targets.retain(|t| t != id);
    }
    m.css_classes.retain(|cc| !cc.targets.is_empty());
}

fn remove_namespace(m: &mut ClassDiagram, id: &str, keep_children: bool) {
    let parent = m.namespace(id).and_then(|n| n.parent.clone());
    if keep_children {
        for c in m.classes.iter_mut().filter(|c| c.namespace.as_deref() == Some(id)) {
            c.namespace.clone_from(&parent);
        }
        for n in m.notes.iter_mut().filter(|n| n.namespace.as_deref() == Some(id)) {
            n.namespace.clone_from(&parent);
        }
        for n in m.namespaces.iter_mut().filter(|n| n.parent.as_deref() == Some(id)) {
            n.parent.clone_from(&parent);
        }
        m.namespaces.retain(|n| n.id != id);
        return;
    }
    let mut doomed = vec![id.to_owned()];
    let mut i = 0;
    while i < doomed.len() {
        let cur = doomed[i].clone();
        doomed.extend(
            m.namespaces
                .iter()
                .filter(|n| n.parent.as_deref() == Some(cur.as_str()))
                .map(|n| n.id.clone()),
        );
        i += 1;
    }
    let classes: Vec<String> = m
        .classes
        .iter()
        .filter(|c| c.namespace.as_ref().is_some_and(|n| doomed.contains(n)))
        .map(|c| c.id.clone())
        .collect();
    for c in classes {
        remove_class(m, &c);
    }
    m.notes.retain(|n| !n.namespace.as_ref().is_some_and(|ns| doomed.contains(ns)));
    m.namespaces.retain(|n| !doomed.contains(&n.id));
}

fn connect(
    m: &mut ClassDiagram,
    from: ElementId,
    to: ElementId,
    props: &[(String, PropValue)],
) -> Result<(), ModelError> {
    // A note is tied to a class by connecting them, either way round.
    for (note, class) in [(from, to), (to, from)] {
        if m.note_by_eid(note).is_some() {
            let Some(c) = m.class_by_eid(class) else {
                return invalid("a note connects to a class");
            };
            let id = c.id.clone();
            if let Some(n) = m.notes.iter_mut().find(|n| n.eid == note) {
                n.target = Some(id);
            }
            return Ok(());
        }
    }
    let (Some(a), Some(b)) = (m.class_by_eid(from), m.class_by_eid(to)) else {
        return invalid("relations connect classes");
    };
    let (a, b) = (a.id.clone(), b.id.clone());
    let eid = m.next_eid();
    let seq = m.next_seq();
    m.relations.push(Relation {
        eid,
        from: a,
        to: b,
        left: End::None,
        line: Line::Solid,
        right: if props.is_empty() { End::Depend } else { End::None },
        card_from: None,
        card_to: None,
        label: None,
        seq,
        sp: RelSpans::default(),
    });
    for (k, v) in props {
        set_prop(m, eid, k, v)?;
    }
    Ok(())
}

fn reconnect(m: &mut ClassDiagram, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
    let Some(c) = m.class_by_eid(to) else {
        return invalid("a relation connects classes");
    };
    let id = c.id.clone();
    let Some(r) = m.relations.iter_mut().find(|r| r.eid == edge) else {
        return Err(ModelError::UnknownElement);
    };
    match end {
        EdgeEnd::From => r.from = id,
        EdgeEnd::To => r.to = id,
    }
    Ok(())
}

fn reparent(m: &mut ClassDiagram, ids: &[ElementId], parent: Option<ElementId>) -> Result<(), ModelError> {
    let ns = m.ns_id(parent)?;
    for id in ids {
        if let Some(i) = m.classes.iter().position(|c| c.eid == *id) {
            m.classes[i].namespace.clone_from(&ns);
            m.classes[i].declared = true;
        } else if let Some(n) = m.namespace_by_eid(*id) {
            let nid = n.id.clone();
            // A namespace cannot move into itself or one of its descendants.
            let mut cur = ns.clone();
            let mut steps = 0;
            while let Some(c) = cur {
                if c == nid || steps > m.namespaces.len() {
                    return invalid("a namespace cannot go inside itself");
                }
                steps += 1;
                cur = m.namespace(&c).and_then(|n| n.parent.clone());
            }
            if let Some(n) = m.namespaces.iter_mut().find(|n| n.eid == *id) {
                n.parent.clone_from(&ns);
            }
        } else if let Some(n) = m.notes.iter_mut().find(|n| n.eid == *id) {
            n.namespace.clone_from(&ns);
        } else {
            return invalid("only classes, notes and namespaces can move into a namespace");
        }
    }
    Ok(())
}

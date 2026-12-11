//! Applying a [`ModelCommand`] to the model (the semantic half of an edit; the text half is
//! `plan.rs`). The connection rules of spec §12.13 are enforced here and refused with
//! [`ModelError::Invalid`]: include and extend join use cases, generalisation joins two actors
//! or two use cases, JSON tables take plain associations, notes attach to actors and use cases,
//! boundaries hold actors and use cases.

use super::doc::{valid_id, Found, Usecase, RESERVED};
use super::json;
use super::model::{
    ActorType, Anim, Arrow, BType, Boundary, Dir, EKind, Entity, Json, Label, Note, RelKind,
    Relation, Shape,
};
use alp_core::{ElementId, ElementKind, ModelCommand, ModelError, PropValue};
use alp_mermaid_common::entities::{encode_for_label, LabelPosition};
use alp_mermaid_common::ident::fresh_id;

type Res<T = ()> = Result<T, ModelError>;

fn invalid<T>(why: &str) -> Res<T> {
    Err(ModelError::Invalid(why.to_string()))
}

/// Apply `cmd`. Atomic: on error the model is unchanged.
pub fn apply(m: &mut Usecase, cmd: &ModelCommand) -> Res {
    let mut work = m.clone();
    run(&mut work, cmd)?;
    *m = work;
    Ok(())
}

fn run(m: &mut Usecase, cmd: &ModelCommand) -> Res {
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            parent,
        } => add_element(m, kind, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, keep_children } => remove(m, ids, *keep_children),
        ModelCommand::SetProperty { ids, key, value } => {
            if ids.len() > 1 && key == "id" {
                return invalid("ids are unique: rename one element at a time");
            }
            ids.iter().try_for_each(|id| set_property(m, *id, key, value))
        }
        ModelCommand::Connect { from, to, props } => connect(m, *from, *to, props),
        ModelCommand::Reconnect { edge, end, to } => reconnect(m, *edge, *end, *to),
        ModelCommand::Reparent { ids, parent } => reparent(m, ids, *parent),
        ModelCommand::SetDiagramProperty { key, value } => set_diagram(m, key, value),
        ModelCommand::Reorder { .. } => Err(ModelError::Unsupported),
        ModelCommand::Batch(cmds) => cmds.iter().try_for_each(|c| run(m, c)),
    }
}

// ---- value helpers ---------------------------------------------------------------------------

fn text(v: &PropValue) -> Res<&str> {
    match v {
        PropValue::Str(s) => Ok(s),
        PropValue::None => Ok(""),
        _ => invalid("expected text"),
    }
}

fn flag(v: &PropValue) -> Res<bool> {
    match v {
        PropValue::Bool(b) => Ok(*b),
        PropValue::None => Ok(false),
        PropValue::Str(s) if s == "true" => Ok(true),
        PropValue::Str(s) if s == "false" || s.is_empty() => Ok(false),
        _ => invalid("expected on or off"),
    }
}

fn class_list(v: &PropValue) -> Res<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for c in text(v)?.split([' ', ',', '\t']).filter(|c| !c.is_empty()) {
        if !valid_id(c) {
            return invalid("class names are letters, digits and `_`");
        }
        if !out.iter().any(|o| o == c) {
            out.push(c.to_string());
        }
    }
    Ok(out)
}

/// The raw text stored for an edited label: entity-coded for plain labels, as is for markdown.
fn raw_label(text: &str, markdown: bool) -> String {
    if markdown {
        text.to_string()
    } else {
        encode_for_label(text, LabelPosition::Quoted)
    }
}

fn stereotype(v: &PropValue) -> Res<Option<String>> {
    let t = text(v)?.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.contains(">>") || t.contains('\n') || t.contains('\r') {
        return invalid("a stereotype is one line without `>>`");
    }
    Ok(Some(t.to_string()))
}

fn new_label(old: &Label, text: &str) -> Label {
    Label {
        text: raw_label(text, old.markdown),
        markdown: old.markdown,
    }
}

fn with_markdown(old: &Label, on: bool) -> Label {
    if old.markdown == on {
        return old.clone();
    }
    let plain = alp_mermaid_common::entities::decode_entities(&old.text);
    Label {
        text: raw_label(&plain, on),
        markdown: on,
    }
}

// ---- add -------------------------------------------------------------------------------------

fn pick_id(m: &Usecase, hint: Option<&str>, prefix: &str) -> String {
    match hint {
        Some(h) if valid_id(h) && !m.id_taken(h) => h.to_string(),
        _ => fresh_id(prefix, &|s| m.id_taken(s), RESERVED),
    }
}

fn add_element(
    m: &mut Usecase,
    kind: &ElementKind,
    hint: Option<&str>,
    props: &[(String, PropValue)],
    parent: Option<ElementId>,
) -> Res {
    let boundary = match parent {
        None => None,
        Some(p) => match m.find(p) {
            Some(Found::Boundary(b)) => Some(b.id.clone()),
            Some(_) => return invalid("only a system boundary can hold elements"),
            None => return Err(ModelError::UnknownElement),
        },
    };
    let (eid, ord) = m.next_counters();
    let eid = ElementId(eid);
    match kind.0.as_str() {
        "actor" | "usecase" => {
            let (k, prefix) = if kind.0 == "actor" {
                (EKind::Actor, "actor")
            } else {
                (EKind::UseCase, "uc")
            };
            let id = pick_id(m, hint, prefix);
            let mut e = Entity::new(&id, k);
            e.eid = eid;
            e.ord = ord;
            e.parent = boundary;
            m.entities.insert(id.clone(), e);
            for (key, v) in props.iter().filter(|(k, _)| k != "id" && k != "parent") {
                set_entity_prop(m, &id, key, v)?;
            }
            Ok(())
        }
        "boundary" => {
            if boundary.is_some() {
                return invalid("system boundaries do not nest");
            }
            let id = pick_id(m, hint, "boundary");
            m.boundaries.push(Boundary {
                id: id.clone(),
                label: Label::plain(&id),
                generated: false,
                btype: BType::Rect,
                marks: Vec::new(),
                header: 0..0,
                name: 0..0,
                id_span: 0..0,
                block: 0..0,
                eid,
                ord,
            });
            for (key, v) in props.iter().filter(|(k, _)| k != "id") {
                set_boundary_prop(m, &id, key, v)?;
            }
            Ok(())
        }
        "note" => {
            if boundary.is_some() {
                return invalid("notes sit outside system boundaries");
            }
            let target = match props.iter().find(|(k, _)| k == "target") {
                Some((_, v)) => text(v)?.to_string(),
                None => match m.entities.keys().next_back() {
                    Some(t) => t.clone(),
                    None => return invalid("a note needs an actor or a use case to attach to"),
                },
            };
            if !m.entities.contains_key(&target) {
                return invalid("notes attach to actors and use cases");
            }
            m.notes.push(Note {
                target,
                label: Label::plain("Note"),
                stmt: 0..0,
                target_span: 0..0,
                label_span: 0..0,
                eid,
                ord,
            });
            let idx = m.notes.len() - 1;
            for (key, v) in props.iter().filter(|(k, _)| k != "target") {
                set_note_prop(m, idx, key, v)?;
            }
            Ok(())
        }
        "json" => {
            if boundary.is_some() {
                return invalid("JSON tables sit outside system boundaries");
            }
            let id = pick_id(m, hint, "json");
            m.jsons.push(Json {
                id: id.clone(),
                raw: "{ \"key\": \"value\" }".to_string(),
                marks: Vec::new(),
                stmt: 0..0,
                id_span: 0..0,
                raw_span: 0..0,
                eid,
                ord,
            });
            let idx = m.jsons.len() - 1;
            for (key, v) in props.iter().filter(|(k, _)| k != "id") {
                set_json_prop(m, idx, key, v)?;
            }
            Ok(())
        }
        _ => invalid("unknown element kind"),
    }
}

// ---- remove ----------------------------------------------------------------------------------

fn remove(m: &mut Usecase, ids: &[ElementId], keep_children: bool) -> Res {
    let mut gone: Vec<String> = Vec::new();
    let mut rels: Vec<ElementId> = Vec::new();
    let mut notes: Vec<ElementId> = Vec::new();
    for id in ids {
        match m.find(*id).ok_or(ModelError::UnknownElement)? {
            Found::Entity(e) => gone.push(e.id.clone()),
            Found::Json(j) => gone.push(j.id.clone()),
            Found::Boundary(b) => {
                gone.push(b.id.clone());
                if !keep_children {
                    gone.extend(m.members(&b.id).map(|e| e.id.clone()));
                }
            }
            Found::Note(n) => notes.push(n.eid),
            Found::Rel(r) => rels.push(r.eid),
        }
    }
    for b in m.boundaries.iter().filter(|b| gone.contains(&b.id)).map(|b| b.id.clone()).collect::<Vec<_>>() {
        if keep_children {
            m.entities
                .values_mut()
                .filter(|e| e.parent.as_deref() == Some(&b))
                .for_each(|e| e.parent = None);
        }
    }
    m.entities.retain(|k, _| !gone.contains(k));
    m.boundaries.retain(|b| !gone.contains(&b.id));
    m.jsons.retain(|j| !gone.contains(&j.id));
    m.notes
        .retain(|n| !notes.contains(&n.eid) && !gone.contains(&n.target));
    let mut edge_ids: Vec<String> = Vec::new();
    m.rels.retain(|r| {
        let drop = rels.contains(&r.eid) || gone.contains(&r.from) || gone.contains(&r.to);
        if drop {
            edge_ids.extend(r.id.clone());
        }
        !drop
    });
    gone.extend(edge_ids);
    for a in &mut m.class_assigns {
        a.targets.retain(|t| !gone.contains(t));
    }
    m.class_assigns.retain(|a| !a.targets.is_empty());
    m.styles.retain(|s| !gone.contains(&s.target));
    Ok(())
}

// ---- set property ----------------------------------------------------------------------------

fn set_property(m: &mut Usecase, id: ElementId, key: &str, v: &PropValue) -> Res {
    match m.find(id).ok_or(ModelError::UnknownElement)? {
        Found::Entity(e) => {
            let eid = e.id.clone();
            set_entity_prop(m, &eid, key, v)
        }
        Found::Boundary(b) => {
            let bid = b.id.clone();
            set_boundary_prop(m, &bid, key, v)
        }
        Found::Note(_) => {
            let i = m.notes.iter().position(|n| n.eid == id).ok_or(ModelError::UnknownElement)?;
            set_note_prop(m, i, key, v)
        }
        Found::Json(_) => {
            let i = m.jsons.iter().position(|j| j.eid == id).ok_or(ModelError::UnknownElement)?;
            set_json_prop(m, i, key, v)
        }
        Found::Rel(_) => {
            let i = m.rels.iter().position(|r| r.eid == id).ok_or(ModelError::UnknownElement)?;
            set_rel_prop(m, i, key, v, false)
        }
    }
}

/// Rename an id everywhere it is used.
fn rename(m: &mut Usecase, old: &str, new: &str) {
    let entries = std::mem::take(&mut m.entities);
    for (k, mut e) in entries {
        if k == old {
            e.id = new.to_string();
            if e.generated {
                e.generated = false;
            }
            m.entities.insert(new.to_string(), e);
        } else {
            if e.parent.as_deref() == Some(old) {
                e.parent = Some(new.to_string());
            }
            m.entities.insert(k, e);
        }
    }
    for b in m.boundaries.iter_mut().filter(|b| b.id == old) {
        b.id = new.to_string();
        b.generated = false;
    }
    m.jsons.iter_mut().filter(|j| j.id == old).for_each(|j| j.id = new.to_string());
    for r in &mut m.rels {
        if r.from == old {
            r.from = new.to_string();
        }
        if r.to == old {
            r.to = new.to_string();
        }
        if r.id.as_deref() == Some(old) {
            r.id = Some(new.to_string());
        }
    }
    m.notes.iter_mut().filter(|n| n.target == old).for_each(|n| n.target = new.to_string());
    for a in &mut m.class_assigns {
        a.targets.iter_mut().filter(|t| *t == old).for_each(|t| *t = new.to_string());
    }
    m.styles.iter_mut().filter(|s| s.target == old).for_each(|s| s.target = new.to_string());
}

fn check_new_id(m: &Usecase, old: &str, new: &str) -> Res {
    if !valid_id(new) {
        return invalid("an id is letters, digits and `_` and not a Mermaid keyword");
    }
    if new != old && m.id_taken(new) {
        return invalid("that id is already used");
    }
    Ok(())
}

fn set_entity_prop(m: &mut Usecase, id: &str, key: &str, v: &PropValue) -> Res {
    if key == "id" {
        let new = text(v)?.trim().to_string();
        check_new_id(m, id, &new)?;
        if new != id {
            rename(m, id, &new);
        }
        return Ok(());
    }
    let e = m.entities.get_mut(id).ok_or(ModelError::UnknownElement)?;
    match key {
        "label" => {
            let l = new_label(&e.label, text(v)?);
            e.generated = e.generated && super::serialize::derive_id(&l.text) == e.id;
            e.label = l;
        }
        "markdown" => e.label = with_markdown(&e.label, flag(v)?),
        "variant" if e.kind == EKind::Actor => match text(v)? {
            "icon" => {
                if e.business {
                    return invalid("business actors use the normal or hollow figure");
                }
                e.actor_type = ActorType::Normal;
                e.icon.get_or_insert_with(|| "fa:user".to_string());
            }
            other => {
                let t = ActorType::parse(other).ok_or(ModelError::Invalid("unknown actor type".into()))?;
                if e.business && t == ActorType::Awesome {
                    return invalid("business actors use the normal or hollow figure");
                }
                e.actor_type = t;
                e.icon = None;
            }
        },
        "icon" if e.kind == EKind::Actor => {
            let t = text(v)?.trim();
            if t.is_empty() {
                e.icon = None;
            } else {
                if e.business {
                    return invalid("business actors use the normal or hollow figure");
                }
                e.actor_type = ActorType::Normal;
                e.icon = Some(t.to_string());
            }
        }
        "business" => {
            let on = flag(v)?;
            let bad = match e.kind {
                EKind::Actor => e.icon.is_some() || e.actor_type == ActorType::Awesome,
                EKind::UseCase => e.shape == Shape::Rect,
            };
            if on && bad {
                return invalid(match e.kind {
                    EKind::Actor => "business actors use the normal or hollow figure",
                    EKind::UseCase => "only ellipse use cases can be business use cases",
                });
            }
            e.business = on;
        }
        "shape" if e.kind == EKind::UseCase => match text(v)? {
            "ellipse" => e.shape = Shape::Ellipse,
            "rect" => {
                if e.business {
                    return invalid("only ellipse use cases can be business use cases");
                }
                e.shape = Shape::Rect;
                e.generated = false;
            }
            _ => return invalid("a use case is an ellipse or a rect"),
        },
        "stereotype" => e.stereotype = stereotype(v)?,
        "classes" => e.marks = class_list(v)?,
        // Properties of other element kinds arrive with copied property sets and are ignored.
        _ => {}
    }
    Ok(())
}

fn set_boundary_prop(m: &mut Usecase, id: &str, key: &str, v: &PropValue) -> Res {
    if key == "id" {
        let new = text(v)?.trim().to_string();
        check_new_id(m, id, &new)?;
        if new != id {
            rename(m, id, &new);
        }
        return Ok(());
    }
    let b = m.boundaries.iter_mut().find(|b| b.id == id).ok_or(ModelError::UnknownElement)?;
    match key {
        "label" | "title" => {
            let l = new_label(&b.label, text(v)?);
            b.generated = b.generated && super::serialize::derive_id(&l.text) == b.id;
            b.label = l;
        }
        "markdown" => b.label = with_markdown(&b.label, flag(v)?),
        "type" => {
            b.btype = BType::parse(text(v)?).ok_or(ModelError::Invalid("a boundary is a rect or a package".into()))?;
        }
        "classes" => b.marks = class_list(v)?,
        _ => {}
    }
    Ok(())
}

fn set_note_prop(m: &mut Usecase, i: usize, key: &str, v: &PropValue) -> Res {
    match key {
        "label" => m.notes[i].label = new_label(&m.notes[i].label, text(v)?),
        "markdown" => m.notes[i].label = with_markdown(&m.notes[i].label, flag(v)?),
        "target" => {
            let t = text(v)?.trim().to_string();
            if !m.entities.contains_key(&t) {
                return invalid("notes attach to actors and use cases");
            }
            m.notes[i].target = t;
        }
        _ => {}
    }
    Ok(())
}

fn set_json_prop(m: &mut Usecase, i: usize, key: &str, v: &PropValue) -> Res {
    match key {
        "id" => {
            let old = m.jsons[i].id.clone();
            let new = text(v)?.trim().to_string();
            check_new_id(m, &old, &new)?;
            if new != old {
                rename(m, &old, &new);
            }
        }
        "json" => {
            let raw = text(v)?.trim().to_string();
            json::parse_object(&raw).map_err(|e| ModelError::Invalid(format!("invalid JSON: {e}")))?;
            m.jsons[i].raw = raw;
        }
        "classes" => m.jsons[i].marks = class_list(v)?,
        _ => {}
    }
    Ok(())
}

// ---- relationships ---------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
enum End {
    Actor,
    UseCase,
    Json,
}

fn end_kind(m: &Usecase, id: &str) -> Res<End> {
    if let Some(e) = m.entities.get(id) {
        return Ok(match e.kind {
            EKind::Actor => End::Actor,
            EKind::UseCase => End::UseCase,
        });
    }
    if m.jsons.iter().any(|j| j.id == id) {
        return Ok(End::Json);
    }
    invalid("relationships connect actors, use cases and JSON tables")
}

fn check_rel(m: &Usecase, r: &Relation) -> Res {
    let (a, b) = (end_kind(m, &r.from)?, end_kind(m, &r.to)?);
    match r.kind {
        RelKind::Include | RelKind::Extend => {
            if a != End::UseCase || b != End::UseCase {
                return invalid("include and extend connect use cases");
            }
        }
        RelKind::Generalization => {
            if a == End::Json || a != b {
                return invalid("generalization connects two actors or two use cases");
            }
        }
        RelKind::Association => {
            if (a == End::Json || b == End::Json)
                && !matches!(r.arrow, Arrow::Forward | Arrow::Back | Arrow::Line)
            {
                return invalid("JSON tables take plain associations: -->, <-- or --");
            }
        }
    }
    Ok(())
}

fn set_rel_prop(m: &mut Usecase, i: usize, key: &str, v: &PropValue, lenient: bool) -> Res {
    if key == "id" {
        let new = text(v)?.trim().to_string();
        let old = m.rels[i].id.clone();
        if new.is_empty() {
            if m.rels[i].anim != Anim::None && !lenient {
                return invalid("an animated relationship needs an id");
            }
            m.rels[i].id = None;
            m.rels[i].anim = Anim::None;
            return Ok(());
        }
        check_new_id(m, old.as_deref().unwrap_or(""), &new)?;
        match old {
            Some(o) if o != new => rename(m, &o, &new),
            Some(_) => {}
            None => m.rels[i].id = Some(new),
        }
        return Ok(());
    }
    let mut r = m.rels[i].clone();
    match key {
        "kind" => {
            r.kind = RelKind::parse(text(v)?).ok_or(ModelError::Invalid("unknown relationship kind".into()))?;
            if r.kind != RelKind::Association {
                r.arrow = Arrow::Forward;
                r.label = None;
                r.minlen = 1;
            }
        }
        "arrow" => {
            let a = Arrow::parse(text(v)?).ok_or(ModelError::Invalid("unknown marker".into()))?;
            if r.kind != RelKind::Association {
                if lenient {
                    return Ok(());
                }
                return invalid("only associations have markers");
            }
            r.arrow = a;
            if !a.has_length() {
                r.minlen = 1;
            }
        }
        "label" => {
            let t = text(v)?;
            let markdown = r.label.as_ref().is_some_and(|l| l.markdown);
            let applies = r.kind == RelKind::Association;
            if !t.is_empty() && !applies {
                if lenient {
                    return Ok(());
                }
                return invalid("only associations carry a label");
            }
            r.label = (!t.is_empty()).then(|| Label {
                text: raw_label(t, markdown),
                markdown,
            });
        }
        "markdown" => {
            let on = flag(v)?;
            if let Some(l) = &r.label {
                r.label = Some(with_markdown(l, on));
            }
        }
        "min_len" => {
            let n = match v {
                PropValue::Int(n) => *n,
                PropValue::Num(n) => *n as i64,
                _ => return invalid("expected a number"),
            };
            if r.kind == RelKind::Association && r.arrow.has_length() {
                r.minlen = n.clamp(1, 20) as u32;
            } else if !lenient && n != 1 {
                return invalid("this relationship has a fixed length");
            }
        }
        "animation" => {
            let a = Anim::parse(text(v)?).ok_or(ModelError::Invalid("unknown animation".into()))?;
            if a != Anim::None && r.id.is_none() {
                if lenient {
                    return Ok(());
                }
                return invalid("name the relationship (give it an id) before animating it");
            }
            r.anim = a;
        }
        _ => return Ok(()),
    }
    check_rel(m, &r)?;
    m.rels[i] = r;
    Ok(())
}

fn endpoint(m: &Usecase, id: ElementId) -> Res<String> {
    match m.find(id) {
        Some(Found::Entity(e)) => Ok(e.id.clone()),
        Some(Found::Json(j)) => Ok(j.id.clone()),
        Some(_) => invalid("relationships connect actors, use cases and JSON tables"),
        None => Err(ModelError::UnknownElement),
    }
}

fn connect(m: &mut Usecase, from: ElementId, to: ElementId, props: &[(String, PropValue)]) -> Res {
    let (a, b) = (endpoint(m, from)?, endpoint(m, to)?);
    let (eid, ord) = m.next_counters();
    m.rels.push(Relation {
        id: None,
        from: a,
        to: b,
        kind: RelKind::Association,
        arrow: Arrow::Forward,
        label: None,
        minlen: 1,
        anim: Anim::None,
        stmt: 0..0,
        op: 0..0,
        from_span: 0..0,
        to_span: 0..0,
        from_decl: false,
        to_decl: false,
        id_span: None,
        eid: ElementId(eid),
        ord,
    });
    let i = m.rels.len() - 1;
    // Kind first, then id (so animation can follow), then the rest.
    let rank = |k: &str| match k {
        "kind" => 0,
        "id" => 1,
        _ => 2,
    };
    let mut sorted: Vec<&(String, PropValue)> = props.iter().collect();
    sorted.sort_by_key(|(k, _)| rank(k));
    for (key, v) in sorted {
        if key == "id" && text(v).is_ok_and(|t| t.is_empty() || m.id_taken(t.trim())) {
            continue;
        }
        set_rel_prop(m, i, key, v, true)?;
    }
    check_rel(m, &m.rels[i].clone())
}

fn reconnect(m: &mut Usecase, edge: ElementId, end: alp_core::EdgeEnd, to: ElementId) -> Res {
    let i = m.rels.iter().position(|r| r.eid == edge).ok_or(ModelError::UnknownElement)?;
    let id = endpoint(m, to)?;
    let mut r = m.rels[i].clone();
    match end {
        alp_core::EdgeEnd::From => r.from = id,
        alp_core::EdgeEnd::To => r.to = id,
    }
    check_rel(m, &r)?;
    m.rels[i] = r;
    Ok(())
}

fn reparent(m: &mut Usecase, ids: &[ElementId], parent: Option<ElementId>) -> Res {
    let target = match parent {
        None => None,
        Some(p) => match m.find(p) {
            Some(Found::Boundary(b)) => Some(b.id.clone()),
            Some(_) => return invalid("only a system boundary can hold elements"),
            None => return Err(ModelError::UnknownElement),
        },
    };
    let mut names = Vec::new();
    for id in ids {
        match m.find(*id).ok_or(ModelError::UnknownElement)? {
            Found::Entity(e) => names.push(e.id.clone()),
            _ => return invalid("system boundaries hold actors and use cases only"),
        }
    }
    for n in names {
        if let Some(e) = m.entities.get_mut(&n) {
            e.parent = target.clone();
        }
    }
    Ok(())
}

fn set_diagram(m: &mut Usecase, key: &str, v: &PropValue) -> Res {
    match key {
        "direction" => {
            m.direction = Some(
                Dir::parse(text(v)?).ok_or(ModelError::Invalid("direction is TB, TD, BT, LR or RL".into()))?,
            );
        }
        "acc_title" | "acc_descr" => {
            let t = text(v)?.trim().to_string();
            let acc = (!t.is_empty()).then(|| super::model::Acc {
                block: key == "acc_descr" && t.contains('\n'),
                text: t,
                stmt: 0..0,
            });
            if key == "acc_title" {
                m.acc_title = acc;
            } else {
                m.acc_descr = acc;
            }
        }
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

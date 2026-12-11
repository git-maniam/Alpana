//! Reading and writing element properties (the inspector's and the palette's vocabulary).
//!
//! Class: `id`, `label`, `generic`, `annotation`, `members`, `classes`.
//! Namespace: `id`, `label`. Note: `label` (its text), `target`.
//! Relation: `label`, `line`, `start_marker`, `end_marker`, `kind`, `two_way`, `card_from`,
//! `card_to`. Markers are `none`, `inherit`, `compose`, `aggregate`, `depend` or `lollipop`.

use super::lex::{annotation_text, is_valid_id};
use super::model::{ClassDiagram, CssClass, End, Line, Relation, RESERVED};
use alp_core::model::{ModelError, PropValue};
use alp_core::ElementId;

fn invalid<T>(msg: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(msg.to_owned()))
}

/// The named relation styles: (name, line, left end, right end). The ends are the palette's
/// orientation (diamonds at the source, triangles and arrows at the target).
pub const KINDS: &[(&str, Line, End, End)] = &[
    ("inheritance", Line::Solid, End::None, End::Inherit),
    ("composition", Line::Solid, End::Compose, End::None),
    ("aggregation", Line::Solid, End::Aggregate, End::None),
    ("association", Line::Solid, End::None, End::Depend),
    ("link", Line::Solid, End::None, End::None),
    ("dependency", Line::Dashed, End::None, End::Depend),
    ("realization", Line::Dashed, End::None, End::Inherit),
    ("dashed-link", Line::Dashed, End::None, End::None),
    ("lollipop", Line::Solid, End::None, End::Lollipop),
];

/// The kind name of a relation, in either orientation; `custom` for anything else.
pub fn kind_name(r: &Relation) -> &'static str {
    KINDS
        .iter()
        .find(|(_, line, l, rt)| {
            *line == r.line && ((*l == r.left && *rt == r.right) || (*l == r.right && *rt == r.left))
        })
        .map_or("custom", |k| k.0)
}

/// Value of an element property.
pub fn property(m: &ClassDiagram, id: ElementId, key: &str) -> Option<PropValue> {
    let s = |v: &str| Some(PropValue::Str(v.to_owned()));
    if let Some(c) = m.class_by_eid(id) {
        return match key {
            "id" => s(&c.id),
            "label" => c.declared.then(|| PropValue::Str(c.display_name().to_owned())),
            "generic" => s(c.generic.as_deref().unwrap_or("")),
            "annotation" => s(c.annotations.first().map_or("", String::as_str)),
            "members" => s(&c.members.join("\n")),
            "classes" => s(&class_names(m, &c.id).join(" ")),
            _ => None,
        };
    }
    if let Some(n) = m.namespace_by_eid(id) {
        return match key {
            "id" => s(&n.id),
            "label" => s(n.label.as_deref().unwrap_or(&n.id)),
            _ => None,
        };
    }
    if let Some(n) = m.note_by_eid(id) {
        return match key {
            "label" => s(&n.text),
            "target" => s(n.target.as_deref().unwrap_or("")),
            _ => None,
        };
    }
    let r = m.relation_by_eid(id)?;
    match key {
        "label" => s(r.label.as_deref().unwrap_or("")),
        "line" => s(r.line.as_str()),
        "start_marker" => s(r.left.as_str()),
        "end_marker" => s(r.right.as_str()),
        "kind" => s(kind_name(r)),
        "two_way" => Some(PropValue::Bool(r.left != End::None && r.right != End::None)),
        "card_from" => s(r.card_from.as_deref().unwrap_or("")),
        "card_to" => s(r.card_to.as_deref().unwrap_or("")),
        _ => None,
    }
}

/// Style class names of a class: its `:::` mark, then the `cssClass` statements naming it.
fn class_names(m: &ClassDiagram, id: &str) -> Vec<String> {
    let mut out: Vec<String> = m.class(id).and_then(|c| c.mark.clone()).into_iter().collect();
    for cc in m.css_classes.iter().filter(|cc| cc.targets.iter().any(|t| t == id)) {
        if !out.contains(&cc.class) {
            out.push(cc.class.clone());
        }
    }
    out
}

fn text_of(value: &PropValue) -> Result<String, ModelError> {
    match value {
        PropValue::Str(s) => Ok(s.trim().to_owned()),
        PropValue::None => Ok(String::new()),
        _ => invalid("this field takes text"),
    }
}

fn single_line(s: &str, what: &str, banned: &[char]) -> Result<(), ModelError> {
    if s.contains(['\n', '\r']) || s.contains(banned) {
        return invalid(&format!("{what} cannot contain a line break or any of {banned:?}"));
    }
    Ok(())
}

/// Set property `key` of element `id`.
pub fn set_prop(
    m: &mut ClassDiagram,
    id: ElementId,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
    if m.class_by_eid(id).is_some() {
        return set_class(m, id, key, value);
    }
    if let Some(n) = m.namespace_by_eid(id) {
        let old = n.id.clone();
        return match key {
            "id" => rename_namespace(m, &old, &text_of(value)?),
            "label" => {
                let t = text_of(value)?;
                single_line(&t, "a namespace label", &['"'])?;
                if let Some(n) = m.namespaces.iter_mut().find(|n| n.eid == id) {
                    n.label = (!t.is_empty()).then_some(t);
                }
                Ok(())
            }
            _ => invalid("unknown namespace property"),
        };
    }
    if m.note_by_eid(id).is_some() {
        let t = text_of(value)?;
        let target = match key {
            "label" => {
                single_line(&t, "a note", &['"'])?;
                None
            }
            "target" => Some(t.clone()),
            _ => return invalid("unknown note property"),
        };
        if let Some(tg) = &target {
            if !tg.is_empty() && m.class(tg).is_none() {
                return invalid("a note can only be for an existing class");
            }
        }
        if let Some(n) = m.notes.iter_mut().find(|n| n.eid == id) {
            match target {
                Some(tg) => n.target = (!tg.is_empty()).then_some(tg),
                None => n.text = t,
            }
        }
        return Ok(());
    }
    if m.relation_by_eid(id).is_some() {
        return set_relation(m, id, key, value);
    }
    Err(ModelError::UnknownElement)
}

fn set_class(m: &mut ClassDiagram, eid: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
    let Some(i) = m.classes.iter().position(|c| c.eid == eid) else {
        return Err(ModelError::UnknownElement);
    };
    if key == "id" {
        let old = m.classes[i].id.clone();
        return rename_class(m, &old, &text_of(value)?);
    }
    if key == "classes" {
        return set_classes(m, i, &text_of(value)?);
    }
    let raw = match value {
        PropValue::Str(s) => s.clone(),
        PropValue::None => String::new(),
        _ => return invalid("this field takes text"),
    };
    let t = raw.trim().to_owned();
    let opt = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let c = &mut m.classes[i];
    match key {
        "label" => {
            single_line(&t, "a class label", &['"'])?;
            c.label = opt(&t);
        }
        "generic" => {
            single_line(&t, "a generic type", &[])?;
            if t.matches('~').count() % 2 != 0 {
                return invalid("`~` must come in pairs in a generic type");
            }
            c.generic = opt(&t);
        }
        "annotation" => {
            single_line(&t, "an annotation", &['<', '>'])?;
            match opt(&t) {
                None => c.annotations.clear(),
                Some(a) if c.annotations.is_empty() => c.annotations.push(a),
                Some(a) => c.annotations[0] = a,
            }
        }
        "members" => {
            let lines: Vec<String> = raw
                .lines()
                .map(|l| l.trim().to_owned())
                .filter(|l| !l.is_empty())
                .collect();
            if lines.iter().any(|l| annotation_text(l).is_some()) {
                return invalid("annotations are set with the annotation field, not as members");
            }
            c.members = lines;
        }
        _ => return invalid("unknown class property"),
    }
    Ok(())
}

fn set_classes(m: &mut ClassDiagram, i: usize, names: &str) -> Result<(), ModelError> {
    let words: Vec<&str> = names.split_whitespace().collect();
    if words.iter().any(|w| w.contains([',', '"', ';'])) {
        return invalid("class names cannot contain `,`, `\"` or `;`");
    }
    let id = m.classes[i].id.clone();
    for cc in &mut m.css_classes {
        cc.targets.retain(|t| *t != id);
    }
    m.css_classes.retain(|cc| !cc.targets.is_empty());
    m.classes[i].mark = words.first().map(|w| (*w).to_owned());
    for w in words.iter().skip(1) {
        match m.css_classes.iter_mut().find(|cc| cc.class == *w) {
            Some(cc) => cc.targets.push(id.clone()),
            None => m.css_classes.push(CssClass {
                targets: vec![id.clone()],
                class: (*w).to_owned(),
                stmt: 0..0,
            }),
        }
    }
    Ok(())
}

fn check_new_id(m: &ClassDiagram, old: &str, new: &str) -> Result<(), ModelError> {
    if !is_valid_id(new) {
        return invalid("an id cannot be empty or contain a backtick or a line break");
    }
    if RESERVED.contains(&new) {
        return invalid("that word starts a Mermaid statement and cannot be an id");
    }
    if new != old && m.id_taken(new) {
        return invalid("another class or namespace already has this id");
    }
    Ok(())
}

/// Rename a class everywhere it is mentioned.
pub fn rename_class(m: &mut ClassDiagram, old: &str, new: &str) -> Result<(), ModelError> {
    check_new_id(m, old, new)?;
    let swap = |s: &mut String| {
        if s == old {
            new.clone_into(s);
        }
    };
    for c in &mut m.classes {
        swap(&mut c.id);
    }
    for r in &mut m.relations {
        swap(&mut r.from);
        swap(&mut r.to);
    }
    for n in &mut m.notes {
        if n.target.as_deref() == Some(old) {
            n.target = Some(new.to_owned());
        }
    }
    for i in &mut m.interactions {
        swap(&mut i.target);
    }
    for s in &mut m.styles {
        swap(&mut s.target);
    }
    for cc in &mut m.css_classes {
        cc.targets.iter_mut().for_each(swap);
    }
    Ok(())
}

fn rename_namespace(m: &mut ClassDiagram, old: &str, new: &str) -> Result<(), ModelError> {
    check_new_id(m, old, new)?;
    let swap = |s: &mut Option<String>| {
        if s.as_deref() == Some(old) {
            *s = Some(new.to_owned());
        }
    };
    for n in &mut m.namespaces {
        if n.id == old {
            new.clone_into(&mut n.id);
        }
        swap(&mut n.parent);
    }
    for c in &mut m.classes {
        swap(&mut c.namespace);
    }
    for n in &mut m.notes {
        swap(&mut n.namespace);
    }
    Ok(())
}

fn set_relation(m: &mut ClassDiagram, eid: ElementId, key: &str, value: &PropValue) -> Result<(), ModelError> {
    let t = match key {
        "two_way" => String::new(),
        _ => text_of(value)?,
    };
    let Some(r) = m.relations.iter_mut().find(|r| r.eid == eid) else {
        return Err(ModelError::UnknownElement);
    };
    let opt = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let end = |s: &str| End::parse(s).ok_or_else(|| ModelError::Invalid(format!("unknown marker `{s}`")));
    match key {
        "label" => {
            single_line(&t, "a relation label", &[':'])?;
            r.label = opt(&t);
        }
        "card_from" | "card_to" => {
            single_line(&t, "a cardinality", &['"'])?;
            if key == "card_from" {
                r.card_from = opt(&t);
            } else {
                r.card_to = opt(&t);
            }
        }
        "line" => {
            r.line = match t.as_str() {
                "solid" => Line::Solid,
                "dashed" | "dotted" => Line::Dashed,
                _ => return invalid("a line is solid or dashed"),
            }
        }
        "start_marker" => r.left = end(&t)?,
        "end_marker" => r.right = end(&t)?,
        "kind" => {
            let Some((_, line, l, rt)) = KINDS.iter().find(|k| k.0 == t) else {
                return invalid("unknown relation kind");
            };
            (r.line, r.left, r.right) = (*line, *l, *rt);
        }
        "two_way" => match value {
            PropValue::Bool(true) => {
                if r.left == End::None {
                    r.left = r.right;
                }
                if r.right == End::None {
                    r.right = r.left;
                }
            }
            PropValue::Bool(false) => {
                if r.right == End::None {
                    r.right = r.left;
                }
                r.left = End::None;
            }
            _ => return invalid("two_way is on or off"),
        },
        _ => return invalid("unknown relation property"),
    }
    Ok(())
}

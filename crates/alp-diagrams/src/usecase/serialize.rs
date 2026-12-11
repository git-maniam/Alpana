//! The canonical serializer (spec §10.2): `direction`, accessibility, actors, top-level use
//! cases, boundaries with their members, notes, JSON tables, relationships, animation, styling.
//! Four-space indent. The same helpers write the pieces the edit planner replaces in place.

use super::doc::Usecase;
use super::model::{
    Anim, Arrow, BType, Boundary, EKind, Entity, Json, Label, Note, RelKind, Relation, Shape,
};
use alp_core::SerializeStyle;

/// The id Mermaid derives from a string label: every non-word character becomes `_` (one per
/// UTF-16 code unit, as in JavaScript).
pub fn derive_id(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for c in label.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            (0..c.len_utf16()).for_each(|_| out.push('_'));
        }
    }
    out
}

/// A string literal for `text`: double quotes, single quotes when the text holds a double quote,
/// and `#quot;` when it holds both.
pub fn quote(text: &str) -> String {
    if !text.contains('"') {
        format!("\"{text}\"")
    } else if !text.contains('\'') {
        format!("'{text}'")
    } else {
        format!("\"{}\"", text.replace('"', "#quot;"))
    }
}

/// A label as a string literal: `"text"` or ``"`markdown`"``.
pub fn quote_label(l: &Label) -> String {
    if l.markdown {
        format!("\"`{}`\"", l.text)
    } else {
        quote(&l.text)
    }
}

fn meta(props: &[String]) -> String {
    if props.is_empty() {
        String::new()
    } else {
        format!("@{{ {} }}", props.join(", "))
    }
}

fn marks(m: &[String]) -> String {
    if m.is_empty() {
        String::new()
    } else {
        format!(":::{}", m.join(","))
    }
}

/// True when the entity can be written as a bare string (`"Reset password"`).
pub fn string_form(e: &Entity) -> bool {
    e.generated
        && e.shape == Shape::Ellipse
        && !e.label.text.is_empty()
        && derive_id(&e.label.text) == e.id
}

/// The name group of an entity: id (or string), label, metadata, stereotype, `:::` marks.
pub fn entity_name(e: &Entity) -> String {
    let mut out = String::new();
    if string_form(e) {
        out.push_str(&quote_label(&e.label));
    } else {
        out.push_str(&e.id);
        match e.shape {
            Shape::Rect => {
                out.push('[');
                out.push_str(&quote_label(&e.label));
                out.push(']');
            }
            Shape::Ellipse => {
                if e.label.markdown || e.label.text != e.id {
                    out.push('(');
                    out.push_str(&quote_label(&e.label));
                    out.push(')');
                }
            }
        }
    }
    let mut props = Vec::new();
    if e.kind == EKind::Actor {
        if e.actor_type != super::model::ActorType::Normal {
            props.push(format!("type: {}", e.actor_type.as_str()));
        }
        if let Some(icon) = &e.icon {
            props.push(format!("icon: {}", quote(icon)));
        }
    }
    if e.business {
        props.push("business: true".to_string());
    }
    out.push_str(&meta(&props));
    if let Some(st) = &e.stereotype {
        out.push_str(&format!(" <<{st}>>"));
    }
    out.push_str(&marks(&e.marks));
    out
}

/// The whole declaration line of an entity, without indentation.
pub fn entity_line(e: &Entity) -> String {
    match e.kind {
        EKind::Actor => format!("actor {}", entity_name(e)),
        EKind::UseCase => entity_name(e),
    }
}

/// The name group in a boundary header.
pub fn boundary_name(b: &Boundary) -> String {
    let mut out = if b.generated && !b.label.text.is_empty() && derive_id(&b.label.text) == b.id {
        quote_label(&b.label)
    } else if b.label.markdown || b.label.text != b.id {
        format!("{}[{}]", b.id, quote_label(&b.label))
    } else {
        b.id.clone()
    };
    if b.btype == BType::Package {
        out.push_str("@{ type: package }");
    }
    out.push_str(&marks(&b.marks));
    out
}

/// `systemBoundary ...`.
pub fn boundary_header(b: &Boundary) -> String {
    format!("systemBoundary {}", boundary_name(b))
}

/// `note for Target "text"`.
pub fn note_line(n: &Note) -> String {
    format!("note for {} {}", n.target, quote_label(&n.label))
}

/// `json Id@{...}:::marks`.
pub fn json_line(j: &Json) -> String {
    format!("json {}@{}{}", j.id, j.raw, marks(&j.marks))
}

fn dashes(minlen: u32) -> String {
    "-".repeat(minlen.max(1) as usize + 1)
}

/// The operator of a relationship, with its edge id and label: `--->`, `opens@-- "x" --->`,
/// `..> : include`.
pub fn rel_op(r: &Relation) -> String {
    let id = r.id.as_ref().map(|i| format!("{i}@")).unwrap_or_default();
    let body = match r.kind {
        RelKind::Include => "..> : include".to_string(),
        RelKind::Extend => "..> : extend".to_string(),
        RelKind::Generalization => "--|>".to_string(),
        RelKind::Association => match &r.label {
            None => match r.arrow {
                Arrow::Forward => format!("{}>", dashes(r.minlen)),
                Arrow::Back => format!("<{}", dashes(r.minlen)),
                Arrow::Line => dashes(r.minlen),
                Arrow::CircleEnd => "--o".to_string(),
                Arrow::CrossEnd => "--x".to_string(),
                Arrow::CircleStart => "o--".to_string(),
                Arrow::CrossStart => "x--".to_string(),
            },
            Some(l) => {
                let q = quote_label(l);
                match r.arrow {
                    Arrow::Forward => format!("-- {q} {}>", dashes(r.minlen)),
                    Arrow::Line => format!("-- {q} {}", dashes(r.minlen)),
                    Arrow::CircleEnd => format!("-- {q} --o"),
                    Arrow::CrossEnd => format!("-- {q} --x"),
                    Arrow::Back => format!("<-- {q} {}", dashes(r.minlen)),
                    Arrow::CircleStart => format!("o-- {q} --"),
                    Arrow::CrossStart => format!("x-- {q} --"),
                }
            }
        },
    };
    format!("{id}{body}")
}

/// `From op To`.
pub fn rel_line(r: &Relation) -> String {
    format!("{} {} {}", r.from, rel_op(r), r.to)
}

/// `e1@{ animation: fast }` for an animated edge with an id.
pub fn anim_line(r: &Relation) -> Option<String> {
    let id = r.id.as_ref()?;
    match r.anim {
        Anim::None => None,
        Anim::On => Some(format!("{id}@{{ animate: true }}")),
        Anim::Fast => Some(format!("{id}@{{ animation: fast }}")),
        Anim::Slow => Some(format!("{id}@{{ animation: slow }}")),
    }
}

/// Canonical text of the whole diagram.
pub fn serialize(m: &Usecase, style: &SerializeStyle) -> String {
    let ind = " ".repeat(style.indent);
    let mut out = vec!["usecase-beta".to_string()];
    if let Some(d) = m.direction {
        out.push(format!("direction {}", d.as_str()));
    }
    if let Some(a) = &m.acc_title {
        out.push(format!("accTitle: {}", a.text));
    }
    if let Some(a) = &m.acc_descr {
        if a.block {
            out.push(format!("accDescr {{\n{}\n}}", a.text));
        } else {
            out.push(format!("accDescr: {}", a.text));
        }
    }
    let top = |e: &&Entity| e.parent.as_ref().is_none_or(|p| !m.boundaries.iter().any(|b| &b.id == p));
    for e in m.entities.values().filter(top).filter(|e| e.kind == EKind::Actor) {
        out.push(entity_line(e));
    }
    for e in m.entities.values().filter(top).filter(|e| e.kind == EKind::UseCase) {
        out.push(entity_line(e));
    }
    for b in &m.boundaries {
        out.push(boundary_header(b));
        for e in m.members(&b.id) {
            out.push(format!("{ind}{}", entity_line(e)));
        }
        out.push("end".to_string());
    }
    out.extend(m.notes.iter().map(note_line));
    out.extend(m.jsons.iter().map(json_line));
    out.extend(m.rels.iter().map(rel_line));
    out.extend(m.rels.iter().filter_map(anim_line));
    for d in &m.class_defs {
        out.push(format!("classDef {} {}", d.names.join(","), d.css));
    }
    for a in &m.class_assigns {
        out.push(format!("class {} {}", a.targets.join(","), a.classes.join(",")));
    }
    for s in &m.styles {
        out.push(format!("style {} {}", s.target, s.css));
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

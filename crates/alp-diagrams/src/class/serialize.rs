//! Canonical serializer (spec §10.2): the same model always gives the same text.
//!
//! Order: header, `direction`, namespaces with their classes, top-level classes (block form when
//! they have members or an annotation), relations, notes, interactions, `classDef`/`cssClass`/
//! `style`, then verbatim statements. Classes that are only mentioned by a relation or a note
//! are not declared. A namespace with nothing inside is not written (Mermaid rejects it).
//!
//! The formatting helpers are `pub(super)` so the edit planner writes new statements with the
//! same code.

use super::lex::{fmt_id, op_text};
use super::model::{Class, ClassDiagram, Namespace, Note, Relation};
use alp_core::model::SerializeStyle;
use alp_mermaid_common::styling::{write_class_def, write_css_class, write_style};

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(m: &ClassDiagram, style: &SerializeStyle) -> String {
    let mut out = String::new();
    let mut line = |level: usize, text: &str| {
        let mut parts = text.split('\n');
        if let Some(first) = parts.next() {
            out.push_str(&" ".repeat(level * style.indent));
            out.push_str(first);
            out.push('\n');
        }
        let rest: Vec<&str> = parts.collect();
        for (i, p) in rest.iter().enumerate() {
            let inner = i + 1 < rest.len();
            out.push_str(&" ".repeat((level + usize::from(inner)) * style.indent));
            out.push_str(p);
            out.push('\n');
        }
    };
    line(0, &m.header);
    if let Some(d) = m.direction {
        line(1, &format!("direction {}", d.as_str()));
    }
    for n in m.namespaces.iter().filter(|n| n.parent.is_none()) {
        scope_ns(m, n, 1, &mut line);
    }
    for c in m.classes.iter().filter(|c| c.namespace.is_none() && c.is_emitted()) {
        class_lines(c, 1, &mut line);
    }
    for r in &m.relations {
        line(1, &relation_text(r));
    }
    for n in m.notes.iter().filter(|n| n.namespace.is_none()) {
        line(1, &note_text(n));
    }
    for i in &m.interactions {
        line(1, &format!("{} {} {}", i.keyword, fmt_id(&i.target), i.rest));
    }
    for d in &m.class_defs {
        let names: Vec<&str> = d.names.iter().map(String::as_str).collect();
        line(1, &write_class_def(&names, &d.css));
    }
    for c in &m.css_classes {
        let targets: Vec<&str> = c.targets.iter().map(String::as_str).collect();
        line(1, &write_css_class(&targets, &c.class));
    }
    for s in &m.styles {
        line(1, &write_style(&fmt_id(&s.target), &s.css));
    }
    for p in &m.passthrough {
        line(1, &p.text);
    }
    out
}

/// True when the namespace has a class or a note inside it or inside a namespace nested in it.
pub(super) fn ns_nonempty(m: &ClassDiagram, n: &Namespace) -> bool {
    let mut stack = vec![n.id.as_str()];
    let mut seen = 0usize;
    while let Some(id) = stack.pop() {
        seen += 1;
        if seen > m.namespaces.len() + 1 {
            break;
        }
        if m.classes.iter().any(|c| c.namespace.as_deref() == Some(id))
            || m.notes.iter().any(|x| x.namespace.as_deref() == Some(id))
        {
            return true;
        }
        stack.extend(
            m.namespaces
                .iter()
                .filter(|c| c.parent.as_deref() == Some(id))
                .map(|c| c.id.as_str()),
        );
    }
    false
}

enum Act<'a> {
    Ns(&'a Namespace, usize),
    Close(usize),
    Class(&'a Class, usize),
    Note(&'a Note, usize),
}

/// One top-level namespace with everything inside it, written without recursion.
fn scope_ns(m: &ClassDiagram, top: &Namespace, level: usize, line: &mut dyn FnMut(usize, &str)) {
    let mut stack = vec![Act::Ns(top, level)];
    while let Some(act) = stack.pop() {
        match act {
            Act::Close(l) => line(l, "}"),
            Act::Class(c, l) => class_lines(c, l, line),
            Act::Note(x, l) => line(l, &note_text(x)),
            Act::Ns(n, l) => {
                if !ns_nonempty(m, n) {
                    continue;
                }
                line(l, &namespace_header(n));
                stack.push(Act::Close(l));
                let id = Some(n.id.as_str());
                let mut items: Vec<(u32, Act)> = Vec::new();
                let inner = l + 1;
                items.extend(m.classes.iter().filter(|c| c.namespace.as_deref() == id).map(|c| (c.seq, Act::Class(c, inner))));
                items.extend(m.notes.iter().filter(|x| x.namespace.as_deref() == id).map(|x| (x.seq, Act::Note(x, inner))));
                items.extend(m.namespaces.iter().filter(|c| c.parent.as_deref() == id).map(|c| (c.seq, Act::Ns(c, inner))));
                items.sort_by_key(|(s, _)| *s);
                stack.extend(items.into_iter().rev().map(|(_, a)| a));
            }
        }
    }
}


/// `namespace Id["label"] {`
pub(super) fn namespace_header(n: &Namespace) -> String {
    let label = n.label.as_ref().map(|l| format!("[\"{l}\"]")).unwrap_or_default();
    format!("namespace {}{label} {{", fmt_id(&n.id))
}

/// The head of a class statement: `class A~T~["label"]:::c`.
pub(super) fn class_head(c: &Class) -> String {
    let mut s = format!("class {}", fmt_id(&c.id));
    if let Some(g) = &c.generic {
        s.push_str(&format!("~{g}~"));
    }
    if let Some(l) = &c.label {
        s.push_str(&format!("[\"{l}\"]"));
    }
    if let Some(m) = &c.mark {
        s.push_str(&format!(":::{m}"));
    }
    s
}

/// True when a member can be written inside `{ }`.
pub(super) fn block_safe(member: &str) -> bool {
    !member.contains(['{', '}', '\n'])
}

/// Lines of one class declaration (no indentation, `\n` never inside a line).
pub(super) fn class_lines(c: &Class, level: usize, line: &mut dyn FnMut(usize, &str)) {
    let (inside, outside): (Vec<&String>, Vec<&String>) = c.members.iter().partition(|m| block_safe(m));
    if c.annotations.is_empty() && inside.is_empty() {
        line(level, &class_head(c));
    } else {
        line(level, &format!("{} {{", class_head(c)));
        for a in &c.annotations {
            line(level + 1, &format!("<<{a}>>"));
        }
        for m in inside {
            line(level + 1, m);
        }
        line(level, "}");
    }
    for m in outside {
        line(level, &format!("{} : {m}", fmt_id(&c.id)));
    }
}

/// `A "1" <|-- "*" B : label`
pub(super) fn relation_text(r: &Relation) -> String {
    let mut s = fmt_id(&r.from);
    if let Some(c) = &r.card_from {
        s.push_str(&format!(" \"{c}\""));
    }
    s.push(' ');
    s.push_str(&op_text(r.left, r.line, r.right));
    s.push(' ');
    if let Some(c) = &r.card_to {
        s.push_str(&format!("\"{c}\" "));
    }
    s.push_str(&fmt_id(&r.to));
    if let Some(l) = &r.label {
        s.push_str(&format!(" : {l}"));
    }
    s
}

/// `note "text"` or `note for A "text"`.
pub(super) fn note_text(n: &Note) -> String {
    match &n.target {
        Some(t) => format!("note for {} \"{}\"", fmt_id(t), n.text),
        None => format!("note \"{}\"", n.text),
    }
}

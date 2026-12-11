//! The canonical Sequence serializer (spec §10.2): the statements in order, four-space indent
//! per nesting level, one statement per line. Duplicate declarations of a participant collapse
//! into the first one; implicit participants stay implicit.

use super::model::{Decl, Item, ItemKind, Message, Note, Participant, Sequence};
use alp_core::model::SerializeStyle;
use std::collections::HashSet;

/// `participant X@{ "type": "queue" } as Alias` (with `create ` in front when asked).
pub fn decl_text(p: &Participant, create: bool) -> String {
    let mut s = String::new();
    if create {
        s.push_str("create ");
    }
    s.push_str(if p.actor { "actor " } else { "participant " });
    s.push_str(&p.id);
    if let Some(t) = &p.ptype {
        s.push_str(&format!("@{{ \"type\": \"{}\" }}", t.replace('"', "")));
    }
    if let Some(a) = &p.alias {
        s.push_str(" as ");
        s.push_str(a);
    }
    s
}

/// `A->>+B: text`.
pub fn message_text(m: &Message, from: &str, to: &str) -> String {
    let mut s = String::new();
    s.push_str(from);
    if m.from_c {
        s.push_str("()");
    }
    s.push_str(m.arrow.token);
    s.push_str(m.act.text());
    if m.to_c {
        s.push_str("()");
    }
    s.push_str(to);
    s.push(':');
    if !m.text.is_empty() {
        s.push(' ');
        s.push_str(&m.text);
    }
    s
}

/// `Note over A,B: text`.
pub fn note_text(n: &Note, id1: &str, id2: Option<&str>) -> String {
    let mut s = format!("Note {} {}", n.place.text(), id1);
    if let Some(b) = id2 {
        s.push(',');
        s.push_str(b);
    }
    s.push(':');
    if !n.text.is_empty() {
        s.push(' ');
        s.push_str(&n.text);
    }
    s
}

/// A keyword and its text: `loop Every minute`.
pub fn kw_text(kw: &str, text: &str) -> String {
    if text.is_empty() {
        kw.to_owned()
    } else {
        format!("{kw} {text}")
    }
}

/// The text of `box [color] [label]`.
pub fn box_text(color: Option<&str>, label: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(c) = color.filter(|c| !c.is_empty()) {
        parts.push(c);
    }
    if !label.is_empty() {
        parts.push(label);
    }
    kw_text("box", &parts.join(" "))
}

/// The lines one item serializes to (without indentation), `seen` tracking declared participants.
pub fn item_lines(m: &Sequence, it: &Item, seen: &mut HashSet<usize>) -> Vec<String> {
    let id = |p: usize| m.participants.get(p).map_or("", |x| x.id.as_str());
    match &it.kind {
        ItemKind::Decl(Decl { p, .. }) => match m.participants.get(*p) {
            Some(part) if seen.insert(*p) => vec![decl_text(part, false)],
            _ => Vec::new(),
        },
        ItemKind::Create(Decl { p, .. }) => match m.participants.get(*p) {
            Some(part) => {
                seen.insert(*p);
                vec![decl_text(part, true)]
            }
            None => Vec::new(),
        },
        ItemKind::Destroy { p, .. } => vec![format!("destroy {}", id(*p))],
        ItemKind::BoxOpen(b) => match m.boxes.get(*b) {
            Some(bd) => vec![box_text(bd.color.as_deref(), &bd.label)],
            None => Vec::new(),
        },
        ItemKind::BoxClose | ItemKind::Close => vec!["end".to_owned()],
        ItemKind::Message(msg) => vec![message_text(msg, id(msg.from), id(msg.to))],
        ItemKind::Note(n) => vec![note_text(n, id(n.p1), n.p2.map(id))],
        ItemKind::Activate { p, .. } => vec![format!("activate {}", id(*p))],
        ItemKind::Deactivate { p, .. } => vec![format!("deactivate {}", id(*p))],
        ItemKind::Open(f) => vec![kw_text(f.kind, &f.label)],
        ItemKind::Branch(b) => vec![kw_text(b.word, &b.label)],
        ItemKind::Autonumber(args) => vec![kw_text("autonumber", &args.join(" "))],
        ItemKind::Raw(r) => r.lines.clone(),
    }
}

/// Canonical text of the body.
pub fn serialize(m: &Sequence, style: &SerializeStyle) -> String {
    let pad = " ".repeat(style.indent.max(1));
    let mut out = String::from("sequenceDiagram\n");
    let mut depth = 0usize;
    let mut seen: HashSet<usize> = HashSet::new();
    for it in &m.items {
        if matches!(it.kind, ItemKind::Close | ItemKind::BoxClose) {
            depth = depth.saturating_sub(1);
        }
        let level = match it.kind {
            ItemKind::Branch(_) => depth.saturating_sub(1),
            _ => depth,
        };
        for (i, line) in item_lines(m, it, &mut seen).iter().enumerate() {
            out.push_str(&pad.repeat(level + 1));
            if i > 0 {
                out.push_str(&pad);
            }
            out.push_str(line);
            out.push('\n');
        }
        if matches!(it.kind, ItemKind::Open(_) | ItemKind::BoxOpen(_)) {
            depth += 1;
        }
    }
    out
}

//! Canonical serializer (spec §10.2, §12.26): the same model always gives the same text.
//!
//! Order: `entity` statements, frames (source order is timeline order), `data` blocks, then
//! `note` and `gwt` statements, then anything that did not parse. Statements are indented one
//! level; the closing `}` of a block is at the start of its line, as Mermaid requires. Each frame
//! keeps its own keyword and type words (a file may mix `tf` and `timeframe`); new frames follow
//! the notation of the file. The helpers are `pub(super)` so the planner writes new statements
//! with the same code.

use super::model::{DataBlock, EventModeling, Frame, Other};
use alp_core::model::SerializeStyle;

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(m: &EventModeling, style: &SerializeStyle) -> String {
    let indent = " ".repeat(style.indent.max(1));
    let mut out = String::from("eventmodeling\n");
    let other = |out: &mut String, want: &dyn Fn(&Other) -> bool| {
        for p in m.other.iter().filter(|p| want(&p.kind)) {
            for (i, l) in p.lines.iter().enumerate() {
                if i == 0 {
                    out.push_str(&indent);
                }
                out.push_str(l);
                out.push('\n');
            }
        }
    };
    other(&mut out, &|k| *k == Other::Entity);
    for f in &m.frames {
        out.push_str(&indent);
        out.push_str(&frame_line(f));
        out.push('\n');
    }
    for d in &m.data {
        for (i, l) in data_lines(d).iter().enumerate() {
            if i == 0 {
                out.push_str(&indent);
            }
            out.push_str(l);
            out.push('\n');
        }
    }
    other(&mut out, &|k| matches!(k, Other::Note | Other::Gwt));
    other(&mut out, &|k| *k == Other::Error);
    out
}

/// The text of the inline data of `f`, with its type prefix.
pub(super) fn inline_text(ty: Option<&str>, value: &str) -> String {
    match ty {
        Some(t) => format!("`{t}`{value}"),
        None => value.to_owned(),
    }
}

/// A frame as one line, without indentation.
pub(super) fn frame_line(f: &Frame) -> String {
    let mut s = format!("{} {} {} {}", f.kw, f.number, f.ty_word, f.entity);
    for r in &f.refs {
        s.push_str(" ->> ");
        s.push_str(&r.number);
    }
    if let Some(d) = &f.data_ref {
        s.push_str(" [[");
        s.push_str(&d.name);
        s.push_str("]]");
    }
    if let Some(i) = &f.inline {
        s.push(' ');
        s.push_str(&inline_text(i.ty.as_deref(), &i.value));
    }
    s
}

/// The head of a data block: `data Name {` or ``data Name `json` {``.
pub(super) fn data_head(name: &str, ty: Option<&str>) -> String {
    match ty {
        Some(t) => format!("data {name} `{t}` {{"),
        None => format!("data {name} {{"),
    }
}

/// A data block: head, body lines as written, `}`.
pub(super) fn data_lines(d: &DataBlock) -> Vec<String> {
    let mut v = vec![data_head(&d.name, d.ty.as_deref())];
    if !d.body.is_empty() {
        v.extend(d.body.split('\n').map(str::to_owned));
    }
    v.push("}".to_owned());
    v
}

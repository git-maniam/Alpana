//! The canonical GitGraph text: the header as written, then every statement on its own line,
//! four spaces in, attributes in a fixed order (commit: id, msg, type, tag; merge: id, tag,
//! type; cherry-pick: id, parent, tag), strings in double quotes. Comments, `title` and
//! accessibility lines keep their place; a trailing comment stays on its line.

use super::model::{Attr, Body, Cmd, GitGraph, Kw, Stmt};
use super::syntax::{attr_text, name_text};
use alp_core::model::SerializeStyle;

/// The attribute keys of `kw` in canonical order.
fn order(kw: Kw) -> &'static [&'static str] {
    match kw {
        Kw::Commit => &["id", "msg", "type", "tag"],
        Kw::Merge => &["id", "tag", "type"],
        Kw::CherryPick => &["id", "parent", "tag"],
        Kw::Branch => &["order"],
        Kw::Checkout | Kw::Switch => &[],
    }
}

/// The attributes that count: the last of each single-valued key, every tag.
fn effective(cmd: &Cmd) -> Vec<&Attr> {
    let mut out = Vec::new();
    for key in order(cmd.kw) {
        if *key == "tag" {
            out.extend(cmd.attrs.iter().filter(|a| a.key == "tag"));
        } else if let Some(a) = cmd.attrs.iter().rev().find(|a| a.key == *key) {
            out.push(a);
        }
    }
    out
}

/// The canonical text of a statement (no indentation, no trailing comment).
pub fn cmd_text(cmd: &Cmd) -> String {
    let mut s = cmd.kw.word().to_owned();
    if let Some(n) = &cmd.name {
        s.push(' ');
        s.push_str(&name_text(&n.text));
    }
    for a in effective(cmd) {
        s.push(' ');
        s.push_str(&attr_text(a));
    }
    s
}

/// The lines of a statement without indentation, trailing comment included.
pub fn stmt_lines(s: &Stmt) -> Vec<String> {
    let mut lines = match &s.body {
        Body::Cmd(c) => vec![cmd_text(c)],
        Body::Comment(t) => vec![t.clone()],
        Body::Meta(ls) => ls.clone(),
    };
    if let (Some(t), Some(last)) = (&s.trail, lines.last_mut()) {
        last.push_str("  ");
        last.push_str(t);
    }
    lines
}

/// The canonical body.
pub fn serialize(m: &GitGraph, style: &SerializeStyle) -> String {
    let pad = " ".repeat(style.indent);
    let mut out = m.header.text();
    out.push('\n');
    for s in &m.stmts {
        for (i, l) in stmt_lines(s).iter().enumerate() {
            out.push_str(&pad);
            if i > 0 {
                out.push_str(&pad);
            }
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

//! The canonical ZenUML serializer (spec §10.2): the statements in order, four-space indent per
//! nesting level, one statement per line (a `@return` marker takes its own line). Expressions,
//! arguments and conditions are written as they are stored.

use super::model::{Assign, Decl, Item, ItemKind, Zenuml};
use alp_core::model::SerializeStyle;

fn assign_text(a: &Option<Assign>) -> String {
    match a {
        Some(Assign { ty: Some(t), var }) => format!("{t} {var} = "),
        Some(Assign { ty: None, var }) => format!("{var} = "),
        None => String::new(),
    }
}

fn parens(args: &Option<String>) -> String {
    args.as_ref().map_or_else(String::new, |a| format!("({a})"))
}

/// `@Annot <<x>> Name 120 as Alias #fff`.
pub fn decl_text(d: &Decl) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(a) = &d.annot {
        parts.push(format!("@{a}"));
    }
    if let Some(s) = &d.stereo {
        parts.push(s.clone());
    }
    parts.push(d.name.clone());
    if let Some(w) = &d.width {
        parts.push(w.clone());
    }
    if let Some(a) = &d.alias {
        parts.push(format!("as {a}"));
    }
    if let Some(c) = &d.color {
        parts.push(c.clone());
    }
    parts.join(" ")
}

/// The lines one item serializes to (without indentation).
pub fn item_lines(it: &Item) -> Vec<String> {
    match &it.kind {
        ItemKind::Title(t) if t.is_empty() => vec!["title".to_owned()],
        ItemKind::Title(t) => vec![format!("title {t}")],
        ItemKind::Decl(d) => vec![decl_text(d)],
        ItemKind::Sync(s) => {
            let mut l = assign_text(&s.assign);
            if let Some(f) = &s.from {
                l.push_str(f);
                l.push_str("->");
            }
            if let Some(t) = &s.to {
                l.push_str(t);
                l.push('.');
            }
            l.push_str(&s.method);
            l.push_str(&parens(&s.args));
            if s.block {
                l.push_str(" {");
            }
            vec![l]
        }
        ItemKind::Async(a) => {
            let mut l = String::new();
            if let Some(f) = &a.from {
                l.push_str(f);
                l.push_str("->");
            }
            l.push_str(&a.to);
            l.push(':');
            if !a.text.is_empty() {
                l.push(' ');
                l.push_str(&a.text);
            }
            match &a.reply {
                Some(m) => vec![m.clone(), l],
                None => vec![l],
            }
        }
        ItemKind::Create(c) => {
            let mut l = format!("{}new {}{}", assign_text(&c.assign), c.name, parens(&c.args));
            if c.block {
                l.push_str(" {");
            }
            vec![l]
        }
        ItemKind::Return(r) if r.expr.is_empty() => vec!["return".to_owned()],
        ItemKind::Return(r) => vec![format!("return {}", r.expr)],
        ItemKind::Open(f) => match &f.cond {
            Some(c) => vec![format!("{}({c}) {{", f.kw)],
            None => vec![format!("{} {{", f.kw)],
        },
        ItemKind::Branch(b) => {
            let w = b.word.text();
            match &b.cond {
                Some(c) => vec![format!("}} {w}({c}) {{")],
                None => vec![format!("}} {w} {{")],
            }
        }
        ItemKind::Close => vec!["}".to_owned()],
    }
}

/// The nesting level an item is written at, given the depth before it.
pub fn level_of(it: &Item, depth: usize) -> usize {
    match it.kind {
        ItemKind::Close | ItemKind::Branch(_) => depth.saturating_sub(1),
        _ => depth,
    }
}

/// The depth after an item, given the depth before it.
pub fn depth_after(it: &Item, depth: usize) -> usize {
    if it.opens() {
        depth + 1
    } else if matches!(it.kind, ItemKind::Close) {
        depth.saturating_sub(1)
    } else {
        depth
    }
}

/// Canonical text of the body.
pub fn serialize(m: &Zenuml, style: &SerializeStyle) -> String {
    let pad = " ".repeat(style.indent.max(1));
    let mut out = String::from("zenuml\n");
    let mut depth = 0usize;
    for it in &m.items {
        let level = level_of(it, depth);
        for line in item_lines(it) {
            out.push_str(&pad.repeat(level + 1));
            out.push_str(&line);
            out.push('\n');
        }
        depth = depth_after(it, depth);
    }
    out
}

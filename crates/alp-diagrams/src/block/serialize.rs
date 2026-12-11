//! The canonical Block serializer (spec §10.2): the header as written, then per container the
//! `columns` statement and the items in reading order, one per line with composites nested; the
//! links at the end of the top level; `classDef`, `class` and `style` last. Four-space indent.

use super::model::{Block, Item, Kind};
use super::syntax::{delimiters, dirs_text, LinkStyle};
use alp_core::model::SerializeStyle;
use alp_core::ElementId;
use alp_mermaid_common::styling::{write_class, write_class_def};

/// Quote a label: a `"` inside would end the string, so it becomes `'`.
pub fn quoted(label: &str) -> String {
    format!("\"{}\"", label.replace('"', "'"))
}

/// A block's mention as written canonically: `id`, `id["x"]`, `id(("x"))`, `id<["x"]>(right)`,
/// each with its `:n` span.
pub fn mention_text(it: &Item) -> String {
    let id = it.id.as_deref().unwrap_or("");
    let mut s = String::from(id);
    match it.kind {
        Kind::Arrow => {
            s.push_str(&format!(
                "<[{}]>({})",
                quoted(it.label.as_deref().unwrap_or("")),
                dirs_text(&it.dirs)
            ));
        }
        _ => {
            let (open, close) = delimiters(&it.shape).unwrap_or(("[", "]"));
            let rect = it.shape == "rect";
            if it.label.is_some() || !rect || it.bracketed {
                let text = it.label.as_deref().unwrap_or(id);
                s.push_str(&format!("{open}{}{close}", quoted(text)));
            }
        }
    }
    if let Some(n) = it.span {
        s.push_str(&format!(":{n}"));
    }
    s
}

/// A link canonically: `a --> b` or `a -- "x" --> b`.
pub fn link_text(from: &str, to: &str, style: LinkStyle, label: Option<&str>) -> String {
    match label {
        Some(l) if !l.is_empty() => format!(
            "{from} {} {} {} {to}",
            style.opener_text(),
            quoted(l),
            style.closer_text()
        ),
        _ => format!("{from} {} {to}", style.op_text()),
    }
}

fn container(b: &Block, children: &[ElementId], depth: usize, out: &mut Vec<String>) {
    // Iterative walk: a stack of (container children, next index, depth).
    struct Frame<'a> {
        children: &'a [ElementId],
        next: usize,
        depth: usize,
        close: bool,
    }
    let mut stack = vec![Frame {
        children,
        next: 0,
        depth,
        close: false,
    }];
    while let Some(top) = stack.last_mut() {
        if top.next >= top.children.len() {
            let f = stack.pop().unwrap_or(Frame {
                children: &[],
                next: 0,
                depth: 0,
                close: false,
            });
            if f.close && f.depth > 0 {
                out.push(format!("{}end", "    ".repeat(f.depth - 1)));
            }
            continue;
        }
        let id = top.children[top.next];
        top.next += 1;
        let d = top.depth;
        let Some(it) = b.items.get(&id) else { continue };
        let pad = "    ".repeat(d);
        match it.kind {
            Kind::Space => out.push(match it.span {
                Some(n) => format!("{pad}space:{n}"),
                None => format!("{pad}space"),
            }),
            Kind::Composite => {
                let mut head = format!("{pad}block");
                if let Some(cid) = &it.id {
                    head.push_str(&format!(":{cid}"));
                    if let Some(n) = it.span {
                        head.push_str(&format!(":{n}"));
                    }
                }
                out.push(head);
                if let Some(c) = it.scope.columns {
                    out.push(format!("{pad}    columns {}", c.text()));
                }
                stack.push(Frame {
                    children: &it.scope.children,
                    next: 0,
                    depth: d + 1,
                    close: true,
                });
            }
            _ => out.push(format!("{pad}{}", mention_text(it))),
        }
    }
}

/// The canonical lines of one item (a composite with everything inside), indented by
/// `depth` levels.
pub fn item_lines(b: &Block, id: ElementId, depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    container(b, &[id], depth, &mut out);
    out
}

/// The canonical text of `b`.
pub fn serialize(b: &Block, _style: &SerializeStyle) -> String {
    let mut lines = vec![b.header.clone()];
    if let Some(c) = b.root.columns {
        lines.push(format!("    columns {}", c.text()));
    }
    container(b, &b.root.children, 1, &mut lines);
    for e in &b.edges {
        let a = b.mermaid_id(e.from).unwrap_or("?");
        let t = b.mermaid_id(e.to).unwrap_or("?");
        lines.push(format!(
            "    {}",
            link_text(a, t, e.style, e.label.as_deref())
        ));
    }
    for c in &b.class_defs {
        lines.push(format!("    {}", write_class_def(&[&c.name], &c.css)));
    }
    for c in &b.class_assigns {
        let t: Vec<&str> = c.targets.iter().map(|(n, _)| n.as_str()).collect();
        lines.push(format!("    {}", write_class(&t, &c.class)));
    }
    for st in &b.styles {
        // Mermaid 12.3 fails to render `style a,b css` (it looks up one block named `a,b`),
        // so every target gets its own statement.
        for (n, _) in &st.targets {
            lines.push(format!("    style {n} {}", st.css).trim_end().to_owned());
        }
    }
    for p in &b.passthrough {
        lines.push(format!("    {}", p.text));
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

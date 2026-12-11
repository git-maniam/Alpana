//! Canonical serializer (spec §10.2, §12.23): `kanban`, then each column at one indent and its
//! cards at two, each as `id[Title]@{ key: value, … }`. A bare node stays bare, an id-less node
//! stays `[Title]`, the bracket style and the metadata order are kept. The helpers are shared
//! with the planner so new lines are written by the same code.

use super::model::{Board, Node};
use super::syntax::{render_meta, render_title};
use alp_core::model::SerializeStyle;

/// The statement of `n` without indentation.
pub fn node_text(n: &Node) -> String {
    let mut s = String::new();
    if let Some(id) = &n.id {
        s.push_str(id);
    }
    if let Some(t) = &n.title {
        s.push_str(n.delim.open());
        // A title that cannot be written plain or quoted is replaced rather than dropped.
        s.push_str(&render_title(t).unwrap_or_else(|| t.replace('"', "'")));
        s.push_str(n.delim.close());
    }
    if let Some(m) = render_meta(&n.meta) {
        s.push_str(&m);
    }
    s
}

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(b: &Board, style: &SerializeStyle) -> String {
    let unit = " ".repeat(style.indent.max(1));
    let mut out = String::from("kanban\n");
    for c in &b.columns {
        out.push_str(&unit);
        out.push_str(&node_text(&c.node));
        out.push('\n');
        for t in &c.tasks {
            out.push_str(&unit);
            out.push_str(&unit);
            out.push_str(&node_text(t));
            out.push('\n');
        }
    }
    out
}

//! Entity relationship text from an imported node-and-edge graph (pasted Python, spec §9.9).
//!
//! A node is an entity: the first line of its label is the name shown, the other lines are
//! attributes (`type name`, with a lone word read as the name of a `string`). Groups are drawn as
//! `subgraph` blocks. Every relationship needs a label, so a missing one becomes `relates`.

use alp_core::{one_line, ImportGraph};
use std::fmt::Write;

const RESERVED: [&str; 6] = ["subgraph", "end", "direction", "style", "classdef", "class"];

/// `text` on one line, without the characters a quoted ER string can not hold.
fn quotable(text: &str) -> String {
    one_line(text).replace(['%', '\\'], "")
}

/// An attribute line as `type name [keys]`, or `None` if nothing usable is left.
fn attribute(line: &str) -> Option<String> {
    let word = |t: &str| -> String {
        t.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect()
    };
    let mut parts = line.split_whitespace();
    let first = word(parts.next()?);
    let (ty, name, rest) = match parts.next().map(word) {
        Some(second) if !second.is_empty() && !first.is_empty() => (first, second, parts),
        _ if !first.is_empty() => ("string".to_owned(), first, "".split_whitespace()),
        _ => return None,
    };
    let keys: Vec<&str> = rest
        .filter(|k| matches!(*k, "PK" | "FK" | "UK"))
        .collect();
    let mut out = format!("{ty} {name}");
    if !keys.is_empty() {
        out.push(' ');
        out.push_str(&keys.join(", "));
    }
    Some(out)
}

/// The ER text of `g`.
pub fn er_text(g: &ImportGraph) -> String {
    let ids = g.ids(&RESERVED, "", "E");
    let mut out = String::from("erDiagram\n");
    match g.rankdir.as_str() {
        "LR" => out.push_str("    direction LR\n"),
        "RL" => out.push_str("    direction RL\n"),
        "BT" => out.push_str("    direction BT\n"),
        _ => {}
    }
    scope(g, None, &ids, 1, &mut out);
    for e in &g.edges {
        let (Some(a), Some(b)) = (ids.get(e.from), ids.get(e.to)) else {
            continue;
        };
        let op = if e.directed { "||--o{" } else { "}o--o{" };
        let label = quotable(&e.label);
        let label = if label.is_empty() { "relates".to_owned() } else { label };
        let _ = writeln!(out, "    {a} {op} {b} : \"{label}\"");
    }
    out
}

fn scope(g: &ImportGraph, parent: Option<usize>, ids: &[String], depth: usize, out: &mut String) {
    let pad = "    ".repeat(depth);
    for (n, id) in g
        .nodes
        .iter()
        .zip(ids)
        .filter(|(n, _)| n.parent == parent)
    {
        let mut lines = n.label.lines();
        let title = quotable(lines.next().unwrap_or_default());
        let shown = if title.is_empty() || title == *id {
            id.clone()
        } else {
            format!("{id}[\"{title}\"]")
        };
        let attrs: Vec<String> = lines.filter_map(attribute).collect();
        if attrs.is_empty() {
            let _ = writeln!(out, "{pad}{shown}");
        } else {
            let _ = writeln!(out, "{pad}{shown} {{");
            for a in attrs {
                let _ = writeln!(out, "{pad}    {a}");
            }
            let _ = writeln!(out, "{pad}}}");
        }
    }
    for (gi, grp) in g
        .groups
        .iter()
        .enumerate()
        .filter(|(_, x)| x.parent == parent)
    {
        let title = quotable(&grp.label);
        let _ = writeln!(out, "{pad}subgraph g{gi} [\"{title}\"]");
        scope(g, Some(gi), ids, depth + 1, out);
        let _ = writeln!(out, "{pad}end");
    }
}

//! Flowchart text from an imported node-and-edge graph (pasted Python, spec §9.9).

use alp_core::ImportGraph;
use std::collections::HashSet;
use std::fmt::Write;

const RESERVED: [&str; 12] = [
    "end", "graph", "flowchart", "subgraph", "style", "class", "classdef", "click", "linkstyle",
    "default", "direction", "call",
];

/// A label as a quoted Mermaid string: quotes, line breaks and control characters cannot end it.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("#quot;"),
            '\n' => out.push_str("<br/>"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn safe_id(key: &str, taken: &HashSet<String>, index: usize) -> String {
    let ok = key.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !RESERVED.contains(&key.to_ascii_lowercase().as_str())
        && !taken.contains(key);
    if ok {
        key.to_owned()
    } else {
        let mut n = format!("n{index}");
        while taken.contains(&n) {
            n.push('_');
        }
        n
    }
}

/// The Flowchart text of `g`: nodes in their groups (subgraphs), then the edges.
pub fn flowchart_text(g: &ImportGraph) -> String {
    let direction = match g.rankdir.as_str() {
        "LR" => "LR",
        "RL" => "RL",
        "BT" => "BT",
        _ => "TD",
    };
    let mut taken = HashSet::new();
    let ids: Vec<String> = g
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let id = safe_id(&n.key, &taken, i);
            taken.insert(id.clone());
            id
        })
        .collect();
    let mut out = format!("flowchart {direction}\n");
    emit_scope(g, None, &ids, 1, &mut out);
    for e in &g.edges {
        let (Some(a), Some(b)) = (ids.get(e.from), ids.get(e.to)) else {
            continue;
        };
        let arrow = if e.directed { "-->" } else { "---" };
        if e.label.is_empty() {
            let _ = writeln!(out, "    {a} {arrow} {b}");
        } else {
            let _ = writeln!(out, "    {a} {arrow}|{}| {b}", quoted(&e.label));
        }
    }
    out
}

fn emit_scope(g: &ImportGraph, scope: Option<usize>, ids: &[String], depth: usize, out: &mut String) {
    let pad = "    ".repeat(depth);
    for (i, n) in g.nodes.iter().enumerate().filter(|(_, n)| n.parent == scope) {
        let shape = if n.ellipse {
            format!("({})", quoted(&n.label))
        } else {
            format!("[{}]", quoted(&n.label))
        };
        let _ = writeln!(out, "{pad}{}{shape}", ids[i]);
    }
    for (gi, grp) in g.groups.iter().enumerate().filter(|(_, x)| x.parent == scope) {
        let _ = writeln!(out, "{pad}subgraph g{gi}[{}]", quoted(&grp.label));
        emit_scope(g, Some(gi), ids, depth + 1, out);
        let _ = writeln!(out, "{pad}end");
    }
}

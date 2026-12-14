//! Class diagram text from an imported node-and-edge graph (pasted Python, spec §9.9).
//!
//! A node is a class: the first line of its label is the name shown, the other lines are its
//! members. Edges are associations. Groups are not drawn.

use alp_core::{one_line, ImportGraph};
use std::fmt::Write;

const RESERVED: [&str; 8] = [
    "class", "namespace", "note", "direction", "classdef", "cssclass", "click", "style",
];

/// The Class text of `g`.
pub fn class_text(g: &ImportGraph) -> String {
    let ids = g.ids(&RESERVED, "", "C");
    let mut out = String::from("classDiagram\n");
    match g.rankdir.as_str() {
        "LR" => out.push_str("    direction LR\n"),
        "RL" => out.push_str("    direction RL\n"),
        "BT" => out.push_str("    direction BT\n"),
        _ => {}
    }
    for (n, id) in g.nodes.iter().zip(&ids) {
        let mut lines = n.label.lines();
        let title = one_line(lines.next().unwrap_or_default());
        let title = if title.is_empty() { id.clone() } else { title };
        let members: Vec<String> = lines
            .map(|l| one_line(l).replace(['{', '}'], ""))
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        if members.is_empty() {
            let _ = writeln!(out, "    class {id}[\"{title}\"]");
        } else {
            let _ = writeln!(out, "    class {id}[\"{title}\"] {{");
            for m in members {
                let _ = writeln!(out, "        {m}");
            }
            out.push_str("    }\n");
        }
    }
    for e in &g.edges {
        let (Some(a), Some(b)) = (ids.get(e.from), ids.get(e.to)) else {
            continue;
        };
        let arrow = if e.directed { "-->" } else { "--" };
        let label = one_line(&e.label);
        if label.is_empty() {
            let _ = writeln!(out, "    {a} {arrow} {b}");
        } else {
            let _ = writeln!(out, "    {a} {arrow} {b} : {label}");
        }
    }
    out
}

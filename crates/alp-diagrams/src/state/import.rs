//! State diagram text from an imported node-and-edge graph (pasted Python, spec §9.9).
//!
//! A node is a state and an edge a transition. Groups are not drawn.

use alp_core::{one_line, ImportGraph};
use std::fmt::Write;

const RESERVED: [&str; 7] = ["state", "end", "note", "direction", "classdef", "class", "style"];

/// The State text of `g`.
pub fn state_text(g: &ImportGraph) -> String {
    let ids = g.ids(&RESERVED, "", "S");
    let mut out = String::from("stateDiagram-v2\n");
    match g.rankdir.as_str() {
        "LR" => out.push_str("    direction LR\n"),
        "RL" => out.push_str("    direction RL\n"),
        "BT" => out.push_str("    direction BT\n"),
        _ => {}
    }
    for (n, id) in g.nodes.iter().zip(&ids) {
        let label = one_line(&n.label);
        let label = if label.is_empty() { id.clone() } else { label };
        let _ = writeln!(out, "    state \"{label}\" as {id}");
    }
    for e in &g.edges {
        let (Some(a), Some(b)) = (ids.get(e.from), ids.get(e.to)) else {
            continue;
        };
        let label = one_line(&e.label);
        if label.is_empty() {
            let _ = writeln!(out, "    {a} --> {b}");
        } else {
            let _ = writeln!(out, "    {a} --> {b} : {label}");
        }
    }
    out
}

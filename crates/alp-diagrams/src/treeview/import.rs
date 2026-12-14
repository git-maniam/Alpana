//! Tree View text from an imported node-and-edge graph (pasted Python, spec §9.9).
//!
//! The edges make a tree (see `ImportGraph::outline`); each node is a quoted line, indented by
//! its depth.

use alp_core::{one_line, ImportGraph};
use std::fmt::Write;

/// The Tree View text of `g`.
pub fn treeview_text(g: &ImportGraph) -> String {
    let mut out = String::from("treeView-beta\n");
    for (depth, i) in g.outline() {
        let t = one_line(&g.nodes[i].label);
        let t = if t.is_empty() { "node".to_owned() } else { t };
        let _ = writeln!(out, "{}\"{t}\"", "    ".repeat(depth + 1));
    }
    out
}

//! Mindmap text from an imported node-and-edge graph (pasted Python, spec §9.9).
//!
//! The edges make a tree (see `ImportGraph::outline`); with several top-level nodes they hang
//! under one root so that the map has a single centre.

use alp_core::{one_line, ImportGraph};
use std::fmt::Write;

fn text(label: &str) -> String {
    let t = one_line(label).replace(['(', ')', '[', ']', '{', '}'], "");
    let t = t.trim_start_matches(':').trim().to_owned();
    if t.is_empty() {
        "node".to_owned()
    } else {
        t
    }
}

/// The Mindmap text of `g`.
pub fn mindmap_text(g: &ImportGraph) -> String {
    let outline = g.outline();
    let tops = outline.iter().filter(|(d, _)| *d == 0).count();
    let mut out = String::from("mindmap\n");
    let shift = usize::from(tops != 1);
    if tops != 1 {
        out.push_str("  root((Diagram))\n");
    }
    for (depth, i) in outline {
        let pad = "  ".repeat(depth + shift + 1);
        let t = text(&g.nodes[i].label);
        if depth == 0 && shift == 0 {
            let _ = writeln!(out, "{pad}root(({t}))");
        } else {
            let _ = writeln!(out, "{pad}{t}");
        }
    }
    out
}

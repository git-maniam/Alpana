//! Architecture text from an imported node-and-edge graph (pasted Python, spec §9.9).
//!
//! A node is a service (its icon when the source used an icon class, else `server`), a group a
//! `group`, and an edge a connection from the right of one service to the left of the next (the
//! bottom to the top when the graph reads top to bottom). Edge labels are not drawn.

use alp_core::{one_line, ImportGraph};
use std::fmt::Write;

/// The Architecture text of `g`.
pub fn architecture_text(g: &ImportGraph) -> String {
    let ids = g.ids(&[], "g_", "s");
    let mut out = String::from("architecture-beta\n");
    scope(g, None, &ids, 1, &mut out);
    let (from, to) = if matches!(g.rankdir.as_str(), "LR" | "RL") {
        ("R", "L")
    } else {
        ("B", "T")
    };
    // Mermaid rejects two connections between the same pair of services.
    let mut drawn = std::collections::HashSet::new();
    for e in &g.edges {
        let (Some(a), Some(b)) = (ids.get(e.from), ids.get(e.to)) else {
            continue;
        };
        if !drawn.insert((e.from.min(e.to), e.from.max(e.to))) {
            continue;
        }
        let arrow = if e.directed { "-->" } else { "--" };
        let _ = writeln!(out, "    {a}:{from} {arrow} {to}:{b}");
    }
    out
}

fn label(text: &str) -> String {
    let t = one_line(text).replace(['[', ']', '(', ')'], "");
    if t.is_empty() {
        "node".to_owned()
    } else {
        t
    }
}

fn icon(code: Option<&str>) -> &str {
    match code {
        Some(c)
            if !c.is_empty()
                && c.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '_' | '-')) =>
        {
            c
        }
        _ => "server",
    }
}

fn scope(g: &ImportGraph, parent: Option<usize>, ids: &[String], depth: usize, out: &mut String) {
    let pad = "    ".repeat(depth);
    let within = parent.map_or(String::new(), |p| format!(" in g_{p}"));
    for (n, id) in g
        .nodes
        .iter()
        .zip(ids)
        .filter(|(n, _)| n.parent == parent)
    {
        let _ = writeln!(
            out,
            "{pad}service {id}({})[{}]{within}",
            icon(n.icon.as_deref()),
            label(&n.label)
        );
    }
    for (gi, grp) in g
        .groups
        .iter()
        .enumerate()
        .filter(|(_, x)| x.parent == parent)
    {
        let _ = writeln!(out, "{pad}group g_{gi}(cloud)[{}]{within}", label(&grp.label));
        scope(g, Some(gi), ids, depth, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_edges_between_the_same_services_are_drawn_once() {
        let node = |k: &str| alp_core::ImportNode {
            key: k.to_owned(),
            label: k.to_owned(),
            icon: None,
            ellipse: false,
            parent: None,
        };
        let edge = |from, to| alp_core::ImportEdge {
            from,
            to,
            label: String::new(),
            directed: true,
        };
        let g = ImportGraph {
            nodes: vec![node("a"), node("b")],
            edges: vec![edge(0, 1), edge(0, 1), edge(1, 0)],
            ..ImportGraph::default()
        };
        assert_eq!(architecture_text(&g).matches(" --> ").count(), 1);
    }

    #[test]
    fn an_unsafe_icon_code_becomes_the_server_icon() {
        assert_eq!(icon(Some("aws:ec2")), "aws:ec2");
        assert_eq!(icon(Some("x) y")), "server");
        assert_eq!(icon(None), "server");
    }
}

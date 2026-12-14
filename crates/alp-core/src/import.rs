//! A type-neutral node-and-edge graph read from outside code (pasted Python), spec §9.9.
//!
//! It names no diagram type (ADR-0007): a kind turns it into its own text with
//! `DiagramKind::import_graph`, and the Free Hand canvas turns it into items.

/// A node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportNode {
    /// The name the source gave it (a Graphviz node id or a Python variable).
    pub key: String,
    /// Text shown in the node.
    pub label: String,
    /// A bundled icon code (`aws:ec2`), when the source used an icon class.
    pub icon: Option<String>,
    /// Drawn as an ellipse instead of a box.
    pub ellipse: bool,
    /// Index into [`ImportGraph::groups`] of the containing group.
    pub parent: Option<usize>,
}

/// A group (Graphviz `cluster_*` subgraph, Diagrams `Cluster`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportGroup {
    /// Title.
    pub label: String,
    /// Index of the containing group.
    pub parent: Option<usize>,
}

/// An edge between two nodes (indices into [`ImportGraph::nodes`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportEdge {
    /// Source node.
    pub from: usize,
    /// Target node.
    pub to: usize,
    /// Label (empty if none).
    pub label: String,
    /// Arrow at the target.
    pub directed: bool,
}

/// Nodes, groups and edges, in source order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportGraph {
    /// `TB`, `LR`, `RL` or `BT`; empty when the source did not say.
    pub rankdir: String,
    /// Nodes.
    pub nodes: Vec<ImportNode>,
    /// Groups.
    pub groups: Vec<ImportGroup>,
    /// Edges.
    pub edges: Vec<ImportEdge>,
}

/// `text` on one line for a kind's text: control characters dropped, line breaks and double quotes
/// turned into spaces and single quotes, runs of spaces folded.
#[must_use]
pub fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' | '\r' | '\t' => out.push(' '),
            '"' => out.push('\''),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl ImportGraph {
    /// One identifier per node for a kind's text. A node keeps its source name when that is an
    /// ASCII identifier (letters, digits, `_`, starting with a letter), is not one of `reserved`
    /// (any case), does not start with `avoid` and is not taken; otherwise it is `<prefix><index>`
    /// (with `_` added until it is free). Names are compared case-insensitively, so two names
    /// that differ only in case never both appear.
    #[must_use]
    pub fn ids(&self, reserved: &[&str], avoid: &str, prefix: &str) -> Vec<String> {
        let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
        self.nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let k = n.key.as_str();
                let ok = k.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    && !reserved.iter().any(|r| r.eq_ignore_ascii_case(k))
                    && (avoid.is_empty() || !k.starts_with(avoid))
                    && !taken.contains(&k.to_ascii_lowercase());
                let mut id = if ok {
                    k.to_owned()
                } else {
                    format!("{prefix}{i}")
                };
                while taken.contains(&id.to_ascii_lowercase()) {
                    id.push('_');
                }
                taken.insert(id.to_ascii_lowercase());
                id
            })
            .collect()
    }

    /// The nodes as an outline: `(depth, node index)` in reading order. Each edge makes its target
    /// a child of its source; a node reached twice stays under the first parent, and a node no edge
    /// leads to (or one inside a cycle that nothing leads out of) starts a new top-level entry.
    #[must_use]
    pub fn outline(&self) -> Vec<(usize, usize)> {
        let n = self.nodes.len();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut has_parent = vec![false; n];
        for e in &self.edges {
            if e.from < n && e.to < n && e.from != e.to {
                children[e.from].push(e.to);
                has_parent[e.to] = true;
            }
        }
        let mut seen = vec![false; n];
        let mut out = Vec::with_capacity(n);
        let roots = (0..n)
            .filter(|i| !has_parent[*i])
            .chain(0..n)
            .collect::<Vec<_>>();
        for root in roots {
            if seen[root] {
                continue;
            }
            // Depth first without recursion: the children are pushed in reverse.
            let mut stack = vec![(0usize, root)];
            while let Some((depth, i)) = stack.pop() {
                if std::mem::replace(&mut seen[i], true) {
                    continue;
                }
                out.push((depth, i));
                for &c in children[i].iter().rev() {
                    if !seen[c] {
                        stack.push((depth + 1, c));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(keys: &[&str], edges: &[(usize, usize)]) -> ImportGraph {
        ImportGraph {
            nodes: keys
                .iter()
                .map(|k| ImportNode {
                    key: (*k).to_owned(),
                    label: (*k).to_owned(),
                    icon: None,
                    ellipse: false,
                    parent: None,
                })
                .collect(),
            edges: edges
                .iter()
                .map(|&(from, to)| ImportEdge {
                    from,
                    to,
                    label: String::new(),
                    directed: true,
                })
                .collect(),
            ..ImportGraph::default()
        }
    }

    #[test]
    fn ids_keep_plain_names_and_replace_the_rest() {
        let g = graph(&["web", "End", "a-b", "WEB", "9x"], &[]);
        assert_eq!(
            g.ids(&["end"], "", "n"),
            ["web", "n1", "n2", "n3", "n4"].map(str::to_owned)
        );
    }

    #[test]
    fn an_outline_follows_edges_and_survives_cycles_and_shared_children() {
        // a -> b -> c, a -> c (c stays under b), d alone, e <-> f cycle.
        let g = graph(
            &["a", "b", "c", "d", "e", "f"],
            &[(0, 1), (1, 2), (0, 2), (4, 5), (5, 4)],
        );
        assert_eq!(
            g.outline(),
            [(0, 0), (1, 1), (2, 2), (0, 3), (0, 4), (1, 5)]
        );
        assert_eq!(graph(&[], &[]).outline(), []);
    }
}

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

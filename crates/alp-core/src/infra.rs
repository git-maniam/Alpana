//! A diagram seen as infrastructure (CR-010, ADR-0029): nodes, containment and connections,
//! without any knowledge of the diagram type that produced them.

/// A node or group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfraNode {
    /// Layout key, the key of its sidecar entries.
    pub key: String,
    /// Icon code such as `aws:arch-amazon-ec2`, if it has one.
    pub icon: Option<String>,
    /// Holds other nodes.
    pub group: bool,
    /// A routing point for connections, not a thing in itself.
    pub junction: bool,
    /// Layout key of the containing group.
    pub parent: Option<String>,
}

/// A connection, in written order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfraEdge {
    /// Layout key.
    pub key: String,
    /// Layout key of the left end.
    pub from: String,
    /// Layout key of the right end.
    pub to: String,
    /// An end is a junction or a group boundary, so no relation can be attached.
    pub indirect: bool,
}

/// The whole diagram, in source order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfraGraph {
    /// The vendor preset the diagram works in (`aws`): the chosen one, else the one its icons
    /// point to.
    pub cloud: Option<String>,
    /// Nodes and groups.
    pub nodes: Vec<InfraNode>,
    /// Connections.
    pub edges: Vec<InfraEdge>,
}

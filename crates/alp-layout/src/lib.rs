//! Layered (Sugiyama-style) graph layout for Alpana diagrams.
//!
//! The crate is pure geometry: nodes are plain `u64` ids with sizes, edges
//! reference those ids, and the output is rectangles and polylines in
//! diagram coordinates (y grows downwards). It never panics on malformed
//! input: edges to unknown ids are ignored (their route is empty), duplicate
//! node ids keep the first occurrence, and non-finite sizes count as zero.
//!
//! Pipeline: cycle breaking ([`cycles`]), ranking ([`rank`]), dummy nodes for
//! long edges and labels, crossing reduction ([`order`]), coordinate
//! assignment ([`coord`]), direction transform and component packing
//! ([`flat`]), subgraphs as nested layouts ([`clusters`]) and edge routing
//! ([`route`]). [`place_incremental`] ([`incremental`]) positions only the
//! nodes that are not yet placed.

mod clusters;
mod component;
mod coord;
mod cycles;
mod flat;
mod incremental;
mod order;
mod prep;
mod rank;
mod route;

use std::collections::HashMap;

pub use kurbo::{Point, Rect, Size};

/// Direction in which the ranks of a layout flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    /// Top to bottom.
    #[default]
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

/// A node to place.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Caller-chosen id, referenced by [`Edge`].
    pub id: u64,
    /// Size of the node's rectangle.
    pub size: Size,
    /// The innermost cluster containing this node, if any.
    pub cluster: Option<u32>,
}

/// A directed edge between two nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    /// Source node id.
    pub from: u64,
    /// Target node id.
    pub to: u64,
    /// Minimum number of ranks between the endpoints (at least 1).
    pub min_len: u32,
    /// Size of the edge label, if it has one; space is reserved for it.
    pub label: Option<Size>,
}

/// A subgraph box that groups nodes and other clusters.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// Caller-chosen id, referenced by [`Node::cluster`] and `parent`.
    pub id: u32,
    /// Enclosing cluster, if nested.
    pub parent: Option<u32>,
    /// Size of the title; the cluster is at least as wide and reserves this
    /// much height on top.
    pub title: Size,
    /// Overrides the layout direction inside this cluster.
    pub direction: Option<Direction>,
}

/// The input of a layout.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Graph {
    /// Direction of the top-level layout.
    pub direction: Direction,
    /// Nodes, in a stable caller-defined order (ties break by this order).
    pub nodes: Vec<Node>,
    /// Edges, in a stable caller-defined order.
    pub edges: Vec<Edge>,
    /// Clusters (subgraphs).
    pub clusters: Vec<Cluster>,
}

/// Spacing parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Gap between neighbouring nodes within a rank.
    pub node_spacing: f64,
    /// Gap between consecutive ranks.
    pub rank_spacing: f64,
    /// Padding between a cluster border and its content.
    pub cluster_padding: f64,
    /// Corner radius a renderer may apply to route bends.
    pub edge_corner_radius: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            node_spacing: 50.0,
            rank_spacing: 50.0,
            cluster_padding: 24.0,
            edge_corner_radius: 5.0,
        }
    }
}

/// The result of a layout.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layout {
    /// Node rectangles by node id.
    pub rects: HashMap<u64, Rect>,
    /// Cluster rectangles by cluster id.
    pub clusters: HashMap<u32, Rect>,
    /// One polyline per entry of `Graph::edges` (same index). Self loops are
    /// included; edges with unknown endpoints get an empty route.
    pub routes: Vec<Vec<Point>>,
    /// Label centre per edge (same index), `None` if the edge has no label.
    pub label_pos: Vec<Option<Point>>,
}

/// Lays out the whole graph from scratch.
pub fn layered(g: &Graph, o: &Options) -> Layout {
    let p = prep::Prepared::new(g, o);
    clusters::layout_hierarchy(g, &p, o)
}

/// Places only the nodes missing from `fixed`; nodes in `fixed` keep their
/// rectangle exactly. New nodes land near their already placed neighbours,
/// further along the diagram direction, and never overlap a placed node.
/// All edges and clusters are routed again.
pub fn place_incremental(g: &Graph, fixed: &HashMap<u64, Rect>, o: &Options) -> Layout {
    incremental::place(g, fixed, o)
}

/// Routes every edge of `g` between the given rectangles. Returns the
/// polylines and label positions (indexed like `Graph::edges`). Routes are
/// straight segments through no waypoints, with parallel edges spread apart.
pub fn route_edges(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    clusters: &HashMap<u32, Rect>,
    o: &Options,
) -> (Vec<Vec<Point>>, Vec<Option<Point>>) {
    let _ = clusters;
    route::route_all(g, rects, &HashMap::new(), o)
}

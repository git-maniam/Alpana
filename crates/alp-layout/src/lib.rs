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
//!
//! [`Options::coord`] picks the coordinate assignment (barycentric or
//! Brandes–Köpf) and [`Options::routing`] the edge style (polylines or
//! orthogonal). [`layered_partitioned`] adds lanes, [`route_orthogonal`] is a
//! free orthogonal router for fixed rectangles and [`place_labels`] slides
//! labels off nodes, routes and each other.

mod clusters;
mod component;
mod coord;
mod coord_bk;
mod cycles;
mod flat;
mod free_route;
mod incremental;
mod labels;
mod order;
mod partition;
mod prep;
mod rank;
mod route;
mod route_orth;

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

/// Horizontal (cross-axis) coordinate assignment of the layered layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum CoordAlgo {
    /// Iterative barycentre placement with an exact separation projection.
    #[default]
    Barycentric,
    /// Brandes–Köpf: four aligned compactions balanced by their median.
    BrandesKoepf,
}

/// Shape of edge routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Routing {
    /// Straight segments through the layout's waypoints.
    #[default]
    Polyline,
    /// Axis-aligned segments only.
    Orthogonal,
}

/// Spacing parameters and algorithm choices.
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
    /// Coordinate assignment of [`layered`].
    pub coord: CoordAlgo,
    /// Edge routing of [`layered`], [`place_incremental`] and [`route_edges`].
    pub routing: Routing,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            node_spacing: 50.0,
            rank_spacing: 50.0,
            cluster_padding: 24.0,
            edge_corner_radius: 5.0,
            coord: CoordAlgo::Barycentric,
            routing: Routing::Orthogonal,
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

/// A layout whose nodes are grouped into partitions (lanes).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Partitioned {
    /// The layout itself.
    pub layout: Layout,
    /// Band of every partition: a column in TB/BT, a row in LR/RL. Bands are
    /// ordered by partition id along the cross axis, never overlap, span the
    /// whole layout along the flow axis and contain every node of their
    /// partition.
    pub bands: HashMap<u32, Rect>,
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
/// polylines and label positions (indexed like `Graph::edges`).
///
/// With [`Routing::Polyline`] routes are straight segments through no
/// waypoints, with parallel edges spread apart. With [`Routing::Orthogonal`]
/// they come from [`route_orthogonal`], avoiding the other nodes.
pub fn route_edges(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    clusters: &HashMap<u32, Rect>,
    o: &Options,
) -> (Vec<Vec<Point>>, Vec<Option<Point>>) {
    route::route_all(g, rects, clusters, &HashMap::new(), o)
}

/// Lays out `g` with every node in its partition (`partition[node id]`,
/// missing ids go to partition 0). Ranks are shared by all partitions; each
/// partition occupies its own band across the flow, ordered by partition id.
pub fn layered_partitioned(g: &Graph, partition: &HashMap<u64, u32>, o: &Options) -> Partitioned {
    partition::layout(g, partition, o)
}

/// Free orthogonal router: one axis-aligned route per `(from, to)` pair
/// between the rectangles in `rects`, avoiding `obstacles` where it can.
/// Routes start and end on the boundary of their end rectangles; a pair with
/// an unknown id gets an empty route. Used to reroute after a drag and for
/// grids.
pub fn route_orthogonal(
    edges: &[(u64, u64)],
    rects: &HashMap<u64, Rect>,
    obstacles: &[Rect],
    o: &Options,
) -> Vec<Vec<Point>> {
    free_route::route(edges, rects, obstacles, o)
}

/// Places one label per route (`sizes[i]` is the label size of `routes[i]`,
/// `None` for no label). Each label slides along its own route to the spot
/// least cluttered by `nodes`, other routes and the labels placed before it.
/// Returns the label centres, `None` where there is no label or no route.
pub fn place_labels(
    routes: &[Vec<Point>],
    sizes: &[Option<Size>],
    nodes: &[Rect],
) -> Vec<Option<Point>> {
    labels::place(routes, sizes, nodes)
}

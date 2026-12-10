//! Shared generators and checks for the layout tests.
#![allow(dead_code)]

use alp_layout::{Cluster, Direction, Edge, Graph, Node, Rect, Size};
use proptest::prelude::*;

/// True when the interiors of the rectangles intersect.
pub fn overlap(a: Rect, b: Rect) -> bool {
    let e = 1e-6;
    a.x0 < b.x1 - e && b.x0 < a.x1 - e && a.y0 < b.y1 - e && b.y0 < a.y1 - e
}

/// True when `p` lies on the boundary of `r` (within a small tolerance).
pub fn on_boundary(r: Rect, p: alp_layout::Point) -> bool {
    let e = 1e-6;
    let inside = p.x >= r.x0 - e && p.x <= r.x1 + e && p.y >= r.y0 - e && p.y <= r.y1 + e;
    let edge = (p.x - r.x0).abs() < e
        || (p.x - r.x1).abs() < e
        || (p.y - r.y0).abs() < e
        || (p.y - r.y1).abs() < e;
    inside && edge
}

pub fn direction() -> impl Strategy<Value = Direction> {
    prop_oneof![
        Just(Direction::TB),
        Just(Direction::BT),
        Just(Direction::LR),
        Just(Direction::RL)
    ]
}

/// Builds a graph with `n` nodes and the given edges.
pub fn simple(n: usize, edges: &[(usize, usize)], dir: Direction) -> Graph {
    Graph {
        direction: dir,
        nodes: (0..n)
            .map(|i| Node {
                id: i as u64,
                size: Size::new(60.0 + (i % 3) as f64 * 20.0, 30.0 + (i % 2) as f64 * 10.0),
                cluster: None,
            })
            .collect(),
        edges: edges
            .iter()
            .map(|&(a, b)| Edge {
                from: a as u64,
                to: b as u64,
                min_len: 1,
                label: None,
            })
            .collect(),
        clusters: Vec::new(),
    }
}

/// Random graph: cyclic edges allowed unless `acyclic`; optional labels and
/// clusters (cluster `i` may nest in a lower-numbered cluster).
pub fn arb_graph(acyclic: bool, with_clusters: bool) -> impl Strategy<Value = Graph> {
    (1usize..14, direction())
        .prop_flat_map(move |(n, dir)| {
            let edge = (0..n, 0..n, 1u32..3, any::<bool>()).prop_map(move |(a, b, len, lab)| {
                let (a, b) = if acyclic && a > b { (b, a) } else { (a, b) };
                (a, b, len, lab)
            });
            let edges = proptest::collection::vec(edge, 0..24);
            let sizes = proptest::collection::vec((10.0f64..120.0, 10.0f64..80.0), n);
            let nclusters = if with_clusters { 4 } else { 0 };
            let parents = proptest::collection::vec(proptest::option::of(0usize..4), nclusters);
            let members = proptest::collection::vec(proptest::option::of(0u32..4), n);
            (Just(n), Just(dir), edges, sizes, parents, members)
        })
        .prop_map(|(n, dir, edges, sizes, parents, members)| Graph {
            direction: dir,
            nodes: (0..n)
                .map(|i| Node {
                    id: i as u64 * 7 + 3,
                    size: Size::new(sizes[i].0, sizes[i].1),
                    cluster: members[i],
                })
                .collect(),
            edges: edges
                .iter()
                .map(|&(a, b, len, lab)| Edge {
                    from: a as u64 * 7 + 3,
                    to: b as u64 * 7 + 3,
                    min_len: len,
                    label: lab.then(|| Size::new(40.0, 16.0)),
                })
                .collect(),
            clusters: parents
                .iter()
                .enumerate()
                .map(|(i, p)| Cluster {
                    id: i as u32,
                    parent: p.filter(|&p| p < i).map(|p| p as u32),
                    title: Size::new(50.0, 18.0),
                    direction: None,
                })
                .collect(),
        })
}

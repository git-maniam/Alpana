//! Properties of the partitioned (lane) layout.

mod support;

use std::collections::HashMap;

use alp_layout::{layered_partitioned, Direction, Options, Partitioned, Routing};
use proptest::prelude::*;
use support::{direction, overlap, simple};

fn flow_is_x(d: Direction) -> bool {
    matches!(d, Direction::LR | Direction::RL)
}

fn check(
    n: usize,
    edges: &[(usize, usize)],
    lanes: &[u32],
    dir: Direction,
    routing: Routing,
) -> Partitioned {
    let g = simple(n, edges, dir);
    let partition: HashMap<u64, u32> = (0..n).map(|i| (i as u64, lanes[i % lanes.len()])).collect();
    let o = Options {
        routing,
        ..Options::default()
    };
    let p = layered_partitioned(&g, &partition, &o);
    assert_eq!(p.layout.rects.len(), n);
    assert_eq!(p.layout.routes.len(), edges.len());
    assert_eq!(p.layout.label_pos.len(), edges.len());
    // Every node lies in its lane's band.
    for (id, r) in &p.layout.rects {
        let band = p.bands[&partition[id]];
        assert!(
            r.x0 >= band.x0 - 1e-6
                && r.x1 <= band.x1 + 1e-6
                && r.y0 >= band.y0 - 1e-6
                && r.y1 <= band.y1 + 1e-6,
            "node {id} {r:?} outside band {band:?}"
        );
    }
    // Nodes never overlap.
    let rects: Vec<_> = p.layout.rects.values().copied().collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(!overlap(*a, *b), "nodes overlap: {a:?} {b:?}");
        }
    }
    // Bands never overlap, are ordered by lane id along the cross axis and
    // span the same flow extent.
    let mut ids: Vec<u32> = p.bands.keys().copied().collect();
    ids.sort_unstable();
    for w in ids.windows(2) {
        let (a, b) = (p.bands[&w[0]], p.bands[&w[1]]);
        assert!(!overlap(a, b), "bands overlap: {a:?} {b:?}");
        if flow_is_x(dir) {
            assert!(a.y1 <= b.y0 + 1e-6);
            assert!((a.x0 - b.x0).abs() < 1e-6 && (a.x1 - b.x1).abs() < 1e-6);
        } else {
            assert!(a.x1 <= b.x0 + 1e-6);
            assert!((a.y0 - b.y0).abs() < 1e-6 && (a.y1 - b.y1).abs() < 1e-6);
        }
    }
    assert_eq!(
        p,
        layered_partitioned(&g, &partition, &o),
        "not deterministic"
    );
    p
}

#[test]
fn two_lanes_chain_tb() {
    let p = check(
        4,
        &[(0, 1), (1, 2), (2, 3)],
        &[0, 1],
        Direction::TB,
        Routing::Polyline,
    );
    assert_eq!(p.bands.len(), 2);
    // Ranks are shared: the chain keeps strictly increasing y.
    let y = |i: u64| p.layout.rects[&i].y0;
    assert!(y(0) < y(1) && y(1) < y(2) && y(2) < y(3));
    // Lane 0 is left of lane 1.
    assert!(p.bands[&0].x1 <= p.bands[&1].x0 + 1e-6);
}

#[test]
fn lane_ids_order_the_bands_not_the_node_order() {
    let g = simple(2, &[(0, 1)], Direction::LR);
    let partition: HashMap<u64, u32> = [(0, 5), (1, 2)].into();
    let p = layered_partitioned(&g, &partition, &Options::default());
    assert!(p.bands[&2].y1 <= p.bands[&5].y0 + 1e-6);
}

#[test]
fn empty_graph_and_single_lane() {
    let p = layered_partitioned(&Default::default(), &HashMap::new(), &Options::default());
    assert!(p.bands.is_empty() && p.layout.rects.is_empty());
    let p = check(
        3,
        &[(0, 1), (0, 2)],
        &[7],
        Direction::BT,
        Routing::Orthogonal,
    );
    assert_eq!(p.bands.len(), 1);
}

#[test]
fn long_edges_avoid_nodes() {
    // 0 -> 3 spans ranks 1 and 2 where 1 and 2 sit in the same lane.
    let p = check(
        4,
        &[(0, 1), (1, 2), (2, 3), (0, 3)],
        &[0, 0, 0, 0],
        Direction::TB,
        Routing::Polyline,
    );
    let route = &p.layout.routes[3];
    for id in [1u64, 2] {
        let r = p.layout.rects[&id];
        let hit = route.windows(2).any(|w| {
            let (lox, hix) = (w[0].x.min(w[1].x), w[0].x.max(w[1].x));
            let (loy, hiy) = (w[0].y.min(w[1].y), w[0].y.max(w[1].y));
            lox < r.x1 && hix > r.x0 && loy < r.y1 && hiy > r.y0
        });
        assert!(!hit, "long edge crosses node {id}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn bands_contain_their_nodes(
        n in 1usize..14,
        raw in proptest::collection::vec((0usize..14, 0usize..14), 0..20),
        lanes in proptest::collection::vec(0u32..4, 1..5),
        dir in direction(),
        ortho in any::<bool>(),
    ) {
        let edges: Vec<(usize, usize)> = raw.into_iter().map(|(a, b)| (a % n, b % n)).collect();
        let routing = if ortho { Routing::Orthogonal } else { Routing::Polyline };
        check(n, &edges, &lanes, dir, routing);
    }
}

#[test]
fn five_hundred_nodes_in_five_lanes_are_fast() {
    let n = 500;
    let edges: Vec<(usize, usize)> = (1..n).map(|i| ((i * 3) / 4, i)).collect();
    let g = simple(n, &edges, Direction::TB);
    let partition: HashMap<u64, u32> = (0..n).map(|i| (i as u64, (i % 5) as u32)).collect();
    let start = std::time::Instant::now();
    let p = layered_partitioned(&g, &partition, &Options::default());
    let took = start.elapsed();
    assert_eq!(p.bands.len(), 5);
    let budget = if cfg!(debug_assertions) { 20_000 } else { 500 };
    assert!(took.as_millis() < budget, "took {took:?}");
}

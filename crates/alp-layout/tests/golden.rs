//! Golden shapes and robustness checks.

mod support;

use std::collections::HashMap;

use alp_layout::{
    layered, place_incremental, Cluster, Direction, Edge, Graph, Layout, Node, Options, Rect, Size,
};
use support::{on_boundary, overlap, simple};

fn cx(l: &Layout, id: u64) -> f64 {
    l.rects[&id].center().x
}

fn cy(l: &Layout, id: u64) -> f64 {
    l.rects[&id].center().y
}

#[test]
fn diamond_is_symmetric() {
    let g = simple(4, &[(0, 1), (0, 2), (1, 3), (2, 3)], Direction::TB);
    let l = layered(&g, &Options::default());
    assert!(cy(&l, 0) < cy(&l, 1));
    assert!((cy(&l, 1) - cy(&l, 2)).abs() < 1e-9);
    assert!(cy(&l, 2) < cy(&l, 3));
    // The apex and the sink sit midway between the two branches.
    let mid = (cx(&l, 1) + cx(&l, 2)) / 2.0;
    assert!((cx(&l, 0) - mid).abs() < 1e-6, "{} vs {}", cx(&l, 0), mid);
    assert!((cx(&l, 3) - mid).abs() < 1e-6);
    // Vertical gap equals the rank spacing.
    let gap = l.rects[&1].y0 - l.rects[&0].y1;
    assert!((gap - 50.0).abs() < 1e-9, "gap {gap}");
}

#[test]
fn chain_with_back_edge_stays_a_chain() {
    let g = simple(3, &[(0, 1), (1, 2), (2, 0)], Direction::TB);
    let l = layered(&g, &Options::default());
    assert!(cy(&l, 0) < cy(&l, 1) && cy(&l, 1) < cy(&l, 2));
    // The back edge's waypoint sits beside node 1; the ends stay aligned.
    assert!((cx(&l, 0) - cx(&l, 2)).abs() < 1e-3);
    assert!((cx(&l, 0) - cx(&l, 1)).abs() < 100.0);
    // The back edge runs upwards from node 2 to node 0.
    let route = &l.routes[2];
    assert!(route[0].y > route.last().unwrap().y);
    assert!(on_boundary(l.rects[&2], route[0]));
    assert!(on_boundary(l.rects[&0], *route.last().unwrap()));
}

#[test]
fn left_to_right_flows_along_x() {
    let g = simple(3, &[(0, 1), (1, 2)], Direction::LR);
    let l = layered(&g, &Options::default());
    assert!(l.rects[&0].x1 < l.rects[&1].x0 && l.rects[&1].x1 < l.rects[&2].x0);
    assert!((cy(&l, 0) - cy(&l, 1)).abs() < 1e-6);
    let g = simple(2, &[(0, 1)], Direction::RL);
    let l = layered(&g, &Options::default());
    assert!(cx(&l, 1) < cx(&l, 0));
    let g = simple(2, &[(0, 1)], Direction::BT);
    let l = layered(&g, &Options::default());
    assert!(cy(&l, 1) < cy(&l, 0));
}

#[test]
fn nested_subgraphs() {
    let mut g = simple(5, &[(0, 1), (1, 2), (2, 3), (3, 4)], Direction::TB);
    for (i, c) in [None, Some(0), Some(1), Some(1), None]
        .into_iter()
        .enumerate()
    {
        g.nodes[i].cluster = c;
    }
    let title = Size::new(40.0, 20.0);
    g.clusters = vec![
        Cluster {
            id: 0,
            parent: None,
            title,
            direction: None,
        },
        Cluster {
            id: 1,
            parent: Some(0),
            title,
            direction: Some(Direction::LR),
        },
    ];
    let l = layered(&g, &Options::default());
    let (outer, inner) = (l.clusters[&0], l.clusters[&1]);
    assert!(
        outer.x0 <= inner.x0
            && outer.y0 <= inner.y0
            && outer.x1 >= inner.x1
            && outer.y1 >= inner.y1
    );
    // Inner cluster flows left to right.
    assert!(l.rects[&2].x1 < l.rects[&3].x0);
    for id in [1, 2, 3] {
        assert!(outer.contains(l.rects[&id].center()));
    }
    assert!(!outer.contains(l.rects[&0].center()) && !outer.contains(l.rects[&4].center()));
    // The cluster reserves room for its title above the content.
    assert!(l.rects[&1].y0 - outer.y0 >= 20.0 + 24.0 - 1e-9);
}

#[test]
fn labels_get_room_and_a_position() {
    let mut g = simple(2, &[(0, 1)], Direction::TB);
    g.edges[0].label = Some(Size::new(60.0, 20.0));
    let l = layered(&g, &Options::default());
    let p = l.label_pos[0].expect("label position");
    assert!(p.y > l.rects[&0].y1 && p.y < l.rects[&1].y0);
    assert!(l.rects[&1].y0 - l.rects[&0].y1 >= 50.0 + 20.0);
}

#[test]
fn self_loops_parallel_edges_and_disconnected() {
    let g = simple(4, &[(0, 0), (0, 1), (0, 1), (1, 0), (2, 3)], Direction::TB);
    let l = layered(&g, &Options::default());
    for (i, e) in g.edges.iter().enumerate() {
        assert!(l.routes[i].len() >= 2, "edge {i}");
        assert!(on_boundary(l.rects[&e.from], l.routes[i][0]));
        assert!(on_boundary(l.rects[&e.to], *l.routes[i].last().unwrap()));
    }
    assert_ne!(l.routes[1], l.routes[2], "parallel edges share a route");
    assert_ne!(l.routes[1], l.routes[3]);
    assert!(!overlap(l.rects[&0], l.rects[&2]) && !overlap(l.rects[&1], l.rects[&3]));
    // The loop does not run into the next node of the same rank.
    let loop_right = l.routes[0].iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!(loop_right > l.rects[&0].x1);
}

#[test]
fn degenerate_input_never_panics() {
    let o = Options::default();
    assert!(layered(&Graph::default(), &o).rects.is_empty());
    let mut g = simple(1, &[(0, 0)], Direction::TB);
    assert_eq!(layered(&g, &o).rects.len(), 1);
    g.edges.push(Edge {
        from: 0,
        to: 99,
        min_len: 0,
        label: Some(Size::new(f64::NAN, -3.0)),
    });
    g.edges.push(Edge {
        from: 5,
        to: 6,
        min_len: u32::MAX,
        label: None,
    });
    g.nodes.push(Node {
        id: 0,
        size: Size::new(f64::INFINITY, f64::NAN),
        cluster: Some(42),
    });
    g.clusters.push(Cluster {
        id: 1,
        parent: Some(2),
        title: Size::ZERO,
        direction: None,
    });
    g.clusters.push(Cluster {
        id: 2,
        parent: Some(1),
        title: Size::ZERO,
        direction: None,
    });
    g.clusters.push(Cluster {
        id: 2,
        parent: Some(2),
        title: Size::ZERO,
        direction: None,
    });
    let l = layered(&g, &o);
    assert_eq!(l.routes.len(), g.edges.len());
    assert!(l.routes[1].is_empty() && l.routes[2].is_empty());
    let inc = place_incremental(
        &g,
        &HashMap::from([(0, Rect::new(f64::NAN, 0.0, 1.0, 1.0))]),
        &o,
    );
    assert_eq!(inc.rects.len(), 1);
}

#[test]
fn incremental_places_new_node_downstream_of_its_parent() {
    let g = simple(3, &[(0, 1), (0, 2)], Direction::TB);
    let o = Options::default();
    let full = layered(&g, &o);
    let fixed = HashMap::from([(0, full.rects[&0]), (1, full.rects[&1])]);
    let l = place_incremental(&g, &fixed, &o);
    assert_eq!(l.rects[&0], full.rects[&0]);
    assert!(l.rects[&2].y0 >= l.rects[&0].y1 + 50.0 - 1e-9);
    assert!(!overlap(l.rects[&1], l.rects[&2]));
}

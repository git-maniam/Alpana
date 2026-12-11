//! Brandes-Koepf coordinates and orthogonal routing: properties and goldens.

mod support;

use alp_layout::{
    layered, route_edges, CoordAlgo, Direction, Graph, Layout, Options, Point, Rect, Routing,
};
use proptest::prelude::*;
use support::{arb_graph, on_boundary, overlap, simple};

fn opts(coord: CoordAlgo, routing: Routing) -> Options {
    Options {
        coord,
        routing,
        ..Options::default()
    }
}

fn centre_along(r: Rect, d: Direction) -> f64 {
    let c = r.center();
    match d {
        Direction::TB => c.y,
        Direction::BT => -c.y,
        Direction::LR => c.x,
        Direction::RL => -c.x,
    }
}

fn axis_aligned(route: &[Point]) -> bool {
    route
        .windows(2)
        .all(|w| (w[0].x - w[1].x).abs() < 1e-6 || (w[0].y - w[1].y).abs() < 1e-6)
}

/// True when the segment passes through the interior of `r`.
fn segment_hits(a: Point, b: Point, r: Rect) -> bool {
    let e = 1e-6;
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    x0 < r.x1 - e && x1 > r.x0 + e && y0 < r.y1 - e && y1 > r.y0 + e
}

fn crossing_count(l: &Layout, g: &Graph, edge: usize, others: &[usize]) -> usize {
    let mut n = 0;
    let a = &l.routes[edge];
    for &o in others {
        let b = &l.routes[o];
        if g.edges[o].from == g.edges[edge].from
            || g.edges[o].to == g.edges[edge].to
            || g.edges[o].from == g.edges[edge].to
            || g.edges[o].to == g.edges[edge].from
        {
            continue;
        }
        for s in a.windows(2) {
            for t in b.windows(2) {
                if proper_cross(s[0], s[1], t[0], t[1]) {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Proper crossing of two axis-aligned segments (one horizontal, one vertical).
fn proper_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let e = 1e-6;
    let (ah, ch) = ((a.y - b.y).abs() < e, (c.y - d.y).abs() < e);
    if ah == ch {
        return false;
    }
    let ((h0, h1), (v0, v1)) = if ah {
        ((a, b), (c, d))
    } else {
        ((c, d), (a, b))
    };
    let (hx0, hx1) = (h0.x.min(h1.x), h0.x.max(h1.x));
    let (vy0, vy1) = (v0.y.min(v1.y), v0.y.max(v1.y));
    v0.x > hx0 + e && v0.x < hx1 - e && h0.y > vy0 + e && h0.y < vy1 - e
}

#[test]
fn bk_loop_back_edge_is_outside_nodes_and_crosses_nothing() {
    for dir in [Direction::TB, Direction::LR, Direction::BT, Direction::RL] {
        let g = simple(3, &[(0, 1), (1, 2), (2, 0)], dir);
        let l = layered(&g, &opts(CoordAlgo::BrandesKoepf, Routing::Orthogonal));
        let back = &l.routes[2];
        assert!(back.len() >= 4, "{dir:?} {back:?}");
        assert!(axis_aligned(back), "{back:?}");
        for (id, r) in &l.rects {
            for s in back.windows(2) {
                assert!(
                    !segment_hits(s[0], s[1], *r),
                    "{dir:?} back edge enters {id}"
                );
            }
        }
        assert!(on_boundary(l.rects[&2], back[0]));
        assert!(on_boundary(l.rects[&0], *back.last().unwrap()));
        assert_eq!(crossing_count(&l, &g, 2, &[0, 1]), 0, "{dir:?}");
    }
}

#[test]
fn bk_long_edge_runs_in_one_straight_column() {
    let g = simple(4, &[(0, 1), (1, 2), (2, 3), (0, 3)], Direction::TB);
    let l = layered(&g, &opts(CoordAlgo::BrandesKoepf, Routing::Orthogonal));
    let r = &l.routes[3];
    assert!(axis_aligned(r) && r.len() <= 6, "{r:?}");
    // One vertical run spans both intermediate ranks.
    let run = r
        .windows(2)
        .any(|w| (w[0].x - w[1].x).abs() < 1e-6 && (w[0].y - w[1].y).abs() > 150.0);
    assert!(run, "{r:?}");
}

#[test]
fn bk_diamond_is_symmetric_and_golden_routes_are_orthogonal() {
    let g = simple(4, &[(0, 1), (0, 2), (1, 3), (2, 3)], Direction::TB);
    let l = layered(&g, &opts(CoordAlgo::BrandesKoepf, Routing::Orthogonal));
    let (c0, c3) = (l.rects[&0].center().x, l.rects[&3].center().x);
    let mid = (l.rects[&1].center().x + l.rects[&2].center().x) / 2.0;
    assert!((c0 - mid).abs() < 1e-6 && (c3 - mid).abs() < 1e-6);
    for (i, r) in l.routes.iter().enumerate() {
        assert!(axis_aligned(r), "{r:?}");
        assert!(r.len() >= 2 && r.len() <= 4, "edge {i}: {r:?}");
        // Leaves the source downwards and enters the target downwards.
        assert!(r[1].y > r[0].y - 1e-9 && r[r.len() - 1].y > r[r.len() - 2].y - 1e-9);
    }
}

#[test]
fn defaults_are_barycentric_with_orthogonal_routing() {
    let g = simple(
        5,
        &[(0, 1), (0, 2), (1, 3), (2, 3), (3, 4), (4, 0)],
        Direction::TB,
    );
    let a = layered(&g, &Options::default());
    let b = layered(&g, &opts(CoordAlgo::Barycentric, Routing::Orthogonal));
    assert_eq!(a, b);
}

const COMBOS: [(CoordAlgo, Routing); 3] = [
    (CoordAlgo::BrandesKoepf, Routing::Polyline),
    (CoordAlgo::Barycentric, Routing::Orthogonal),
    (CoordAlgo::BrandesKoepf, Routing::Orthogonal),
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn nodes_never_overlap_and_clusters_hold(g in arb_graph(false, true)) {
        for (c, r) in COMBOS {
            let l = layered(&g, &opts(c, r));
            prop_assert_eq!(l.rects.len(), g.nodes.len());
            let rs: Vec<Rect> = g.nodes.iter().map(|n| l.rects[&n.id]).collect();
            for i in 0..rs.len() {
                for j in i + 1..rs.len() {
                    prop_assert!(!overlap(rs[i], rs[j]), "{c:?} {r:?}");
                }
            }
            for n in &g.nodes {
                if let Some(cl) = n.cluster {
                    let cr = l.clusters[&cl];
                    let q = l.rects[&n.id];
                    prop_assert!(cr.x0 <= q.x0 + 1e-6 && cr.x1 >= q.x1 - 1e-6);
                    prop_assert!(cr.y0 <= q.y0 + 1e-6 && cr.y1 >= q.y1 - 1e-6);
                }
            }
        }
    }

    #[test]
    fn dag_edges_flow_downstream(g in arb_graph(true, false)) {
        for (c, r) in COMBOS {
            let l = layered(&g, &opts(c, r));
            for e in &g.edges {
                if e.from != e.to {
                    let (a, b) = (l.rects[&e.from], l.rects[&e.to]);
                    prop_assert!(centre_along(a, g.direction) < centre_along(b, g.direction));
                }
            }
        }
    }

    #[test]
    fn deterministic(g in arb_graph(false, true)) {
        for (c, r) in COMBOS {
            let o = opts(c, r);
            prop_assert_eq!(layered(&g, &o), layered(&g, &o));
        }
    }

    #[test]
    fn orthogonal_routes_are_axis_aligned_and_touch_their_ends(g in arb_graph(false, true)) {
        for c in [CoordAlgo::Barycentric, CoordAlgo::BrandesKoepf] {
            let l = layered(&g, &opts(c, Routing::Orthogonal));
            for (i, e) in g.edges.iter().enumerate() {
                let route = &l.routes[i];
                prop_assert!(route.len() >= 2);
                prop_assert!(route.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
                prop_assert!(axis_aligned(route), "{route:?}");
                prop_assert!(on_boundary(l.rects[&e.from], route[0]), "{route:?}");
                prop_assert!(on_boundary(l.rects[&e.to], *route.last().unwrap()));
                prop_assert_eq!(l.label_pos[i].is_some(), e.label.is_some());
            }
            // Rerouting between fixed rectangles stays orthogonal too.
            let (routes, labels) = route_edges(&g, &l.rects, &l.clusters, &opts(c, Routing::Orthogonal));
            for (i, e) in g.edges.iter().enumerate() {
                prop_assert!(axis_aligned(&routes[i]), "{:?}", routes[i]);
                prop_assert!(on_boundary(l.rects[&e.from], routes[i][0]));
                prop_assert_eq!(labels[i].is_some(), e.label.is_some());
            }
        }
    }

    #[test]
    fn labels_lie_on_their_routes(g in arb_graph(false, true)) {
        let l = layered(&g, &opts(CoordAlgo::BrandesKoepf, Routing::Orthogonal));
        for (i, e) in g.edges.iter().enumerate() {
            let Some(p) = l.label_pos[i] else { continue };
            prop_assert!(e.label.is_some());
            let on = l.routes[i].windows(2).any(|w| {
                let (x0, x1) = (w[0].x.min(w[1].x), w[0].x.max(w[1].x));
                let (y0, y1) = (w[0].y.min(w[1].y), w[0].y.max(w[1].y));
                p.x >= x0 - 1e-6 && p.x <= x1 + 1e-6 && p.y >= y0 - 1e-6 && p.y <= y1 + 1e-6
            });
            prop_assert!(on, "label {p:?} off route {:?}", l.routes[i]);
        }
    }

    #[test]
    fn orthogonal_routes_avoid_foreign_nodes(g in arb_graph(false, false)) {
        for c in [CoordAlgo::Barycentric, CoordAlgo::BrandesKoepf] {
            let l = layered(&g, &opts(c, Routing::Orthogonal));
            for (i, e) in g.edges.iter().enumerate() {
                if e.from == e.to {
                    continue;
                }
                for n in &g.nodes {
                    if n.id == e.from || n.id == e.to {
                        continue;
                    }
                    for s in l.routes[i].windows(2) {
                        prop_assert!(
                            !segment_hits(s[0], s[1], l.rects[&n.id]),
                            "edge {i} enters {} ({:?}): {:?}", n.id, l.rects[&n.id], l.routes[i]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn orthogonal_edges_leave_and_enter_perpendicular(g in arb_graph(true, false)) {
        let l = layered(&g, &opts(CoordAlgo::BrandesKoepf, Routing::Orthogonal));
        for (i, e) in g.edges.iter().enumerate() {
            if e.from == e.to {
                continue;
            }
            let r = &l.routes[i];
            let vertical = matches!(g.direction, Direction::TB | Direction::BT);
            let first = (r[0].x - r[1].x).abs() < 1e-6;
            let last = (r[r.len() - 1].x - r[r.len() - 2].x).abs() < 1e-6;
            prop_assert_eq!(first, vertical, "{:?}", r);
            prop_assert_eq!(last, vertical, "{:?}", r);
        }
    }
}

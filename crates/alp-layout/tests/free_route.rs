//! Properties of the free orthogonal router.

use std::collections::HashMap;

use alp_layout::{route_orthogonal, Options, Point, Rect};
use proptest::prelude::*;

const EPS: f64 = 1e-6;

fn axis_aligned(route: &[Point]) -> bool {
    route
        .windows(2)
        .all(|w| (w[0].x - w[1].x).abs() < EPS || (w[0].y - w[1].y).abs() < EPS)
}

fn hits(route: &[Point], r: Rect) -> bool {
    route.windows(2).any(|w| {
        let (lox, hix) = (w[0].x.min(w[1].x), w[0].x.max(w[1].x));
        let (loy, hiy) = (w[0].y.min(w[1].y), w[0].y.max(w[1].y));
        lox < r.x1 - EPS && hix > r.x0 + EPS && loy < r.y1 - EPS && hiy > r.y0 + EPS
    })
}

fn on_boundary(p: Point, r: Rect) -> bool {
    let inside = p.x >= r.x0 - EPS && p.x <= r.x1 + EPS && p.y >= r.y0 - EPS && p.y <= r.y1 + EPS;
    inside
        && ((p.x - r.x0).abs() < EPS
            || (p.x - r.x1).abs() < EPS
            || (p.y - r.y0).abs() < EPS
            || (p.y - r.y1).abs() < EPS)
}

fn grid(cols: usize, rows: usize) -> HashMap<u64, Rect> {
    let mut m = HashMap::new();
    for r in 0..rows {
        for c in 0..cols {
            let (x, y) = (c as f64 * 160.0, r as f64 * 120.0);
            m.insert((r * cols + c) as u64, Rect::new(x, y, x + 100.0, y + 60.0));
        }
    }
    m
}

/// Routes `edges` among grid cells with every other cell an obstacle and
/// checks the invariants; returns the routes.
fn check(cols: usize, rows: usize, edges: &[(u64, u64)]) -> Vec<Vec<Point>> {
    let rects = grid(cols, rows);
    let mut ids: Vec<u64> = rects.keys().copied().collect();
    ids.sort_unstable();
    let obstacles: Vec<Rect> = ids.iter().map(|i| rects[i]).collect();
    let o = Options::default();
    let routes = route_orthogonal(edges, &rects, &obstacles, &o);
    assert_eq!(routes.len(), edges.len());
    for (&(a, b), route) in edges.iter().zip(&routes) {
        assert!(route.len() >= 2, "route {a}->{b} is empty");
        assert!(axis_aligned(route), "route {a}->{b} is not axis-aligned");
        assert!(on_boundary(route[0], rects[&a]), "start off {a}");
        assert!(
            on_boundary(*route.last().unwrap(), rects[&b]),
            "end off {b}"
        );
        if a != b {
            for (&id, &r) in &rects {
                assert!(
                    !hits(route, r),
                    "route {a}->{b} enters node {id}: {route:?}"
                );
            }
        }
    }
    assert_eq!(routes, route_orthogonal(edges, &rects, &obstacles, &o));
    routes
}

#[test]
fn straight_neighbours_have_no_bends() {
    let routes = check(3, 1, &[(0, 1)]);
    assert_eq!(routes[0].len(), 2);
}

#[test]
fn routes_around_a_blocking_node() {
    // 0 and 2 are in one row with 1 between them.
    let routes = check(3, 1, &[(0, 2)]);
    assert!(routes[0].len() > 2);
}

#[test]
fn diagonal_neighbours_use_one_or_two_bends() {
    let routes = check(2, 2, &[(0, 3)]);
    assert!(routes[0].len() <= 4, "{:?}", routes[0]);
}

#[test]
fn parallel_edges_get_separate_tracks() {
    let routes = check(2, 1, &[(0, 1), (0, 1), (1, 0)]);
    for i in 0..routes.len() {
        for j in i + 1..routes.len() {
            let (a, b) = (&routes[i], &routes[j]);
            let same = a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.distance(*q) < 0.5);
            assert!(!same, "edges {i} and {j} coincide");
        }
    }
}

#[test]
fn parallel_z_routes_do_not_share_segments() {
    // Offset rows force Z routes with a shared middle column.
    let mut rects = HashMap::new();
    rects.insert(0, Rect::new(0.0, 0.0, 100.0, 60.0));
    rects.insert(1, Rect::new(300.0, 100.0, 400.0, 160.0));
    rects.insert(2, Rect::new(0.0, 200.0, 100.0, 260.0));
    rects.insert(3, Rect::new(300.0, 300.0, 400.0, 360.0));
    let edges = [(0, 1), (2, 3), (0, 3)];
    let routes = route_orthogonal(&edges, &rects, &[], &Options::default());
    let vertical: Vec<(f64, f64, f64)> = routes
        .iter()
        .flat_map(|r| r.windows(2))
        .filter(|w| (w[0].x - w[1].x).abs() < EPS && (w[0].y - w[1].y).abs() > EPS)
        .map(|w| (w[0].x, w[0].y.min(w[1].y), w[0].y.max(w[1].y)))
        .collect();
    for (i, a) in vertical.iter().enumerate() {
        for b in &vertical[i + 1..] {
            let overlap = a.2.min(b.2) - a.1.max(b.1) > EPS;
            assert!(
                !(overlap && (a.0 - b.0).abs() < 0.5),
                "{a:?} overlaps {b:?}"
            );
        }
    }
}

#[test]
fn unknown_ids_and_self_loops() {
    let rects = grid(2, 1);
    let routes = route_orthogonal(&[(0, 9), (1, 1)], &rects, &[], &Options::default());
    assert!(routes[0].is_empty());
    assert!(axis_aligned(&routes[1]) && routes[1].len() >= 2);
}

#[test]
fn enclosing_obstacles_are_ignored() {
    let rects = grid(2, 1);
    let lane = Rect::new(-50.0, -50.0, 400.0, 150.0);
    let routes = route_orthogonal(&[(0, 1)], &rects, &[lane], &Options::default());
    assert_eq!(routes[0].len(), 2);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn grid_routes_avoid_nodes(
        cols in 2usize..6,
        rows in 1usize..5,
        pairs in proptest::collection::vec((0u64..30, 0u64..30), 1..12),
    ) {
        let n = (cols * rows) as u64;
        let edges: Vec<(u64, u64)> = pairs.into_iter().map(|(a, b)| (a % n, b % n)).collect();
        check(cols, rows, &edges);
    }
}

#[test]
fn many_edges_on_a_large_grid_are_fast() {
    let rects = grid(20, 15);
    let mut ids: Vec<u64> = rects.keys().copied().collect();
    ids.sort_unstable();
    let obstacles: Vec<Rect> = ids.iter().map(|i| rects[i]).collect();
    let edges: Vec<(u64, u64)> = (0..300u64).map(|i| (i % 300, (i * 7 + 13) % 300)).collect();
    let start = std::time::Instant::now();
    let routes = route_orthogonal(&edges, &rects, &obstacles, &Options::default());
    let took = start.elapsed();
    assert!(routes.iter().all(|r| axis_aligned(r)));
    let budget = if cfg!(debug_assertions) {
        20_000
    } else {
        2_000
    };
    assert!(took.as_millis() < budget, "300 edges took {took:?}");
}

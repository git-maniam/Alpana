//! Property tests: random (including cyclic) graphs.

mod support;

use std::collections::HashMap;

use alp_layout::{layered, place_incremental, route_edges, Direction, Graph, Options, Rect};
use proptest::prelude::*;
use support::{arb_graph, on_boundary, overlap};

fn centre_along(r: Rect, d: Direction) -> f64 {
    let c = r.center();
    match d {
        Direction::TB => c.y,
        Direction::BT => -c.y,
        Direction::LR => c.x,
        Direction::RL => -c.x,
    }
}

fn chain(g: &Graph, mut c: Option<u32>) -> Vec<u32> {
    let mut out = Vec::new();
    while let Some(id) = c {
        out.push(id);
        c = g
            .clusters
            .iter()
            .find(|x| x.id == id)
            .and_then(|x| x.parent);
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn nodes_never_overlap(g in arb_graph(false, true)) {
        let l = layered(&g, &Options::default());
        prop_assert_eq!(l.rects.len(), g.nodes.len());
        let r: Vec<Rect> = g.nodes.iter().map(|n| l.rects[&n.id]).collect();
        for i in 0..r.len() {
            for j in i + 1..r.len() {
                prop_assert!(!overlap(r[i], r[j]), "{:?} vs {:?}", r[i], r[j]);
            }
        }
        prop_assert_eq!(l.routes.len(), g.edges.len());
        prop_assert_eq!(l.label_pos.len(), g.edges.len());
    }

    #[test]
    fn dag_edges_flow_downstream(g in arb_graph(true, false)) {
        let l = layered(&g, &Options::default());
        for e in &g.edges {
            if e.from != e.to {
                let (a, b) = (l.rects[&e.from], l.rects[&e.to]);
                prop_assert!(centre_along(a, g.direction) < centre_along(b, g.direction));
            }
        }
    }

    #[test]
    fn clusters_contain_members_and_do_not_overlap(g in arb_graph(false, true)) {
        let l = layered(&g, &Options::default());
        for n in &g.nodes {
            let r = l.rects[&n.id];
            let inside = chain(&g, n.cluster);
            for c in &g.clusters {
                let cr = l.clusters[&c.id];
                if inside.contains(&c.id) {
                    prop_assert!(cr.contains_rect_loose(r), "{cr:?} !> {r:?}");
                } else {
                    prop_assert!(!overlap(cr, r), "outsider in cluster {}", c.id);
                }
            }
        }
        for a in &g.clusters {
            for b in &g.clusters {
                let related = chain(&g, Some(a.id)).contains(&b.id) || chain(&g, Some(b.id)).contains(&a.id);
                if a.id < b.id && !related {
                    prop_assert!(!overlap(l.clusters[&a.id], l.clusters[&b.id]));
                }
            }
        }
    }

    #[test]
    fn layout_is_deterministic(g in arb_graph(false, true)) {
        let o = Options::default();
        prop_assert_eq!(layered(&g, &o), layered(&g, &o));
    }

    #[test]
    fn route_endpoints_touch_rects(g in arb_graph(false, true)) {
        let l = layered(&g, &Options::default());
        for (i, e) in g.edges.iter().enumerate() {
            let route = &l.routes[i];
            prop_assert!(route.len() >= 2);
            prop_assert!(route.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
            prop_assert!(on_boundary(l.rects[&e.from], route[0]));
            prop_assert!(on_boundary(l.rects[&e.to], *route.last().unwrap()));
            prop_assert_eq!(l.label_pos[i].is_some(), e.label.is_some());
        }
        let (routes, labels) = route_edges(&g, &l.rects, &l.clusters, &Options::default());
        prop_assert_eq!(routes.len(), g.edges.len());
        prop_assert_eq!(labels.len(), g.edges.len());
        for (i, e) in g.edges.iter().enumerate() {
            prop_assert!(on_boundary(l.rects[&e.from], routes[i][0]));
            prop_assert!(on_boundary(l.rects[&e.to], *routes[i].last().unwrap()));
        }
    }

    #[test]
    fn incremental_keeps_fixed_and_never_overlaps(
        g in arb_graph(false, true),
        keep in proptest::collection::vec(any::<bool>(), 14),
    ) {
        let o = Options::default();
        let full = layered(&g, &o);
        let mut fixed: HashMap<u64, Rect> = HashMap::new();
        for (i, n) in g.nodes.iter().enumerate() {
            if keep[i % keep.len()] {
                fixed.insert(n.id, full.rects[&n.id]);
            }
        }
        let l = place_incremental(&g, &fixed, &o);
        prop_assert_eq!(l.rects.len(), g.nodes.len());
        for (id, r) in &fixed {
            prop_assert_eq!(l.rects[id], *r);
        }
        let r: Vec<Rect> = g.nodes.iter().map(|n| l.rects[&n.id]).collect();
        for i in 0..r.len() {
            for j in i + 1..r.len() {
                prop_assert!(!overlap(r[i], r[j]));
            }
        }
        prop_assert_eq!(l.routes.len(), g.edges.len());
        // From scratch (nothing fixed) everything is still placed.
        let l0 = place_incremental(&g, &HashMap::new(), &o);
        prop_assert_eq!(l0.rects.len(), g.nodes.len());
    }
}

trait RectExt {
    fn contains_rect_loose(&self, other: Rect) -> bool;
}

impl RectExt for Rect {
    fn contains_rect_loose(&self, o: Rect) -> bool {
        let e = 1e-6;
        self.x0 <= o.x0 + e && self.y0 <= o.y0 + e && self.x1 >= o.x1 - e && self.y1 >= o.y1 - e
    }
}

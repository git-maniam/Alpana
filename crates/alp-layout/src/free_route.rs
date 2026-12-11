//! Free orthogonal router for arbitrary rectangles.
//!
//! For every edge the router first tries cheap candidates between the sides
//! of the two end rectangles (straight, L, Z and U shapes) and keeps the one
//! with the fewest obstacle hits, then the fewest bends, then the shortest
//! length. If every candidate hits an obstacle it runs A* with a bend
//! penalty on a sparse grid made of the borders of the nearby rectangles.
//! Afterwards ports that share a side are spread along it and overlapping
//! parallel segments are nudged apart, so parallel edges get separate
//! tracks. Everything is deterministic: no hash order is observable.
//!
//! Obstacles that contain an end rectangle (the end rectangle itself, a lane
//! band or a cluster box around it) are ignored for that edge. When no
//! obstacle-free route exists the best candidate (with hits) is returned.

mod astar;
mod cand;
mod geom;
mod post;

use std::collections::{BTreeMap, HashMap};

use kurbo::{Point, Rect};

use crate::route::LOOP_REACH;
use crate::Options;
use geom::{count_hits, length, EPS};

/// True if `outer` contains `inner` (borders may touch).
fn encloses(outer: Rect, inner: Rect) -> bool {
    outer.x0 <= inner.x0 + EPS
        && outer.y0 <= inner.y0 + EPS
        && outer.x1 >= inner.x1 - EPS
        && outer.y1 >= inner.y1 - EPS
}

/// The obstacles that matter for an edge between `ra` and `rb`.
fn relevant(obstacles: &[Rect], ra: Rect, rb: Rect) -> Vec<Rect> {
    obstacles
        .iter()
        .copied()
        .filter(|r| {
            r.x0.is_finite()
                && r.y0.is_finite()
                && r.x1.is_finite()
                && r.y1.is_finite()
                && !encloses(*r, ra)
                && !encloses(*r, rb)
        })
        .collect()
}

fn bends(path: &[Point]) -> usize {
    path.len().saturating_sub(2)
}

/// Squared-off loop on the right side of `r`; `k` loops came before it.
fn self_loop(r: Rect, k: usize) -> Vec<Point> {
    let reach = LOOP_REACH + 8.0 * k as f64;
    let (cy, q) = (r.center().y, r.height() / 4.0);
    vec![
        Point::new(r.x1, cy - q),
        Point::new(r.x1 + reach, cy - q),
        Point::new(r.x1 + reach, cy + q),
        Point::new(r.x1, cy + q),
    ]
}

/// Best route for one edge between `ra` and `rb`.
fn route_one(
    ra: Rect,
    rb: Rect,
    obstacles: &[Rect],
    slot: (usize, usize),
    margin: f64,
) -> Vec<Point> {
    let rel = relevant(obstacles, ra, rb);
    let mut blockers = rel.clone();
    blockers.extend([ra, rb]);
    let mut best: Option<((usize, usize, f64), Vec<Point>)> = None;
    for path in cand::candidates(ra, rb, slot.0, slot.1) {
        let score = (count_hits(&path, &blockers), bends(&path), length(&path));
        let better = best.as_ref().is_none_or(|(b, _)| {
            (score.0, score.1)
                .cmp(&(b.0, b.1))
                .then(score.2.total_cmp(&b.2))
                .is_lt()
        });
        if better {
            best = Some((score, path));
        }
    }
    if best.as_ref().is_none_or(|(s, _)| s.0 > 0) {
        if let Some(p) = astar::search(ra, rb, &rel, margin) {
            return p;
        }
    }
    best.map(|(_, p)| p).unwrap_or_default()
}

/// See [`crate::route_orthogonal`].
pub(crate) fn route(
    edges: &[(u64, u64)],
    rects: &HashMap<u64, Rect>,
    obstacles: &[Rect],
    o: &Options,
) -> Vec<Vec<Point>> {
    let margin = (o.node_spacing / 4.0).clamp(6.0, 20.0);
    let mut totals: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    for &(a, b) in edges {
        if a != b && rects.contains_key(&a) && rects.contains_key(&b) {
            *totals.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut seen: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    let mut loops: BTreeMap<u64, usize> = BTreeMap::new();
    let mut routes = Vec::with_capacity(edges.len());
    let mut ends: Vec<Option<(Rect, Rect)>> = Vec::with_capacity(edges.len());
    for &(a, b) in edges {
        let (Some(&ra), Some(&rb)) = (rects.get(&a), rects.get(&b)) else {
            routes.push(Vec::new());
            ends.push(None);
            continue;
        };
        if a == b {
            let k = loops.entry(a).or_default();
            routes.push(self_loop(ra, *k));
            *k += 1;
            ends.push(None);
            continue;
        }
        let key = (a.min(b), a.max(b));
        let idx = seen.entry(key).or_default();
        let slot = (*idx, totals[&key]);
        *idx += 1;
        routes.push(route_one(ra, rb, obstacles, slot, margin));
        ends.push(Some((ra, rb)));
    }
    let hits = |i: usize, path: &[Point]| match ends[i] {
        Some((ra, rb)) => {
            let mut blockers = relevant(obstacles, ra, rb);
            blockers.extend([ra, rb]);
            count_hits(path, &blockers)
        }
        None => 0,
    };
    post::spread_ports(&mut routes, edges, &ends, &hits);
    post::nudge(&mut routes, &hits);
    routes
}

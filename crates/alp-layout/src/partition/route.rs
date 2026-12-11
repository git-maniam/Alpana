//! Edge routes and label positions of a partitioned layout.

use std::collections::HashMap;

use kurbo::{Point, Rect};

use crate::route::{boundary_point, LOOP_REACH};
use crate::{place_labels, route_orthogonal, Graph, Options, Routing};

/// What the router needs to know about the ranks of a layout.
pub(super) struct RankInfo {
    /// Rank index of every node.
    pub rank_of: HashMap<u64, usize>,
    /// Extent of each rank along the flow axis.
    pub spans: Vec<(f64, f64)>,
    /// True when the flow runs along x (LR/RL).
    pub horizontal: bool,
}

/// Merged blocked intervals (cross axis) of every rank, grown by `margin`.
fn blocked(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    info: &RankInfo,
    margin: f64,
) -> Vec<Vec<(f64, f64)>> {
    let mut per_rank: Vec<Vec<(f64, f64)>> = vec![Vec::new(); info.spans.len()];
    for n in &g.nodes {
        let (Some(r), Some(&k)) = (rects.get(&n.id), info.rank_of.get(&n.id)) else {
            continue;
        };
        let (lo, hi) = if info.horizontal {
            (r.y0, r.y1)
        } else {
            (r.x0, r.x1)
        };
        per_rank[k].push((lo - margin, hi + margin));
    }
    for v in &mut per_rank {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for &(lo, hi) in v.iter() {
            match merged.last_mut() {
                Some(m) if lo <= m.1 => m.1 = m.1.max(hi),
                _ => merged.push((lo, hi)),
            }
        }
        *v = merged;
    }
    per_rank
}

/// Moves `t` out of the blocked intervals, to the nearer free side.
fn free_near(t: f64, intervals: &[(f64, f64)]) -> f64 {
    match intervals.iter().find(|(lo, hi)| t > *lo && t < *hi) {
        Some(&(lo, hi)) if t - lo <= hi - t => lo,
        Some(&(_, hi)) => hi,
        None => t,
    }
}

fn polyline(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    info: &RankInfo,
    o: &Options,
) -> Vec<Vec<Point>> {
    let gaps = blocked(g, rects, info, o.node_spacing / 2.0);
    let mut loops: HashMap<u64, usize> = HashMap::new();
    g.edges
        .iter()
        .map(|e| {
            let (Some(&ra), Some(&rb)) = (rects.get(&e.from), rects.get(&e.to)) else {
                return Vec::new();
            };
            if e.from == e.to {
                let k = loops.entry(e.from).or_default();
                let reach = LOOP_REACH + 8.0 * *k as f64;
                *k += 1;
                let (cy, q) = (ra.center().y, ra.height() / 4.0);
                return vec![
                    Point::new(ra.x1, cy - q),
                    Point::new(ra.x1 + reach, cy - q),
                    Point::new(ra.x1 + reach, cy + q),
                    Point::new(ra.x1, cy + q),
                ];
            }
            let (Some(&k0), Some(&k1)) = (info.rank_of.get(&e.from), info.rank_of.get(&e.to))
            else {
                return Vec::new();
            };
            let (ca, cb) = (ra.center(), rb.center());
            let cross = |p: Point| if info.horizontal { p.y } else { p.x };
            let mut mid = Vec::new();
            let span = k1 as f64 - k0 as f64;
            let step: isize = if k1 > k0 { 1 } else { -1 };
            let mut k = k0 as isize + step;
            while span.abs() > 1.0 && k != k1 as isize {
                let f = (k as f64 - k0 as f64) / span;
                let t = free_near(cross(ca) + f * (cross(cb) - cross(ca)), &gaps[k as usize]);
                let (lo, hi) = info.spans[k as usize];
                let (enter, leave) = if step > 0 { (lo, hi) } else { (hi, lo) };
                for fl in [enter, leave] {
                    mid.push(if info.horizontal {
                        Point::new(fl, t)
                    } else {
                        Point::new(t, fl)
                    });
                }
                k += step;
            }
            let first = mid.first().copied().unwrap_or(cb);
            let last = mid.last().copied().unwrap_or(ca);
            let mut path = vec![boundary_point(ra, first)];
            path.extend(mid);
            path.push(boundary_point(rb, last));
            path
        })
        .collect()
}

/// Routes every edge of `g` and places its label.
pub(super) fn route_all(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    info: &RankInfo,
    o: &Options,
) -> (Vec<Vec<Point>>, Vec<Option<Point>>) {
    let routes = match o.routing {
        Routing::Polyline => polyline(g, rects, info, o),
        Routing::Orthogonal => {
            let pairs: Vec<(u64, u64)> = g.edges.iter().map(|e| (e.from, e.to)).collect();
            let mut ids: Vec<u64> = rects.keys().copied().collect();
            ids.sort_unstable();
            let obstacles: Vec<Rect> = ids.iter().map(|i| rects[i]).collect();
            route_orthogonal(&pairs, rects, &obstacles, o)
        }
    };
    let sizes: Vec<_> = g.edges.iter().map(|e| e.label).collect();
    let nodes: Vec<Rect> = g
        .nodes
        .iter()
        .filter_map(|n| rects.get(&n.id).copied())
        .collect();
    let labels = place_labels(&routes, &sizes, &nodes);
    (routes, labels)
}

//! Edge routing: polylines from boundary to boundary through waypoints.

use std::collections::HashMap;

use kurbo::{Point, Rect, Vec2};

use crate::{Direction, Graph, Options, Routing};

/// Reach of a self loop beyond the right border of its node.
pub(crate) const LOOP_REACH: f64 = 20.0;
/// Distance between parallel edges that share a straight route.
const PARALLEL_STEP: f64 = 16.0;

/// Waypoints and label position computed by a layout for one edge.
#[derive(Clone, Debug, Default)]
pub(crate) struct Waypoints {
    /// Points between the endpoints, in `from -> to` order.
    pub points: Vec<Point>,
    /// Label centre, when the layout reserved one.
    pub label: Option<Point>,
    /// Flow direction of the level the chain was laid out in.
    pub dir: Direction,
    /// True when both ends are direct items of that level (no cluster in
    /// between), so the chain is consistent with the end rectangles.
    pub local: bool,
}

/// Route and label centre of the `k`-th self loop of a node.
pub(crate) fn self_loop(ra: Rect, k: usize, has_label: bool) -> (Vec<Point>, Option<Point>) {
    let reach = LOOP_REACH + 8.0 * k as f64;
    let (cy, q) = (ra.center().y, ra.height() / 4.0);
    let route = vec![
        Point::new(ra.x1, cy - q),
        Point::new(ra.x1 + reach, cy - q),
        Point::new(ra.x1 + reach, cy + q),
        Point::new(ra.x1, cy + q),
    ];
    (route, has_label.then(|| Point::new(ra.x1 + reach, cy)))
}

/// Point where the ray from the centre of `r` towards `target` leaves `r`.
pub(crate) fn boundary_point(r: Rect, target: Point) -> Point {
    let c = r.center();
    let d = target - c;
    let tx = if d.x.abs() > 0.0 {
        r.width() / 2.0 / d.x.abs()
    } else {
        f64::INFINITY
    };
    let ty = if d.y.abs() > 0.0 {
        r.height() / 2.0 / d.y.abs()
    } else {
        f64::INFINITY
    };
    let t = tx.min(ty);
    if t.is_finite() {
        c + d * t
    } else {
        c
    }
}

fn length(path: &[Point]) -> f64 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Point halfway along the polyline.
fn midpoint(path: &[Point]) -> Option<Point> {
    let half = length(path) / 2.0;
    let mut acc = 0.0;
    for w in path.windows(2) {
        let l = w[0].distance(w[1]);
        if acc + l >= half && l > 0.0 {
            return Some(w[0].lerp(w[1], (half - acc) / l));
        }
        acc += l;
    }
    path.first().copied()
}

/// Routes every edge. `way` maps an edge index to its layout waypoints.
pub(crate) fn route_all(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    boxes: &HashMap<u32, Rect>,
    way: &HashMap<usize, Waypoints>,
    o: &Options,
) -> (Vec<Vec<Point>>, Vec<Option<Point>>) {
    if o.routing == Routing::Orthogonal {
        return crate::route_orth::route_all(g, rects, boxes, way, o);
    }
    // Parallel groups: unordered endpoint pair -> edge indices.
    let mut groups: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    for (i, e) in g.edges.iter().enumerate() {
        let ok = rects.contains_key(&e.from) && rects.contains_key(&e.to) && e.from != e.to;
        if ok && way.get(&i).is_none_or(|w| w.points.is_empty()) {
            groups
                .entry((e.from.min(e.to), e.from.max(e.to)))
                .or_default()
                .push(i);
        }
    }
    let mut loops: HashMap<u64, usize> = HashMap::new();
    let mut routes = Vec::with_capacity(g.edges.len());
    let mut labels = Vec::with_capacity(g.edges.len());
    for (i, e) in g.edges.iter().enumerate() {
        let (Some(&ra), Some(&rb)) = (rects.get(&e.from), rects.get(&e.to)) else {
            routes.push(Vec::new());
            labels.push(None);
            continue;
        };
        if e.from == e.to {
            let k = loops.entry(e.from).or_insert(0);
            let (route, label) = self_loop(ra, *k, e.label.is_some());
            *k += 1;
            routes.push(route);
            labels.push(label);
            continue;
        }
        let w = way.get(&i);
        let mut mid: Vec<Point> = w.map(|w| w.points.clone()).unwrap_or_default();
        if mid.is_empty() {
            let group = &groups[&(e.from.min(e.to), e.from.max(e.to))];
            if group.len() > 1 {
                let k = group.iter().position(|&x| x == i).unwrap_or(0);
                let (lo, hi) = (rects[&e.from.min(e.to)], rects[&e.from.max(e.to)]);
                let dir = hi.center() - lo.center();
                let norm = dir.hypot();
                if norm > 0.0 {
                    let perp = Vec2::new(-dir.y, dir.x) / norm;
                    let off = (k as f64 - (group.len() - 1) as f64 / 2.0) * PARALLEL_STEP;
                    mid.push(ra.center().midpoint(rb.center()) + perp * off);
                }
            }
        }
        let first = mid.first().copied().unwrap_or(rb.center());
        let last = mid.last().copied().unwrap_or(ra.center());
        let mut path = Vec::with_capacity(mid.len() + 2);
        path.push(boundary_point(ra, first));
        path.extend(mid);
        path.push(boundary_point(rb, last));
        let label = e
            .label
            .and_then(|_| w.and_then(|w| w.label).or_else(|| midpoint(&path)));
        routes.push(path);
        labels.push(label);
    }
    (routes, labels)
}

//! Generic edge-label placement: slides every label along its own route to
//! the spot least cluttered by nodes, other routes and earlier labels.

use kurbo::{Point, Rect, Size};

/// Fractions of the route length tried for a label, best first.
const STEPS: [f64; 9] = [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74, 0.18, 0.82];
/// Weight of a label overlapping a node or another label (a crossing route counts 1).
const SOLID: usize = 3;

/// See [`crate::place_labels`].
pub(crate) fn place(
    routes: &[Vec<Point>],
    sizes: &[Option<Size>],
    nodes: &[Rect],
) -> Vec<Option<Point>> {
    let bounds: Vec<Option<Rect>> = routes.iter().map(|r| bbox(r)).collect();
    let mut placed: Vec<Rect> = Vec::new();
    let mut out = Vec::with_capacity(routes.len());
    for (i, route) in routes.iter().enumerate() {
        let Some(size) = sizes.get(i).copied().flatten().map(crate::prep::clean) else {
            out.push(None);
            continue;
        };
        if route.len() < 2 {
            out.push(route.first().copied());
            continue;
        }
        let mut best: Option<(usize, Point)> = None;
        for t in STEPS {
            let at = point_at(route, t);
            let rect = Rect::from_center_size(at, size);
            let score = clutter(rect, i, routes, &bounds, nodes, &placed);
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, at));
            }
            if score == 0 {
                break;
            }
        }
        let at = best.map(|(_, p)| p);
        if let Some(p) = at {
            placed.push(Rect::from_center_size(p, size));
        }
        out.push(at);
    }
    out
}

fn bbox(route: &[Point]) -> Option<Rect> {
    let first = *route.first()?;
    Some(
        route
            .iter()
            .fold(Rect::from_points(first, first), |r, &p| r.union_pt(p)),
    )
}

fn clutter(
    rect: Rect,
    own: usize,
    routes: &[Vec<Point>],
    bounds: &[Option<Rect>],
    nodes: &[Rect],
    placed: &[Rect],
) -> usize {
    let mut n = nodes.iter().filter(|r| overlaps(rect, **r)).count() * SOLID;
    n += placed.iter().filter(|r| overlaps(rect, **r)).count() * SOLID;
    for (j, route) in routes.iter().enumerate() {
        if j == own || !bounds[j].is_some_and(|b| touches(rect, b)) {
            continue;
        }
        n += route
            .windows(2)
            .filter(|w| segment_hits(rect, w[0], w[1]))
            .count();
    }
    n
}

pub(crate) fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

/// Does the segment `p`-`q` touch `r` (Liang–Barsky)?
pub(crate) fn segment_hits(r: Rect, p: Point, q: Point) -> bool {
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (pk, qk) in [
        (-dx, p.x - r.x0),
        (dx, r.x1 - p.x),
        (-dy, p.y - r.y0),
        (dy, r.y1 - p.y),
    ] {
        if pk == 0.0 {
            if qk < 0.0 {
                return false;
            }
        } else {
            let t = qk / pk;
            if pk < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Point at fraction `frac` of the polyline's length.
pub(crate) fn point_at(route: &[Point], frac: f64) -> Point {
    let total: f64 = route.windows(2).map(|w| (w[1] - w[0]).hypot()).sum();
    let mut left = total * frac;
    for w in route.windows(2) {
        let l = (w[1] - w[0]).hypot();
        if l > 0.0 && l >= left {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    route[route.len() - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_through_rect_hits_and_beside_misses() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(segment_hits(
            r,
            Point::new(-5.0, 5.0),
            Point::new(15.0, 5.0)
        ));
        assert!(!segment_hits(
            r,
            Point::new(-5.0, 20.0),
            Point::new(15.0, 20.0)
        ));
    }

    #[test]
    fn point_at_walks_the_polyline() {
        let route = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        let p = point_at(&route, 0.5);
        assert!((p.x - 10.0).abs() < 1e-9 && p.y.abs() < 1e-9);
    }

    #[test]
    fn label_slides_off_a_crossing_route() {
        let a = vec![Point::new(0.0, 0.0), Point::new(0.0, 100.0)];
        let b = vec![Point::new(-50.0, 50.0), Point::new(50.0, 50.0)];
        let out = place(&[a, b], &[Some(Size::new(20.0, 10.0)), None], &[]);
        let p = out[0].expect("label");
        assert!(
            (p.y - 50.0).abs() > 5.0,
            "label still on the crossing: {p:?}"
        );
        assert!(out[1].is_none());
    }
}

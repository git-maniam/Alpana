//! Pure geometry on edge routes (polylines): hit distance, rectangle tests and midpoints.

use kurbo::{Point, Rect};

/// Distance from `p` to the segment `a`-`b`.
pub fn dist_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let len2 = ab.hypot2();
    if len2 <= f64::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Distance from `p` to the polyline `pts`. `f64::INFINITY` for an empty route.
pub fn dist_to_polyline(p: Point, pts: &[Point]) -> f64 {
    match pts {
        [] => f64::INFINITY,
        [only] => p.distance(*only),
        _ => pts
            .windows(2)
            .map(|w| dist_to_segment(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// Bounding box of the points, or `None` for an empty slice.
pub fn polyline_bbox(pts: &[Point]) -> Option<Rect> {
    let mut it = pts.iter();
    let first = it.next()?;
    Some(it.fold(Rect::from_points(*first, *first), |r, p| r.union_pt(*p)))
}

/// True when the segment `a`-`b` touches the rectangle (Liang-Barsky clipping).
pub fn segment_intersects_rect(a: Point, b: Point, r: Rect) -> bool {
    let r = r.abs();
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let d = b - a;
    for (p, q) in [
        (-d.x, a.x - r.x0),
        (d.x, r.x1 - a.x),
        (-d.y, a.y - r.y0),
        (d.y, r.y1 - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return false;
                }
                t1 = t1.min(t);
            }
        }
    }
    t0 <= t1
}

/// True when any part of the polyline touches `r`.
pub fn polyline_intersects_rect(pts: &[Point], r: Rect) -> bool {
    match pts {
        [] => false,
        [only] => r.abs().contains(*only),
        _ => pts
            .windows(2)
            .any(|w| segment_intersects_rect(w[0], w[1], r)),
    }
}

/// True when every point of the polyline lies inside `r`.
pub fn polyline_inside_rect(pts: &[Point], r: Rect) -> bool {
    !pts.is_empty() && pts.iter().all(|p| r.abs().contains(*p))
}

/// The point halfway along the polyline's length (where an edge label sits).
pub fn polyline_midpoint(pts: &[Point]) -> Option<Point> {
    let total: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if pts.len() < 2 || total <= f64::EPSILON {
        return pts.first().copied();
    }
    let mut left = total / 2.0;
    for w in pts.windows(2) {
        let seg = w[0].distance(w[1]);
        if left <= seg && seg > 0.0 {
            return Some(w[0].lerp(w[1], left / seg));
        }
        left -= seg;
    }
    pts.last().copied()
}

/// Nearest segment index (`0..pts.len()-1`), projection point on that segment, and distance.
pub fn nearest_segment(p: Point, pts: &[Point]) -> Option<(usize, Point, f64)> {
    if pts.len() < 2 {
        return None;
    }
    let mut best: Option<(usize, Point, f64)> = None;
    for (i, w) in pts.windows(2).enumerate() {
        let ab = w[1] - w[0];
        let len2 = ab.hypot2();
        let proj = if len2 <= f64::EPSILON {
            w[0]
        } else {
            let t = ((p - w[0]).dot(ab) / len2).clamp(0.0, 1.0);
            w[0] + ab * t
        };
        let d = p.distance(proj);
        if best.is_none_or(|(_, _, bd)| d < bd) {
            best = Some((i, proj, d));
        }
    }
    best
}

/// Index (`1..pts.len()-1`) of an interior bend vertex within `tol` of `p`, if any.
pub fn hit_interior_vertex(p: Point, pts: &[Point], tol: f64) -> Option<usize> {
    if pts.len() < 3 {
        return None;
    }
    pts[1..pts.len() - 1]
        .iter()
        .enumerate()
        .map(|(i, v)| (i + 1, v.distance(p)))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Segment index (`0..pts.len()-1`) whose midpoint is within `tol` of `p`, if any.
pub fn hit_segment_midpoint(p: Point, pts: &[Point], tol: f64) -> Option<usize> {
    if pts.len() < 2 {
        return None;
    }
    pts.windows(2)
        .enumerate()
        .map(|(i, w)| (i, w[0].midpoint(w[1]).distance(p)))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn distance_to_segment_and_polyline() {
        let (a, b) = (p(0.0, 0.0), p(10.0, 0.0));
        assert_eq!(dist_to_segment(p(5.0, 3.0), a, b), 3.0);
        assert_eq!(dist_to_segment(p(-4.0, 3.0), a, b), 5.0);
        assert_eq!(dist_to_segment(p(1.0, 1.0), a, a), 2.0_f64.sqrt());
        let pl = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)];
        assert_eq!(dist_to_polyline(p(12.0, 5.0), &pl), 2.0);
        assert!(dist_to_polyline(p(0.0, 0.0), &[]).is_infinite());
        assert_eq!(dist_to_polyline(p(3.0, 4.0), &[p(0.0, 0.0)]), 5.0);
    }

    #[test]
    fn rect_tests() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(segment_intersects_rect(p(-5.0, 5.0), p(15.0, 5.0), r));
        assert!(!segment_intersects_rect(p(-5.0, 11.0), p(15.0, 11.0), r));
        assert!(!segment_intersects_rect(p(-5.0, -5.0), p(-1.0, 20.0), r));
        assert!(segment_intersects_rect(p(5.0, 5.0), p(5.0, 5.0), r));
        assert!(polyline_intersects_rect(
            &[p(-5.0, -5.0), p(-5.0, 5.0), p(5.0, 5.0)],
            r
        ));
        assert!(polyline_inside_rect(&[p(1.0, 1.0), p(9.0, 9.0)], r));
        assert!(!polyline_inside_rect(&[p(1.0, 1.0), p(11.0, 9.0)], r));
        assert!(!polyline_inside_rect(&[], r));
    }

    #[test]
    fn midpoint_is_halfway_along_the_length() {
        assert_eq!(polyline_midpoint(&[]), None);
        assert_eq!(polyline_midpoint(&[p(1.0, 2.0)]), Some(p(1.0, 2.0)));
        assert_eq!(
            polyline_midpoint(&[p(0.0, 0.0), p(10.0, 0.0)]),
            Some(p(5.0, 0.0))
        );
        // Length 30; halfway is 15 along: 10 right then 5 down.
        let pl = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 20.0)];
        assert_eq!(polyline_midpoint(&pl), Some(p(10.0, 5.0)));
    }

    #[test]
    fn bbox() {
        assert_eq!(polyline_bbox(&[]), None);
        assert_eq!(
            polyline_bbox(&[p(3.0, 4.0), p(-1.0, 9.0)]),
            Some(Rect::new(-1.0, 4.0, 3.0, 9.0))
        );
    }

    #[test]
    fn nearest_segment_and_bend_handle_hits() {
        let pl = [p(0.0, 0.0), p(100.0, 0.0), p(100.0, 100.0)];
        let (seg, proj, d) = nearest_segment(p(50.0, 2.0), &pl).unwrap();
        assert_eq!(seg, 0);
        assert!((proj.x - 50.0).abs() < 1e-9 && proj.y.abs() < 1e-9);
        assert!((d - 2.0).abs() < 1e-9);

        assert_eq!(hit_interior_vertex(p(98.0, 2.0), &pl, 5.0), Some(1));
        assert_eq!(hit_interior_vertex(p(2.0, 0.0), &pl, 5.0), None);
        assert_eq!(hit_segment_midpoint(p(51.0, 1.0), &pl, 5.0), Some(0));
        assert_eq!(hit_segment_midpoint(p(99.0, 51.0), &pl, 5.0), Some(1));
    }

    proptest! {
        #[test]
        fn distance_is_never_negative_and_zero_on_the_line(
            ax in -1e3..1e3f64, ay in -1e3..1e3f64,
            bx in -1e3..1e3f64, by in -1e3..1e3f64,
            t in 0.0..1.0f64,
        ) {
            let (a, b) = (p(ax, ay), p(bx, by));
            let on = a.lerp(b, t);
            prop_assert!(dist_to_segment(on, a, b) < 1e-6);
            prop_assert!(dist_to_segment(p(ax + 1.0, by), a, b) >= 0.0);
        }

        #[test]
        fn midpoint_lies_within_the_bbox(
            pts in proptest::collection::vec((-1e3..1e3f64, -1e3..1e3f64), 2..8)
        ) {
            let pts: Vec<Point> = pts.into_iter().map(|(x, y)| p(x, y)).collect();
            let bb = polyline_bbox(&pts).unwrap().inflate(1e-6, 1e-6);
            prop_assert!(bb.contains(polyline_midpoint(&pts).unwrap()));
        }

        #[test]
        fn a_segment_with_an_endpoint_inside_intersects(
            ix in 1.0..9.0f64, iy in 1.0..9.0f64, ox in -50.0..50.0f64, oy in -50.0..50.0f64,
        ) {
            let r = Rect::new(0.0, 0.0, 10.0, 10.0);
            prop_assert!(segment_intersects_rect(p(ix, iy), p(ox, oy), r));
        }
    }
}

//! Geometry helpers of the free router.

use kurbo::{Point, Rect};

pub(super) const EPS: f64 = 1e-6;

/// Directions: 0 right, 1 down, 2 left, 3 up.
pub(super) const DIRS: [(f64, f64); 4] = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];

/// Midpoint of the side of `r` that faces direction `d`.
pub(super) fn port(r: Rect, d: usize) -> Point {
    let c = r.center();
    match d {
        0 => Point::new(r.x1, c.y),
        1 => Point::new(c.x, r.y1),
        2 => Point::new(r.x0, c.y),
        _ => Point::new(c.x, r.y0),
    }
}

/// True if the axis-aligned segment `a`-`b` crosses the open interior of `r`.
pub(super) fn seg_hits_rect(a: Point, b: Point, r: Rect) -> bool {
    let (lox, hix) = (a.x.min(b.x), a.x.max(b.x));
    let (loy, hiy) = (a.y.min(b.y), a.y.max(b.y));
    if (a.y - b.y).abs() < EPS {
        a.y > r.y0 + EPS && a.y < r.y1 - EPS && lox < r.x1 - EPS && hix > r.x0 + EPS
    } else if (a.x - b.x).abs() < EPS {
        a.x > r.x0 + EPS && a.x < r.x1 - EPS && loy < r.y1 - EPS && hiy > r.y0 + EPS
    } else {
        lox < r.x1 - EPS && hix > r.x0 + EPS && loy < r.y1 - EPS && hiy > r.y0 + EPS
    }
}

/// True if the axis-aligned segment runs along the border of `r`.
pub(super) fn seg_on_border(a: Point, b: Point, r: Rect) -> bool {
    let (lox, hix) = (a.x.min(b.x), a.x.max(b.x));
    let (loy, hiy) = (a.y.min(b.y), a.y.max(b.y));
    if (a.y - b.y).abs() < EPS {
        ((a.y - r.y0).abs() < EPS || (a.y - r.y1).abs() < EPS)
            && lox < r.x1 - EPS
            && hix > r.x0 + EPS
    } else if (a.x - b.x).abs() < EPS {
        ((a.x - r.x0).abs() < EPS || (a.x - r.x1).abs() < EPS)
            && loy < r.y1 - EPS
            && hiy > r.y0 + EPS
    } else {
        false
    }
}

/// Number of (segment, rectangle) pairs where the segment enters the rectangle.
pub(super) fn count_hits(path: &[Point], rects: &[Rect]) -> usize {
    path.windows(2)
        .map(|w| {
            rects
                .iter()
                .filter(|r| seg_hits_rect(w[0], w[1], **r))
                .count()
        })
        .sum()
}

/// Removes repeated points and the middle point of collinear triples.
pub(super) fn simplify(path: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(path.len());
    for p in path {
        if out
            .last()
            .is_some_and(|q| (q.x - p.x).abs() < EPS && (q.y - p.y).abs() < EPS)
        {
            continue;
        }
        while out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let same_x = (a.x - b.x).abs() < EPS && (b.x - p.x).abs() < EPS;
            let same_y = (a.y - b.y).abs() < EPS && (b.y - p.y).abs() < EPS;
            if same_x || same_y {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    out
}

pub(super) fn is_axis_aligned(path: &[Point]) -> bool {
    path.windows(2)
        .all(|w| (w[0].x - w[1].x).abs() < EPS || (w[0].y - w[1].y).abs() < EPS)
}

pub(super) fn length(path: &[Point]) -> f64 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Direction index of the segment `a -> b`, if axis-aligned and non-empty.
pub(super) fn dir_of(a: Point, b: Point) -> Option<usize> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if dy.abs() < EPS && dx.abs() >= EPS {
        Some(if dx > 0.0 { 0 } else { 2 })
    } else if dx.abs() < EPS && dy.abs() >= EPS {
        Some(if dy > 0.0 { 1 } else { 3 })
    } else {
        None
    }
}

/// Whether `path` leaves its first rectangle through side `ds` and enters
/// the last through the side whose outward direction is `dt`.
pub(super) fn ends_ok(path: &[Point], ds: usize, dt: usize) -> bool {
    if path.len() < 2 {
        return false;
    }
    let n = path.len();
    dir_of(path[0], path[1]) == Some(ds) && dir_of(path[n - 1], path[n - 2]) == Some(dt)
}

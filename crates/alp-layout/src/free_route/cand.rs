//! Cheap candidate routes between the sides of two rectangles.

use kurbo::{Point, Rect};

use super::geom::{ends_ok, is_axis_aligned, port, simplify, DIRS, EPS};

/// Reach of a U shaped route beyond the nearer end rectangle.
const U_REACH: f64 = 20.0;

fn dot(p: Point, d: (f64, f64)) -> f64 {
    p.x * d.0 + p.y * d.1
}

/// All straight, L, Z and U routes from `ra` to `rb`. `idx` of `count`
/// parallel edges picks the track of straight routes.
pub(super) fn candidates(ra: Rect, rb: Rect, idx: usize, count: usize) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    for (ds, &d) in DIRS.iter().enumerate() {
        for dt in 0..4 {
            let (p, q) = (port(ra, ds), port(rb, dt));
            let mut shapes: Vec<Vec<Point>> = Vec::new();
            if dt == (ds + 2) % 4 {
                if dot(q, d) - dot(p, d) > EPS {
                    shapes.extend(straight(ra, rb, ds, idx, count));
                    for f in [0.5, 1.0 / 3.0, 2.0 / 3.0] {
                        shapes.push(if ds.is_multiple_of(2) {
                            let mx = p.x + f * (q.x - p.x);
                            vec![p, Point::new(mx, p.y), Point::new(mx, q.y), q]
                        } else {
                            let my = p.y + f * (q.y - p.y);
                            vec![p, Point::new(p.x, my), Point::new(q.x, my), q]
                        });
                    }
                }
            } else if dt % 2 != ds % 2 {
                let c = if ds.is_multiple_of(2) {
                    Point::new(q.x, p.y)
                } else {
                    Point::new(p.x, q.y)
                };
                shapes.push(vec![p, c, q]);
            } else {
                let t = dot(p, d).max(dot(q, d)) + U_REACH;
                let c1 = Point::new(p.x + d.0 * (t - dot(p, d)), p.y + d.1 * (t - dot(p, d)));
                let c2 = Point::new(q.x + d.0 * (t - dot(q, d)), q.y + d.1 * (t - dot(q, d)));
                shapes.push(vec![p, c1, c2, q]);
            }
            for s in shapes {
                let path = simplify(s);
                if is_axis_aligned(&path) && ends_ok(&path, ds, dt) {
                    out.push(path);
                }
            }
        }
    }
    out
}

/// A straight route across the overlap of the two rectangles' extents.
fn straight(ra: Rect, rb: Rect, ds: usize, idx: usize, count: usize) -> Option<Vec<Point>> {
    let horizontal = ds.is_multiple_of(2);
    let (lo, hi) = if horizontal {
        (ra.y0.max(rb.y0), ra.y1.min(rb.y1))
    } else {
        (ra.x0.max(rb.x0), ra.x1.min(rb.x1))
    };
    if hi - lo <= EPS {
        return None;
    }
    let t = lo + (idx as f64 + 1.0) / (count as f64 + 1.0) * (hi - lo);
    let (p, q) = (port(ra, ds), port(rb, (ds + 2) % 4));
    Some(if horizontal {
        vec![Point::new(p.x, t), Point::new(q.x, t)]
    } else {
        vec![Point::new(t, p.y), Point::new(t, q.y)]
    })
}

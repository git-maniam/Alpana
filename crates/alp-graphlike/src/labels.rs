//! Moves edge labels off other edges, nodes and each other.
//!
//! The layout puts every label at its edge's midpoint. When another edge or a node runs through
//! that spot, the label slides along its own edge to the least cluttered nearby position.

use super::model::GraphModel;
use super::scene;
use alp_core::{ElementId, Geometry};
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect};

/// Fractions of the route length tried for a label, best first.
const STEPS: [f64; 9] = [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74, 0.18, 0.82];

/// Slide labels along their edges to reduce overlaps. Cheap: edges x steps x segments.
pub fn declutter(f: &GraphModel, g: &mut Geometry, m: &dyn TextMeasurer) {
    let mut placed: Vec<Rect> = Vec::new();
    for e in &f.edges {
        let Some(size) = scene::edge_label_size(e, m) else {
            continue;
        };
        let Some(route) = g.routes.get(&e.eid).filter(|r| r.len() >= 2) else {
            continue;
        };
        let mut best: Option<(usize, Point)> = None;
        for t in STEPS {
            let at = point_at(route, t);
            let rect = Rect::from_center_size(at, size);
            let score = clutter(rect, e.eid, g, &placed);
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, at));
            }
            if score == 0 {
                break;
            }
        }
        if let Some((_, at)) = best {
            placed.push(Rect::from_center_size(at, size));
            g.label_pos.insert(e.eid, at);
        }
    }
}

fn clutter(rect: Rect, own: ElementId, g: &Geometry, placed: &[Rect]) -> usize {
    let mut n = 0;
    n += g.rects.values().filter(|r| overlaps(rect, **r)).count() * 3;
    n += placed.iter().filter(|r| overlaps(rect, **r)).count() * 3;
    for (id, route) in &g.routes {
        if *id == own {
            continue;
        }
        n += route
            .windows(2)
            .filter(|w| segment_hits(rect, w[0], w[1]))
            .count();
    }
    n
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Does the segment `p`-`q` touch `r` (Liang–Barsky)?
fn segment_hits(r: Rect, p: Point, q: Point) -> bool {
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

fn point_at(route: &[Point], frac: f64) -> Point {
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
}

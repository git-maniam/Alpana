//! Drawing of edges: rounded polylines and end markers (arrow, circle, cross).

use super::model::Marker;
use alp_render::{Color, Prim, Stroke};
use kurbo::{BezPath, Circle, Point, Shape, Vec2};

/// Length of an arrow head in px.
const ARROW: f64 = 10.0;

fn unit(v: Vec2) -> Option<Vec2> {
    let l = v.hypot();
    (l.is_finite() && l > 1e-9).then(|| v / l)
}

/// A polyline with rounded corners of at most `radius` (clamped to half of each adjacent
/// segment). Fewer than two points give an empty path.
pub fn rounded_polyline(points: &[Point], radius: f64) -> BezPath {
    let mut p = BezPath::new();
    if points.len() < 2 {
        return p;
    }
    p.move_to(points[0]);
    for i in 1..points.len() - 1 {
        let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
        let (Some(d1), Some(d2)) = (unit(b - a), unit(c - b)) else {
            p.line_to(b);
            continue;
        };
        let r = radius.min((b - a).hypot() / 2.0).min((c - b).hypot() / 2.0);
        // Straight continuation: nothing to round.
        if r <= 0.0 || (d1.cross(d2)).abs() < 1e-6 {
            p.line_to(b);
            continue;
        }
        p.line_to(b - d1 * r);
        p.quad_to(b, b + d2 * r);
    }
    p.line_to(points[points.len() - 1]);
    p
}

/// The marker at `tip`, pointing along `dir` (from the line toward the tip).
pub fn marker(kind: Marker, tip: Point, dir: Vec2, color: Color, width: f64) -> Vec<Prim> {
    let Some(d) = unit(dir) else { return Vec::new() };
    let n = Vec2::new(-d.y, d.x);
    let stroke = Stroke {
        color,
        width,
        dash: None,
    };
    match kind {
        Marker::None => Vec::new(),
        Marker::Arrow => {
            let base = tip - d * ARROW;
            let mut path = BezPath::new();
            path.move_to(tip);
            path.line_to(base + n * (ARROW * 0.4));
            path.line_to(base - n * (ARROW * 0.4));
            path.close_path();
            vec![Prim::Path {
                path,
                fill: Some(color),
                stroke: Some(Stroke { dash: None, ..stroke }),
            }]
        }
        Marker::Circle => {
            let c = Circle::new(tip - d * 5.0, 4.5);
            vec![Prim::Path {
                path: c.to_path(0.1),
                fill: Some(color),
                stroke: None,
            }]
        }
        Marker::Cross => {
            let c = tip - d * 5.0;
            let mut path = BezPath::new();
            for s in [1.0, -1.0] {
                path.move_to(c + (d + n * s) * 4.0);
                path.line_to(c - (d + n * s) * 4.0);
            }
            vec![Prim::Path {
                path,
                fill: None,
                stroke: Some(stroke),
            }]
        }
    }
}

/// How far a marker of this kind pushes the line end back so the line does not poke through.
pub fn retract(kind: Marker) -> f64 {
    match kind {
        Marker::Arrow => ARROW - 1.0,
        Marker::Circle | Marker::Cross => 9.0,
        Marker::None => 0.0,
    }
}

/// Primitives for one edge: the line, then the markers.
pub fn edge_prims(
    route: &[Point],
    start: Marker,
    end: Marker,
    color: Color,
    width: f64,
    dash: Option<(f64, f64)>,
    radius: f64,
) -> Vec<Prim> {
    if route.len() < 2 {
        return Vec::new();
    }
    let mut pts = route.to_vec();
    let last = pts.len() - 1;
    let end_dir = pts[last] - pts[last - 1];
    let start_dir = pts[0] - pts[1];
    if let Some(d) = unit(end_dir) {
        let r = retract(end).min(end_dir.hypot() * 0.9);
        pts[last] -= d * r;
    }
    if let Some(d) = unit(start_dir) {
        let r = retract(start).min(start_dir.hypot() * 0.9);
        pts[0] -= d * r;
    }
    let mut out = vec![Prim::Path {
        path: rounded_polyline(&pts, radius),
        fill: None,
        stroke: Some(Stroke { color, width, dash }),
    }];
    out.extend(marker(end, route[last], route[last] - route[last - 1], color, width));
    out.extend(marker(start, route[0], route[0] - route[1], color, width));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_corners_without_nans() {
        let pts = [Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0)];
        let p = rounded_polyline(&pts, 5.0);
        let b = p.bounding_box();
        assert!(b.x1 <= 100.0 + 1e-9 && b.y1 <= 100.0 + 1e-9);
        assert!(rounded_polyline(&pts[..1], 5.0).elements().is_empty());
        // Zero-length segments and collinear points do not panic or produce NaN.
        let degenerate = [Point::ORIGIN, Point::ORIGIN, Point::new(1.0, 0.0), Point::new(2.0, 0.0)];
        let b = rounded_polyline(&degenerate, 5.0).bounding_box();
        assert!(b.x1.is_finite());
    }

    #[test]
    fn markers_have_shape() {
        let c = Color(0, 0, 0, 255);
        assert_eq!(marker(Marker::Arrow, Point::new(10.0, 0.0), Vec2::new(1.0, 0.0), c, 2.0).len(), 1);
        assert!(marker(Marker::None, Point::ORIGIN, Vec2::new(1.0, 0.0), c, 2.0).is_empty());
        assert!(marker(Marker::Cross, Point::ORIGIN, Vec2::ZERO, c, 2.0).is_empty());
    }
}

//! Snaps the ends of routed edges onto the real outline of non-rectangular shapes.
//!
//! The layout routes edges to the bounding box of a node. For a diamond or a circle the box
//! corner is empty space, so the edge would stop short of the shape. Each end is moved along
//! its own (axis-aligned) end segment until it meets the outline.

use super::model::GraphModel;
use super::scene;
use super::shape_paths;
use alp_core::Geometry;
use kurbo::{BezPath, ParamCurve, Point};

/// Moves route ends onto shape outlines. Routes with fewer than two points are left alone.
pub fn snap_routes(f: &GraphModel, g: &mut Geometry) {
    for e in &f.edges {
        let Some(route) = g.routes.get(&e.eid).cloned() else {
            continue;
        };
        if route.len() < 2 {
            continue;
        }
        let ends = (f.resolve(&e.from), f.resolve(&e.to));
        let mut route = route;
        if let Some(rect) = ends.0.and_then(|id| g.rects.get(&id).copied()) {
            if let Some(n) = f.nodes.get(&e.from) {
                let outline = shape_paths::outline(scene::geom_of(n), rect).outline;
                snap_end(&mut route, &outline, true);
            }
        }
        if let Some(rect) = ends.1.and_then(|id| g.rects.get(&id).copied()) {
            if let Some(n) = f.nodes.get(&e.to) {
                let outline = shape_paths::outline(scene::geom_of(n), rect).outline;
                snap_end(&mut route, &outline, false);
            }
        }
        g.routes.insert(e.eid, route);
    }
}

/// Move the first (`start`) or last point of `route` to where its end segment meets `outline`.
fn snap_end(route: &mut [Point], outline: &BezPath, start: bool) {
    let n = route.len();
    let (end, inner) = if start {
        (route[0], route[1])
    } else {
        (route[n - 1], route[n - 2])
    };
    let dir = end - inner;
    if dir.hypot() < 1e-9 {
        return;
    }
    // Walk from the inner point toward the end and past it, to the first outline crossing
    // at or beyond the inner point.
    let far = end + dir * 4.0;
    let ray = kurbo::Line::new(inner, far);
    let mut best: Option<(f64, Point)> = None;
    for seg in outline.segments() {
        for hit in seg.intersect_line(ray) {
            let p = ray.eval(hit.line_t);
            if best.is_none_or(|(t, _)| hit.line_t < t) {
                best = Some((hit.line_t, p));
            }
        }
    }
    if let Some((_, p)) = best {
        if (p - end).hypot() <= (end - inner).hypot() + (end - inner).hypot() * 3.0 {
            if start {
                route[0] = p;
            } else {
                route[n - 1] = p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diamond() -> BezPath {
        let mut p = BezPath::new();
        p.move_to((50.0, 0.0));
        p.line_to((100.0, 25.0));
        p.line_to((50.0, 50.0));
        p.line_to((0.0, 25.0));
        p.close_path();
        p
    }

    #[test]
    fn end_segment_reaches_the_diamond_outline() {
        // A vertical segment coming from below ends at the bounding-box bottom (y = 50), x = 20,
        // where the diamond is empty; it must stop on the slanted side instead.
        let mut r = vec![Point::new(20.0, 90.0), Point::new(20.0, 50.0)];
        snap_end(&mut r, &diamond(), false);
        assert!((r[1].x - 20.0).abs() < 1e-9);
        assert!(r[1].y < 50.0 && r[1].y > 25.0, "{:?}", r[1]);
    }

    #[test]
    fn end_already_on_the_outline_is_kept() {
        let mut r = vec![Point::new(50.0, 90.0), Point::new(50.0, 50.0)];
        snap_end(&mut r, &diamond(), false);
        assert!((r[1] - Point::new(50.0, 50.0)).hypot() < 1e-6);
    }
}

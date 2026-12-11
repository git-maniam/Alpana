//! Free orthogonal router. Skeleton: straight boundary-to-boundary segments.

use std::collections::HashMap;

use kurbo::{Point, Rect};

use crate::route::boundary_point;
use crate::Options;

/// See [`crate::route_orthogonal`].
pub(crate) fn route(
    edges: &[(u64, u64)],
    rects: &HashMap<u64, Rect>,
    _obstacles: &[Rect],
    _o: &Options,
) -> Vec<Vec<Point>> {
    edges
        .iter()
        .map(|(a, b)| match (rects.get(a), rects.get(b)) {
            (Some(&ra), Some(&rb)) => vec![
                boundary_point(ra, rb.center()),
                boundary_point(rb, ra.center()),
            ],
            _ => Vec::new(),
        })
        .collect()
}

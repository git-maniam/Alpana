//! Partitioned (lane) layout. Skeleton: the plain layered layout with bands
//! computed from the members' rectangles.

use std::collections::HashMap;

use kurbo::Rect;

use crate::{layered, Direction, Graph, Options, Partitioned};

/// See [`crate::layered_partitioned`].
pub(crate) fn layout(g: &Graph, partition: &HashMap<u64, u32>, o: &Options) -> Partitioned {
    let layout = layered(g, o);
    let mut hull: Option<Rect> = None;
    let mut bands: HashMap<u32, Rect> = HashMap::new();
    for n in &g.nodes {
        let Some(&r) = layout.rects.get(&n.id) else {
            continue;
        };
        hull = Some(hull.map_or(r, |h| h.union(r)));
        let p = partition.get(&n.id).copied().unwrap_or(0);
        bands.entry(p).and_modify(|b| *b = b.union(r)).or_insert(r);
    }
    if let Some(h) = hull {
        for b in bands.values_mut() {
            *b = match g.direction {
                Direction::TB | Direction::BT => Rect::new(b.x0, h.y0, b.x1, h.y1),
                Direction::LR | Direction::RL => Rect::new(h.x0, b.y0, h.x1, b.y1),
            };
        }
    }
    Partitioned { layout, bands }
}

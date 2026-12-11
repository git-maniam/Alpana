//! Adapter between the Requirement model and the layered layout engine (`alp-layout`):
//! `DiagramKind::auto_layout` and `DiagramKind::reroute`.

use super::model::Requirement;
use super::scene;
use super::syntax::Dir;
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect};
use std::collections::{HashMap, HashSet};

fn map_dir(d: Dir) -> lay::Direction {
    match d {
        Dir::TB => lay::Direction::TB,
        Dir::BT => lay::Direction::BT,
        Dir::LR => lay::Direction::LR,
        Dir::RL => lay::Direction::RL,
    }
}

/// The options every layout uses: Brandes–Köpf coordinates and orthogonal routes.
fn engine_options(spacing: Option<(f64, f64)>) -> lay::Options {
    let mut o = lay::Options {
        coord: lay::CoordAlgo::BrandesKoepf,
        routing: lay::Routing::Orthogonal,
        ..lay::Options::default()
    };
    if let Some((n, r)) = spacing {
        o.node_spacing = n;
        o.rank_spacing = r;
    }
    o
}

/// The layout graph of `m` and the element id of each layout edge.
fn prepare(m: &Requirement, meas: &dyn TextMeasurer) -> (lay::Graph, Vec<ElementId>) {
    let nodes = m
        .nodes
        .values()
        .map(|n| lay::Node { id: n.eid.0, size: scene::node_size(n, meas), cluster: None })
        .collect();
    let mut edges = Vec::new();
    let mut ids = Vec::new();
    for r in &m.relations {
        let (a, b) = match (m.resolve(&r.from), m.resolve(&r.to)) {
            (Some(a), Some(b)) => (a.0, b.0),
            // Keep indices aligned with `ids`: a dangling edge goes nowhere.
            _ => (u64::MAX, u64::MAX),
        };
        edges.push(lay::Edge { from: a, to: b, min_len: 1, label: scene::label_size(&r.rel, meas) });
        ids.push(r.eid);
    }
    let graph = lay::Graph {
        direction: map_dir(m.direction.unwrap_or(Dir::TB)),
        nodes,
        edges,
        clusters: Vec::new(),
    };
    (graph, ids)
}

/// Full layout when `opts.place` is empty, else incremental placement of those elements next to
/// the fixed ones.
pub fn auto_layout(m: &Requirement, opts: &LayoutOptions<'_>) -> Geometry {
    let (graph, ids) = prepare(m, opts.measurer);
    let o = engine_options(Some((opts.node_spacing, opts.rank_spacing)));
    let layout = if opts.place.is_empty() {
        lay::layered(&graph, &o)
    } else {
        let placing: HashSet<ElementId> = opts.place.iter().copied().collect();
        let fixed: HashMap<u64, Rect> = m
            .nodes
            .values()
            .filter(|n| !placing.contains(&n.eid))
            .filter_map(|n| opts.fixed.rects.get(&n.eid).map(|r| (n.eid.0, *r)))
            .collect();
        lay::place_incremental(&graph, &fixed, &o)
    };
    let mut g = Geometry::default();
    for (id, r) in layout.rects {
        g.rects.insert(ElementId(id), r);
    }
    for (i, route) in layout.routes.into_iter().enumerate() {
        if let (Some(eid), true) = (ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in layout.label_pos.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    g
}

/// A small loop on the right side of `r`, for a relation from a node to itself.
pub fn self_loop(r: Rect) -> Vec<Point> {
    let (x, y) = (r.x1, r.center().y);
    vec![
        Point::new(x, y - 10.0),
        Point::new(x + 28.0, y - 10.0),
        Point::new(x + 28.0, y + 10.0),
        Point::new(x, y + 10.0),
    ]
}

/// Recompute routes and label positions from the rectangles in `g`.
pub fn reroute(m: &Requirement, g: &mut Geometry, meas: &dyn TextMeasurer) {
    let all: Vec<(u64, Rect)> = g
        .rects
        .iter()
        .filter(|(id, _)| m.node_by_eid(**id).is_some())
        .map(|(id, r)| (id.0, *r))
        .collect();
    let rect_of = |name: &str| -> Option<(u64, Rect)> {
        let id = m.resolve(name)?;
        g.rects.get(&id).map(|r| (id.0, *r))
    };
    let o = engine_options(None);
    let mut ids = Vec::new();
    let mut sizes = Vec::new();
    let mut routes: Vec<Vec<Point>> = Vec::new();
    for r in &m.relations {
        ids.push(r.eid);
        sizes.push(scene::label_size(&r.rel, meas));
        let route = match rect_of(&r.from).zip(rect_of(&r.to)) {
            Some(((a, ra), (b, _))) if a == b => self_loop(ra),
            Some(((a, ra), (b, rb))) => {
                let rects: HashMap<u64, Rect> = [(a, ra), (b, rb)].into_iter().collect();
                let obstacles: Vec<Rect> = all.iter().filter(|(id, _)| *id != a && *id != b).map(|(_, r)| *r).collect();
                lay::route_orthogonal(&[(a, b)], &rects, &obstacles, &o).into_iter().next().unwrap_or_default()
            }
            None => Vec::new(),
        };
        routes.push(route);
    }
    let nodes: Vec<Rect> = all.iter().map(|(_, r)| *r).collect();
    let labels = lay::place_labels(&routes, &sizes, &nodes);
    g.routes.clear();
    g.label_pos.clear();
    for (i, route) in routes.into_iter().enumerate() {
        if route.len() >= 2 {
            g.routes.insert(ids[i], route);
        }
    }
    for (i, pos) in labels.into_iter().enumerate() {
        if let Some(p) = pos {
            g.label_pos.insert(ids[i], p);
        }
    }
}

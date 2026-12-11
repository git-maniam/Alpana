//! Adapter between the ER model and the layered layout engine (`alp-layout`):
//! `DiagramKind::auto_layout` and `DiagramKind::reroute`.

use super::model::Er;
use super::scene;
use super::syntax::Dir;
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect};
use std::collections::HashMap;

/// The layout graph of a diagram plus the maps back to element ids.
pub struct Prepared {
    /// Graph for `alp-layout`.
    pub graph: lay::Graph,
    /// Layout edge index to the relationship's element id.
    pub edge_ids: Vec<ElementId>,
    /// Cluster id to subgraph element id.
    pub cluster_ids: HashMap<u32, ElementId>,
}

fn map_dir(d: Dir) -> lay::Direction {
    match d {
        Dir::TB => lay::Direction::TB,
        Dir::BT => lay::Direction::BT,
        Dir::LR => lay::Direction::LR,
        Dir::RL => lay::Direction::RL,
    }
}

/// The options every ER layout uses: Brandes–Köpf coordinates and orthogonal routes.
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

/// A node that stands for the subgraph `name` in an edge: its first entity, searching nested
/// subgraphs breadth first.
fn representative(er: &Er, name: &str) -> Option<u64> {
    let mut queue = vec![name.to_owned()];
    let mut i = 0;
    while i < queue.len() && i < er.subgraphs.len() + 1 {
        let cur = queue[i].clone();
        i += 1;
        if let Some(e) = er.entities.values().find(|e| e.parent.as_deref() == Some(cur.as_str())) {
            return Some(e.eid.0);
        }
        queue.extend(er.subgraphs.iter().filter(|s| s.parent.as_deref() == Some(cur.as_str())).map(|s| s.name.clone()));
    }
    None
}

fn end_node(er: &Er, end: &super::model::End) -> Option<u64> {
    if end.sub {
        representative(er, &end.name)
    } else {
        er.entities.get(&end.name).map(|e| e.eid.0)
    }
}

/// Build the layout graph for `er`.
pub fn prepare(er: &Er, m: &dyn TextMeasurer) -> Prepared {
    let cluster_of = |name: &str| er.subgraphs.iter().position(|s| s.name == name).map(|i| i as u32 + 1);
    let clusters = er
        .subgraphs
        .iter()
        .enumerate()
        .map(|(i, s)| lay::Cluster {
            id: i as u32 + 1,
            parent: s.parent.as_deref().and_then(cluster_of),
            title: scene::title_size(s, m),
            direction: s.direction.map(map_dir),
        })
        .collect();
    let cluster_ids = er.subgraphs.iter().enumerate().map(|(i, s)| (i as u32 + 1, s.eid)).collect();
    let nodes = er
        .entities
        .values()
        .map(|e| lay::Node {
            id: e.eid.0,
            size: scene::entity_size(e, m),
            cluster: e.parent.as_deref().and_then(cluster_of),
        })
        .collect();
    let mut edges = Vec::new();
    let mut edge_ids = Vec::new();
    for r in &er.relationships {
        let (a, b) = match (end_node(er, &r.from), end_node(er, &r.to)) {
            (Some(a), Some(b)) => (a, b),
            // Keep indices aligned with `edge_ids`: a dangling edge goes nowhere.
            _ => (u64::MAX, u64::MAX),
        };
        edges.push(lay::Edge {
            from: a,
            to: b,
            min_len: 1,
            label: scene::label_size(r, m),
        });
        edge_ids.push(r.eid);
    }
    Prepared {
        graph: lay::Graph {
            direction: map_dir(er.direction.unwrap_or(Dir::TB)),
            nodes,
            edges,
            clusters,
        },
        edge_ids,
        cluster_ids,
    }
}

fn to_geometry(p: &Prepared, l: lay::Layout) -> Geometry {
    let mut g = Geometry::default();
    for (id, r) in l.rects {
        g.rects.insert(ElementId(id), r);
    }
    for (cid, r) in l.clusters {
        if let Some(eid) = p.cluster_ids.get(&cid) {
            g.rects.insert(*eid, r);
        }
    }
    for (i, route) in l.routes.into_iter().enumerate() {
        if let (Some(eid), true) = (p.edge_ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in l.label_pos.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (p.edge_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    g
}

/// Full layout when `opts.place` is empty, else incremental placement of those elements next to
/// the fixed ones.
pub fn auto_layout(er: &Er, opts: &LayoutOptions<'_>) -> Geometry {
    let p = prepare(er, opts.measurer);
    let o = engine_options(Some((opts.node_spacing, opts.rank_spacing)));
    let layout = if opts.place.is_empty() {
        lay::layered(&p.graph, &o)
    } else {
        let placing: std::collections::HashSet<ElementId> = opts.place.iter().copied().collect();
        let fixed: HashMap<u64, Rect> = er
            .entities
            .values()
            .filter(|e| !placing.contains(&e.eid))
            .filter_map(|e| opts.fixed.rects.get(&e.eid).map(|r| (e.eid.0, *r)))
            .collect();
        lay::place_incremental(&p.graph, &fixed, &o)
    };
    to_geometry(&p, layout)
}

/// A small loop on the right side of `r`, for a relationship from an entity to itself.
fn self_loop(r: Rect) -> Vec<Point> {
    let (x, y) = (r.x1, r.center().y);
    vec![
        Point::new(x, y - 10.0),
        Point::new(x + 28.0, y - 10.0),
        Point::new(x + 28.0, y + 10.0),
        Point::new(x, y + 10.0),
    ]
}

/// A node id with its rectangle.
type Placed = (u64, Rect);

/// Recompute routes and label positions from the rectangles in `g`.
pub fn reroute(er: &Er, g: &mut Geometry, m: &dyn TextMeasurer) {
    let rect_of = |end: &super::model::End| -> Option<(u64, Rect)> {
        let id = er.resolve(end)?;
        g.rects.get(&id).map(|r| (id.0, *r))
    };
    let mut ids = Vec::new();
    let mut ends: Vec<Option<(Placed, Placed)>> = Vec::new();
    let mut sizes = Vec::new();
    for r in &er.relationships {
        ids.push(r.eid);
        ends.push(rect_of(&r.from).zip(rect_of(&r.to)));
        sizes.push(scene::label_size(r, m));
    }
    let all: Vec<(u64, Rect)> = g
        .rects
        .iter()
        .filter(|(id, _)| er.entity_by_eid(**id).is_some())
        .map(|(id, r)| (id.0, *r))
        .collect();
    let o = engine_options(None);
    let mut routes: Vec<Vec<Point>> = Vec::new();
    for e in &ends {
        let route = match e {
            Some(((a, ra), (b, rb))) if a == b => {
                let _ = rb;
                self_loop(*ra)
            }
            Some(((a, ra), (b, rb))) => {
                let rects: HashMap<u64, Rect> = [(*a, *ra), (*b, *rb)].into_iter().collect();
                let obstacles: Vec<Rect> = all.iter().filter(|(id, _)| id != a && id != b).map(|(_, r)| *r).collect();
                lay::route_orthogonal(&[(*a, *b)], &rects, &obstacles, &o)
                    .into_iter()
                    .next()
                    .unwrap_or_default()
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

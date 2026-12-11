//! Adapter between the Class diagram and `alp-layout`: `DiagramKind::auto_layout` and
//! `DiagramKind::reroute`. Layered layout with Brandes-Koepf coordinates and orthogonal routes;
//! namespaces are clusters, and a note sits next to its class through an extra layout edge.

use super::model::{ClassDiagram, Direction};
use super::scene::{class_size, label_size, note_size, self_loop, title_size};
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::{Rect, Size};
use std::collections::{HashMap, HashSet};

/// The layout graph plus the maps back to element ids.
pub struct Prepared {
    /// Graph for `alp-layout`.
    pub graph: lay::Graph,
    /// Model relations in layout order (the first `relations` edges of the graph).
    pub relation_ids: Vec<ElementId>,
    /// Cluster id to namespace element id.
    pub cluster_ids: HashMap<u32, ElementId>,
}

fn map_direction(d: Option<Direction>) -> lay::Direction {
    match d {
        Some(Direction::BT) => lay::Direction::BT,
        Some(Direction::LR) => lay::Direction::LR,
        Some(Direction::RL) => lay::Direction::RL,
        _ => lay::Direction::TB,
    }
}

/// Build the layout graph for `d`.
pub fn prepare(d: &ClassDiagram, m: &dyn TextMeasurer) -> Prepared {
    let cluster_of = |id: &Option<String>| {
        id.as_deref().and_then(|n| d.namespaces.iter().position(|x| x.id == n)).map(|i| i as u32 + 1)
    };
    let clusters = d
        .namespaces
        .iter()
        .enumerate()
        .map(|(i, n)| lay::Cluster {
            id: i as u32 + 1,
            parent: cluster_of(&d.cluster_parent(n)),
            title: title_size(n, m),
            direction: None,
        })
        .collect();
    let cluster_ids = d.namespaces.iter().enumerate().map(|(i, n)| (i as u32 + 1, n.eid)).collect();
    let mut nodes: Vec<lay::Node> = d
        .classes
        .iter()
        .map(|c| lay::Node { id: c.eid.0, size: class_size(c, m), cluster: cluster_of(&c.namespace) })
        .collect();
    nodes.extend(
        d.notes
            .iter()
            .map(|n| lay::Node { id: n.eid.0, size: note_size(n, m), cluster: cluster_of(&n.namespace) }),
    );
    let mut edges = Vec::new();
    let mut relation_ids = Vec::new();
    let end = |id: &str| d.class(id).map_or(u64::MAX, |c| c.eid.0);
    for r in &d.relations {
        edges.push(lay::Edge { from: end(&r.from), to: end(&r.to), min_len: 1, label: label_size(r, m) });
        relation_ids.push(r.eid);
    }
    for n in &d.notes {
        if let Some(t) = n.target.as_deref().and_then(|t| d.class(t)) {
            edges.push(lay::Edge { from: t.eid.0, to: n.eid.0, min_len: 1, label: None });
        }
    }
    Prepared {
        graph: lay::Graph { direction: map_direction(d.direction), nodes, edges, clusters },
        relation_ids,
        cluster_ids,
    }
}

fn options(opts: &LayoutOptions<'_>) -> lay::Options {
    lay::Options {
        node_spacing: opts.node_spacing,
        rank_spacing: opts.rank_spacing,
        coord: lay::CoordAlgo::BrandesKoepf,
        routing: lay::Routing::Orthogonal,
        ..lay::Options::default()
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
        if let (Some(eid), true) = (p.relation_ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in l.label_pos.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (p.relation_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    g
}

/// Full layout when `opts.place` is empty, else incremental placement of those elements next to
/// the fixed ones.
pub fn auto_layout(d: &ClassDiagram, opts: &LayoutOptions<'_>) -> Geometry {
    let p = prepare(d, opts.measurer);
    let o = options(opts);
    let layout = if opts.place.is_empty() {
        lay::layered(&p.graph, &o)
    } else {
        let placing: HashSet<ElementId> = opts.place.iter().copied().collect();
        let fixed: HashMap<u64, Rect> = p
            .graph
            .nodes
            .iter()
            .map(|n| ElementId(n.id))
            .filter(|id| !placing.contains(id))
            .filter_map(|id| opts.fixed.rects.get(&id).map(|r| (id.0, *r)))
            .collect();
        lay::place_incremental(&p.graph, &fixed, &o)
    };
    to_geometry(&p, layout)
}

/// Recompute routes and label positions from the rectangles in `g` (after a drag).
pub fn reroute(d: &ClassDiagram, g: &mut Geometry, m: &dyn TextMeasurer) {
    let p = prepare(d, m);
    let o = lay::Options { routing: lay::Routing::Orthogonal, ..lay::Options::default() };
    let rects: HashMap<u64, Rect> = p
        .graph
        .nodes
        .iter()
        .filter_map(|n| g.rects.get(&ElementId(n.id)).map(|r| (n.id, *r)))
        .collect();
    let obstacles: Vec<Rect> = rects.values().copied().collect();
    let pairs: Vec<(u64, u64)> = p.graph.edges.iter().take(p.relation_ids.len()).map(|e| (e.from, e.to)).collect();
    let mut routes = lay::route_orthogonal(&pairs, &rects, &obstacles, &o);
    for (route, (a, b)) in routes.iter_mut().zip(&pairs) {
        if a == b {
            if let Some(r) = rects.get(a) {
                *route = self_loop(*r);
            }
        }
    }
    let sizes: Vec<Option<Size>> = p.graph.edges.iter().take(routes.len()).map(|e| e.label).collect();
    let labels = lay::place_labels(&routes, &sizes, &obstacles);
    g.routes.clear();
    g.label_pos.clear();
    for (i, route) in routes.into_iter().enumerate() {
        if let (Some(eid), true) = (p.relation_ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in labels.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (p.relation_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
}

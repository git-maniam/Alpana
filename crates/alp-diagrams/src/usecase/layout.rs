//! Adapter between the Use Case model and the layered layout engine (`alp-layout`):
//! `DiagramKind::auto_layout` and `DiagramKind::reroute`.
//!
//! Actors, use cases, JSON tables and notes are nodes; system boundaries are clusters; a note is
//! tied to its target by one extra layout edge so it lands next to it.

use super::doc::Usecase;
use super::model::Dir;
use super::scene;
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::Rect;
use std::collections::HashMap;

/// The layout graph plus the maps back to element ids.
pub struct Prepared {
    /// Graph for `alp-layout`: relationships first, then the note connectors.
    pub graph: lay::Graph,
    /// Layout edge index to relationship element id (only the relationships).
    pub edge_ids: Vec<ElementId>,
    /// Cluster id to boundary element id.
    pub cluster_ids: HashMap<u32, ElementId>,
    /// Every node element id.
    pub nodes: Vec<ElementId>,
}

fn map_direction(d: Dir) -> lay::Direction {
    match d {
        Dir::TB | Dir::TD => lay::Direction::TB,
        Dir::BT => lay::Direction::BT,
        Dir::LR => lay::Direction::LR,
        Dir::RL => lay::Direction::RL,
    }
}

/// Build the layout graph for `u`.
pub fn prepare(u: &Usecase, m: &dyn TextMeasurer) -> Prepared {
    let cluster_of = |id: &str| u.boundaries.iter().position(|b| b.id == id).map(|i| i as u32 + 1);
    let clusters = u
        .boundaries
        .iter()
        .enumerate()
        .map(|(i, b)| lay::Cluster {
            id: i as u32 + 1,
            parent: None,
            title: scene::title_size(b, m),
            direction: None,
        })
        .collect();
    let cluster_ids = u
        .boundaries
        .iter()
        .enumerate()
        .map(|(i, b)| (i as u32 + 1, b.eid))
        .collect();
    let mut nodes = Vec::new();
    let mut ids = Vec::new();
    for e in u.entities.values() {
        nodes.push(lay::Node {
            id: e.eid.0,
            size: scene::entity_size(e, m),
            cluster: e.parent.as_deref().and_then(cluster_of),
        });
        ids.push(e.eid);
    }
    for j in &u.jsons {
        nodes.push(lay::Node {
            id: j.eid.0,
            size: scene::json_size(j, m),
            cluster: None,
        });
        ids.push(j.eid);
    }
    for n in &u.notes {
        nodes.push(lay::Node {
            id: n.eid.0,
            size: scene::note_size(n, m),
            cluster: None,
        });
        ids.push(n.eid);
    }
    let mut edges = Vec::new();
    let mut edge_ids = Vec::new();
    for r in &u.rels {
        let (a, b) = (u.eid_of(&r.from), u.eid_of(&r.to));
        edges.push(match (a, b) {
            (Some(a), Some(b)) => lay::Edge {
                from: a.0,
                to: b.0,
                min_len: r.minlen.max(1),
                label: scene::edge_label_size(r, m),
            },
            // Keep indices aligned with `edge_ids`.
            _ => lay::Edge {
                from: u64::MAX,
                to: u64::MAX,
                min_len: 1,
                label: None,
            },
        });
        edge_ids.push(r.eid);
    }
    for n in &u.notes {
        if let Some(t) = u.eid_of(&n.target) {
            edges.push(lay::Edge {
                from: n.eid.0,
                to: t.0,
                min_len: 1,
                label: None,
            });
        }
    }
    Prepared {
        graph: lay::Graph {
            direction: map_direction(u.direction.unwrap_or(Dir::LR)),
            nodes,
            edges,
            clusters,
        },
        edge_ids,
        cluster_ids,
        nodes: ids,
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
    for (i, route) in l.routes.into_iter().enumerate().take(p.edge_ids.len()) {
        if route.len() >= 2 {
            g.routes.insert(p.edge_ids[i], route);
        }
    }
    for (i, pos) in l.label_pos.into_iter().enumerate().take(p.edge_ids.len()) {
        if let Some(pos) = pos {
            g.label_pos.insert(p.edge_ids[i], pos);
        }
    }
    g
}

fn options(spacing: Option<(f64, f64)>) -> lay::Options {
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

/// Full layout when `opts.place` is empty, else incremental placement of those elements next to
/// the fixed ones.
pub fn auto_layout(u: &Usecase, opts: &LayoutOptions<'_>) -> Geometry {
    let p = prepare(u, opts.measurer);
    let o = options(Some((opts.node_spacing, opts.rank_spacing)));
    let layout = if opts.place.is_empty() {
        lay::layered(&p.graph, &o)
    } else {
        let placing: std::collections::HashSet<ElementId> = opts.place.iter().copied().collect();
        let fixed: HashMap<u64, Rect> = p
            .nodes
            .iter()
            .filter(|id| !placing.contains(id))
            .filter_map(|id| opts.fixed.rects.get(id).map(|r| (id.0, *r)))
            .collect();
        lay::place_incremental(&p.graph, &fixed, &o)
    };
    to_geometry(&p, layout)
}

/// Recompute routes and label positions from the rectangles in `g`.
pub fn reroute(u: &Usecase, g: &mut Geometry, m: &dyn TextMeasurer) {
    let p = prepare(u, m);
    let rects: HashMap<u64, Rect> = p
        .nodes
        .iter()
        .filter_map(|id| g.rects.get(id).map(|r| (id.0, *r)))
        .collect();
    let clusters: HashMap<u32, Rect> = p
        .cluster_ids
        .iter()
        .filter_map(|(cid, eid)| g.rects.get(eid).map(|r| (*cid, *r)))
        .collect();
    let (routes, labels) = lay::route_edges(&p.graph, &rects, &clusters, &options(None));
    g.routes.clear();
    g.label_pos.clear();
    for (i, route) in routes.into_iter().enumerate().take(p.edge_ids.len()) {
        if route.len() >= 2 {
            g.routes.insert(p.edge_ids[i], route);
        }
    }
    for (i, pos) in labels.into_iter().enumerate().take(p.edge_ids.len()) {
        if let Some(pos) = pos {
            g.label_pos.insert(p.edge_ids[i], pos);
        }
    }
}

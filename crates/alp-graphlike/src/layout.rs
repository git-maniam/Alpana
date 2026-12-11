//! Adapter between the flowchart model and the layered layout engine (`alp-layout`):
//! `DiagramKind::auto_layout` and `DiagramKind::reroute`.

use super::model::{Direction, GraphModel};
use super::scene;
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::Rect;
use std::collections::HashMap;

/// The layout graph of a flowchart plus the maps back to element ids.
pub struct Prepared {
    /// Graph for `alp-layout`.
    pub graph: lay::Graph,
    /// Layout edge index to the model edge's element id.
    pub edge_ids: Vec<ElementId>,
    /// Cluster id to subgraph element id.
    pub cluster_ids: HashMap<u32, ElementId>,
}

fn map_direction(d: Direction) -> lay::Direction {
    match d {
        Direction::TB | Direction::TD => lay::Direction::TB,
        Direction::BT => lay::Direction::BT,
        Direction::LR => lay::Direction::LR,
        Direction::RL => lay::Direction::RL,
    }
}

/// A node that stands for `name` in an edge: the node itself, or the first node inside the
/// subgraph (edges to subgraphs are routed to a member).
fn representative(f: &GraphModel, name: &str) -> Option<u64> {
    if let Some(n) = f.nodes.get(name) {
        return Some(n.eid.0);
    }
    let mut stack = vec![name.to_string()];
    let mut seen = 0;
    while let Some(cur) = stack.pop() {
        seen += 1;
        if seen > f.subgraphs.len() + 1 {
            break;
        }
        if let Some(n) = f
            .nodes
            .values()
            .find(|n| n.parent.as_deref() == Some(cur.as_str()))
        {
            return Some(n.eid.0);
        }
        stack.extend(
            f.subgraphs
                .iter()
                .filter(|s| s.semantic && s.parent.as_deref() == Some(cur.as_str()))
                .map(|s| s.name.clone()),
        );
    }
    None
}

/// Build the layout graph for `f`.
pub fn prepare(f: &GraphModel, m: &dyn TextMeasurer) -> Prepared {
    // Region markers (non-semantic containers) are not clusters; ids stay positional.
    let cluster_of = |name: &str| {
        f.subgraphs
            .iter()
            .position(|s| s.semantic && s.name == name)
            .map(|i| i as u32 + 1)
    };
    let clusters = f
        .subgraphs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.semantic)
        .map(|(i, s)| lay::Cluster {
            id: i as u32 + 1,
            parent: s.parent.as_deref().and_then(cluster_of),
            title: scene::title_size(s, m),
            direction: s.direction.map(map_direction),
        })
        .collect();
    let cluster_ids = f
        .subgraphs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.semantic)
        .map(|(i, s)| (i as u32 + 1, s.eid))
        .collect();
    let nodes = f
        .nodes
        .values()
        .map(|n| lay::Node {
            id: n.eid.0,
            size: scene::node_size(n, m),
            cluster: n.parent.as_deref().and_then(cluster_of),
        })
        .collect();
    let mut edges = Vec::new();
    let mut edge_ids = Vec::new();
    for e in &f.edges {
        let (Some(a), Some(b)) = (representative(f, &e.from), representative(f, &e.to)) else {
            // Keep indices aligned with `edge_ids`: a dangling edge becomes a self loop on nothing.
            edges.push(lay::Edge {
                from: u64::MAX,
                to: u64::MAX,
                min_len: 1,
                label: None,
            });
            edge_ids.push(e.eid);
            continue;
        };
        edges.push(lay::Edge {
            from: a,
            to: b,
            min_len: e.min_len.max(1),
            label: scene::edge_label_size(e, m),
        });
        edge_ids.push(e.eid);
    }
    Prepared {
        graph: lay::Graph {
            direction: map_direction(f.direction.unwrap_or(Direction::TB)),
            nodes,
            edges,
            clusters,
        },
        edge_ids,
        cluster_ids,
    }
}

/// Convert a layered layout back to element geometry.
pub fn to_geometry(p: &Prepared, l: lay::Layout) -> Geometry {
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
        if let Some(eid) = p.edge_ids.get(i) {
            if route.len() >= 2 {
                g.routes.insert(*eid, route);
            }
        }
    }
    for (i, pos) in l.label_pos.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (p.edge_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    g
}

fn options(opts: &LayoutOptions<'_>) -> lay::Options {
    lay::Options {
        node_spacing: opts.node_spacing,
        rank_spacing: opts.rank_spacing,
        ..lay::Options::default()
    }
}

/// Full layout when `opts.place` is empty, else incremental placement of those elements next to
/// the fixed ones.
pub fn auto_layout(f: &GraphModel, opts: &LayoutOptions<'_>) -> Geometry {
    let p = prepare(f, opts.measurer);
    let o = options(opts);
    let layout = if opts.place.is_empty() {
        lay::layered(&p.graph, &o)
    } else {
        let placing: std::collections::HashSet<ElementId> = opts.place.iter().copied().collect();
        let fixed: HashMap<u64, Rect> = f
            .nodes
            .values()
            .filter(|n| !placing.contains(&n.eid))
            .filter_map(|n| opts.fixed.rects.get(&n.eid).map(|r| (n.eid.0, *r)))
            .collect();
        lay::place_incremental(&p.graph, &fixed, &o)
    };
    let mut g = to_geometry(&p, layout);
    super::snap::snap_routes(f, &mut g);
    super::labels::declutter(f, &mut g, opts.measurer);
    g
}

/// Recompute routes and label positions from the rectangles in `g`.
pub fn reroute(f: &GraphModel, g: &mut Geometry, m: &dyn TextMeasurer) {
    let p = prepare(f, m);
    let rects: HashMap<u64, Rect> = f
        .nodes
        .values()
        .filter_map(|n| g.rects.get(&n.eid).map(|r| (n.eid.0, *r)))
        .collect();
    let clusters: HashMap<u32, Rect> = p
        .cluster_ids
        .iter()
        .filter_map(|(cid, eid)| g.rects.get(eid).map(|r| (*cid, *r)))
        .collect();
    let (routes, labels) = lay::route_edges(&p.graph, &rects, &clusters, &lay::Options::default());
    g.routes.clear();
    g.label_pos.clear();
    for (i, route) in routes.into_iter().enumerate() {
        if let (Some(eid), true) = (p.edge_ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in labels.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (p.edge_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    super::snap::snap_routes(f, g);
    super::labels::declutter(f, g, m);
}

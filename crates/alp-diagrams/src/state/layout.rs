//! Adapter between the state diagram and the layered layout engine (`alp-layout`):
//! `DiagramKind::auto_layout` and `DiagramKind::reroute`.
//!
//! Composites and concurrency regions become clusters; regions are stacked by invisible edges
//! between their first members. A note and the state it annotates share an invisible left-to-right
//! cluster, so the note sits beside the state. An empty cluster gets a placeholder node that has
//! no element. A transition to or from a composite is laid out against a node inside it and the
//! route is clipped to the composite's border afterwards.

use super::derive::Elem;
use super::model::{Dir, Side, StateDiagram, StmtKind, Stereo, ROOT};
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_mermaid_common::text::display_text;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect, Size};
use std::collections::{HashMap, HashSet};

/// State text size in px (Mermaid's default font size).
pub const FONT: f64 = 16.0;
/// Edge label text size.
pub const EDGE_FONT: f64 = 14.0;
/// Composite title and note text size.
pub const TITLE_FONT: f64 = 16.0;
/// Note text size.
pub const NOTE_FONT: f64 = 14.0;
/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
pub const LINE: f64 = 1.3;
/// Diameter of the start and end marks.
pub const DOT: f64 = 14.0;
/// Size of a choice diamond.
pub const CHOICE: f64 = 28.0;
const BAR_LONG: f64 = 70.0;
const BAR_THICK: f64 = 7.0;
const PLACEHOLDER: Size = Size::new(48.0, 28.0);

/// The effective direction of a scope: its own `direction`, else the enclosing one.
pub fn effective_dir(m: &StateDiagram, mut sid: usize) -> Dir {
    for _ in 0..=m.scopes.len() {
        if let Some(d) = m.direction_of(sid) {
            return d;
        }
        if sid == ROOT {
            break;
        }
        sid = m.d.scopes.get(sid).map_or(ROOT, |i| i.parent);
    }
    Dir::TB
}

fn map_dir(d: Dir) -> lay::Direction {
    match d {
        Dir::TB => lay::Direction::TB,
        Dir::BT => lay::Direction::BT,
        Dir::RL => lay::Direction::RL,
        Dir::LR => lay::Direction::LR,
    }
}

/// The title line (when a state has several descriptions) and the body text of a state.
pub fn state_text(name: &str, descs: &[String]) -> (Option<String>, String) {
    match descs {
        [] => (None, display_text(name)),
        [one] => (None, display_text(one)),
        [first, rest @ ..] => (Some(display_text(first)), rest.iter().map(|d| display_text(d)).collect::<Vec<_>>().join("\n")),
    }
}

/// Size of a plain state box for its text.
pub fn state_size(name: &str, descs: &[String], m: &dyn TextMeasurer) -> Size {
    let (title, body) = state_text(name, descs);
    let b = m.measure(&body, FONT, false);
    let (mut w, mut h) = (b.width, b.height + 20.0);
    if let Some(t) = title {
        let ts = m.measure(&t, FONT, true);
        w = w.max(ts.width);
        h += ts.height + 12.0;
    }
    Size::new((w + 32.0).max(60.0), h.max(34.0))
}

/// Size of a note for its text.
pub fn note_size(text: &str, m: &dyn TextMeasurer) -> Size {
    let s = m.measure(&display_text(text), NOTE_FONT, false);
    Size::new((s.width + 24.0).max(48.0), (s.height + 18.0).max(30.0))
}

/// The layout graph of a state diagram plus the maps back to element ids.
pub struct Prepared {
    /// Graph for `alp-layout`.
    pub graph: lay::Graph,
    /// Layout edge index to the transition's element id (`None` for helper edges).
    pub edge_ids: Vec<Option<ElementId>>,
    /// Composites at the two ends of each edge.
    pub edge_comps: Vec<(Option<ElementId>, Option<ElementId>)>,
    /// Cluster id to the element it stands for (composites and regions).
    pub cluster_ids: HashMap<u32, ElementId>,
    /// Nodes that are elements (the rest are placeholders).
    pub node_ids: HashSet<u64>,
    /// Placeholder node, the element whose cluster it fills.
    pub placeholders: Vec<(u64, ElementId)>,
}

/// Build the layout graph for `m`.
pub fn prepare(m: &StateDiagram, meas: &dyn TextMeasurer) -> Prepared {
    let d = &m.d;
    let mut clusters: Vec<lay::Cluster> = Vec::new();
    let mut cluster_ids: HashMap<u32, ElementId> = HashMap::new();
    let mut of_state: HashMap<&str, u32> = HashMap::new();
    let mut of_region: HashMap<usize, u32> = HashMap::new();
    let mut by_eid: HashMap<ElementId, u32> = HashMap::new();
    let mut next = 1u32;
    for (eid, e) in &d.elems {
        match e {
            Elem::State(n) if d.states[n].composite.is_some() => {
                of_state.insert(n.as_str(), next);
                by_eid.insert(*eid, next);
                cluster_ids.insert(next, *eid);
                next += 1;
            }
            Elem::Region(sc) => {
                of_region.insert(*sc, next);
                cluster_ids.insert(next, *eid);
                next += 1;
            }
            _ => {}
        }
    }
    let scope_cluster = |sc: usize| -> Option<u32> {
        if sc == ROOT {
            return None;
        }
        let info = d.scopes.get(sc)?;
        if info.n_regions > 1 {
            of_region.get(&sc).copied()
        } else {
            of_state.get(info.owner.as_deref()?).copied()
        }
    };
    for (_, e) in &d.elems {
        match e {
            Elem::State(n) => {
                let s = &d.states[n];
                let Some(&id) = of_state.get(n.as_str()) else { continue };
                let body_scopes = match s.composite.and_then(|l| m.stmt(l)).map(|x| &x.kind) {
                    Some(StmtKind::State(st)) => st.body.as_ref().map(|b| b.scopes.clone()).unwrap_or_default(),
                    _ => Vec::new(),
                };
                let (_, label) = state_text(n, &s.descs);
                let t = meas.measure(&label, TITLE_FONT, true);
                clusters.push(lay::Cluster {
                    id,
                    parent: scope_cluster(s.home),
                    title: Size::new(t.width + 16.0, t.height + 14.0),
                    direction: if body_scopes.len() == 1 { m.direction_of(body_scopes[0]).map(map_dir) } else { None },
                });
            }
            Elem::Region(sc) => {
                let owner = d.scopes[*sc].owner.as_deref().unwrap_or("");
                clusters.push(lay::Cluster {
                    id: of_region[sc],
                    parent: of_state.get(owner).copied(),
                    title: Size::ZERO,
                    direction: m.direction_of(*sc).map(map_dir),
                });
            }
            _ => {}
        }
    }
    let mut nodes: Vec<lay::Node> = Vec::new();
    let mut node_of: HashMap<u64, usize> = HashMap::new();
    let mut add = |nodes: &mut Vec<lay::Node>, id: u64, size: Size, cluster: Option<u32>| {
        node_of.insert(id, nodes.len());
        nodes.push(lay::Node { id, size, cluster });
    };
    let mut notes: Vec<(ElementId, String, Side)> = Vec::new();
    for (eid, e) in &d.elems {
        match e {
            Elem::State(n) => {
                let s = &d.states[n];
                if s.composite.is_some() {
                    continue;
                }
                let vertical = matches!(effective_dir(m, s.home), Dir::LR | Dir::RL);
                let size = match s.stereo {
                    Some(Stereo::Choice) => Size::new(CHOICE, CHOICE),
                    Some(_) if vertical => Size::new(BAR_THICK, BAR_LONG),
                    Some(_) => Size::new(BAR_LONG, BAR_THICK),
                    None => state_size(n, &s.descs, meas),
                };
                add(&mut nodes, eid.0, size, scope_cluster(s.home));
            }
            Elem::Start(sc) | Elem::End(sc) => add(&mut nodes, eid.0, Size::new(DOT, DOT), scope_cluster(*sc)),
            Elem::Note(sc, i) => {
                let StmtKind::Note(n) = &m.scopes[*sc].stmts[*i].kind else { continue };
                add(&mut nodes, eid.0, note_size(&n.text, meas), scope_cluster(*sc));
                notes.push((*eid, n.target.clone(), n.side));
            }
            _ => {}
        }
    }
    let mut helper: Vec<(u64, u64)> = Vec::new();
    let mut groups: HashMap<String, u32> = HashMap::new();
    let mut deferred: Vec<(ElementId, String, Side)> = Vec::new();
    for (nid, target, side) in notes {
        let tinfo = d.states.get(&target).filter(|s| s.composite.is_none());
        let Some(t) = tinfo else {
            deferred.push((nid, target, side));
            continue;
        };
        let g = *groups.entry(target.clone()).or_insert_with(|| {
            let id = next;
            next += 1;
            clusters.push(lay::Cluster { id, parent: scope_cluster(t.home), title: Size::ZERO, direction: Some(lay::Direction::LR) });
            if let Some(&i) = node_of.get(&t.eid.0) {
                nodes[i].cluster = Some(id);
            }
            id
        });
        if let Some(&i) = node_of.get(&nid.0) {
            nodes[i].cluster = Some(g);
        }
        helper.push(if side == Side::Right { (t.eid.0, nid.0) } else { (nid.0, t.eid.0) });
    }
    // The first node inside each cluster stands for it.
    let parent_of: HashMap<u32, Option<u32>> = clusters.iter().map(|c| (c.id, c.parent)).collect();
    let mut rep: HashMap<u32, u64> = HashMap::new();
    let propagate = |rep: &mut HashMap<u32, u64>, node: u64, mut cl: Option<u32>| {
        while let Some(c) = cl {
            if rep.contains_key(&c) {
                break;
            }
            rep.insert(c, node);
            cl = parent_of.get(&c).copied().flatten();
        }
    };
    for n in &nodes {
        propagate(&mut rep, n.id, n.cluster);
    }
    let mut placeholders = Vec::new();
    let mut ids: Vec<(u32, ElementId)> = cluster_ids.iter().map(|(c, e)| (*c, *e)).collect();
    ids.sort_by_key(|(c, _)| *c);
    for (c, eid) in ids {
        if !rep.contains_key(&c) {
            let id = u64::MAX - 1 - placeholders.len() as u64;
            nodes.push(lay::Node { id, size: PLACEHOLDER, cluster: Some(c) });
            placeholders.push((id, eid));
            propagate(&mut rep, id, Some(c));
        }
    }
    let node_ids: HashSet<u64> = node_of.keys().copied().collect();
    for (nid, target, side) in deferred {
        let Some(&c) = d.states.get(&target).and_then(|s| of_state.get(target.as_str()).filter(|_| s.composite.is_some())) else { continue };
        if let Some(&r) = rep.get(&c) {
            helper.push(if side == Side::Right { (r, nid.0) } else { (nid.0, r) });
        }
    }
    for (_, e) in &d.elems {
        let Elem::State(n) = e else { continue };
        let Some(StmtKind::State(st)) = d.states[n].composite.and_then(|l| m.stmt(l)).map(|x| &x.kind) else { continue };
        let Some(b) = &st.body else { continue };
        for w in b.scopes.windows(2) {
            if let (Some(a), Some(c)) = (of_region.get(&w[0]).and_then(|c| rep.get(c)), of_region.get(&w[1]).and_then(|c| rep.get(c))) {
                helper.push((*a, *c));
            }
        }
    }
    let mut edges = Vec::new();
    let mut edge_ids = Vec::new();
    let mut edge_comps = Vec::new();
    for ((eid, e), r) in d.elems.iter().zip(&d.refs) {
        let (Elem::Trans(sc, i), Some((a, b))) = (e, r.ends) else { continue };
        let StmtKind::Trans(t) = &m.scopes[*sc].stmts[*i].kind else { continue };
        let end = |x: ElementId| -> (u64, Option<ElementId>) {
            match by_eid.get(&x) {
                Some(c) => (rep.get(c).copied().unwrap_or(u64::MAX), Some(x)),
                None if node_ids.contains(&x.0) => (x.0, None),
                None => (u64::MAX, None),
            }
        };
        let ((from, fc), (to, tc)) = (end(a), end(b));
        let label = t.label.as_deref().filter(|l| !l.is_empty()).map(|l| {
            let s = meas.measure(&display_text(l), EDGE_FONT, false);
            Size::new(s.width + 8.0, s.height + 4.0)
        });
        edges.push(lay::Edge { from, to, min_len: 1, label });
        edge_ids.push(Some(*eid));
        edge_comps.push((fc, tc));
    }
    for (a, b) in helper {
        edges.push(lay::Edge { from: a, to: b, min_len: 1, label: None });
        edge_ids.push(None);
        edge_comps.push((None, None));
    }
    Prepared {
        graph: lay::Graph { direction: map_dir(effective_dir(m, ROOT)), nodes, edges, clusters },
        edge_ids,
        edge_comps,
        cluster_ids,
        node_ids,
        placeholders,
    }
}

fn options(opts: Option<&LayoutOptions<'_>>) -> lay::Options {
    let mut o = lay::Options { coord: lay::CoordAlgo::BrandesKoepf, routing: lay::Routing::Orthogonal, ..lay::Options::default() };
    if let Some(opts) = opts {
        o.node_spacing = opts.node_spacing;
        o.rank_spacing = opts.rank_spacing;
    }
    o
}

/// Cut `route` where it leaves `r`, when it starts inside it.
fn clip_start(route: &mut Vec<Point>, r: Rect) {
    let Some(i) = route.iter().position(|p| !r.contains(*p)) else { return };
    if i == 0 {
        return;
    }
    let (p, q) = (route[i - 1], route[i]);
    let mut t = 1.0f64;
    for (a, b, lo, hi) in [(p.x, q.x, r.x0, r.x1), (p.y, q.y, r.y0, r.y1)] {
        if (b - a).abs() > 1e-9 {
            let edge = if b > a { hi } else { lo };
            t = t.min(((edge - a) / (b - a)).clamp(0.0, 1.0));
        }
    }
    let cut = Point::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t);
    let mut out = vec![cut];
    out.extend_from_slice(&route[i..]);
    if out.len() >= 2 {
        *route = out;
    }
}

fn clip_routes(p: &Prepared, g: &mut Geometry) {
    for (i, comps) in p.edge_comps.iter().enumerate() {
        let Some(eid) = p.edge_ids[i] else { continue };
        let Some(mut route) = g.routes.remove(&eid) else { continue };
        if let Some(r) = comps.0.and_then(|c| g.rects.get(&c)) {
            clip_start(&mut route, *r);
        }
        if let Some(r) = comps.1.and_then(|c| g.rects.get(&c)) {
            route.reverse();
            clip_start(&mut route, *r);
            route.reverse();
        }
        g.routes.insert(eid, route);
    }
}

fn to_geometry(p: &Prepared, l: lay::Layout) -> Geometry {
    let mut g = Geometry::default();
    for (id, r) in l.rects {
        if p.node_ids.contains(&id) {
            g.rects.insert(ElementId(id), r);
        }
    }
    for (cid, r) in l.clusters {
        if let Some(eid) = p.cluster_ids.get(&cid) {
            g.rects.insert(*eid, r);
        }
    }
    for (i, route) in l.routes.into_iter().enumerate() {
        if let Some(Some(eid)) = p.edge_ids.get(i) {
            if route.len() >= 2 {
                g.routes.insert(*eid, route);
            }
        }
    }
    for (i, pos) in l.label_pos.into_iter().enumerate() {
        if let (Some(Some(eid)), Some(pos)) = (p.edge_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    clip_routes(p, &mut g);
    g
}

/// Full layout when `opts.place` is empty, else incremental placement of those elements next to
/// the fixed ones.
pub fn auto_layout(m: &StateDiagram, opts: &LayoutOptions<'_>) -> Geometry {
    let p = prepare(m, opts.measurer);
    let o = options(Some(opts));
    let layout = if opts.place.is_empty() {
        lay::layered(&p.graph, &o)
    } else {
        let placing: HashSet<ElementId> = opts.place.iter().copied().collect();
        let fixed: HashMap<u64, Rect> = p
            .node_ids
            .iter()
            .filter(|id| !placing.contains(&ElementId(**id)))
            .filter_map(|id| opts.fixed.rects.get(&ElementId(*id)).map(|r| (*id, *r)))
            .collect();
        lay::place_incremental(&p.graph, &fixed, &o)
    };
    to_geometry(&p, layout)
}

/// Recompute routes and label positions from the rectangles in `g`.
pub fn reroute(m: &StateDiagram, g: &mut Geometry, meas: &dyn TextMeasurer) {
    let p = prepare(m, meas);
    let mut rects: HashMap<u64, Rect> = p.node_ids.iter().filter_map(|id| g.rects.get(&ElementId(*id)).map(|r| (*id, *r))).collect();
    for (id, owner) in &p.placeholders {
        if let Some(r) = g.rects.get(owner) {
            rects.insert(*id, Rect::from_center_size(r.center(), PLACEHOLDER));
        }
    }
    let clusters: HashMap<u32, Rect> = p.cluster_ids.iter().filter_map(|(c, e)| g.rects.get(e).map(|r| (*c, *r))).collect();
    let (routes, labels) = lay::route_edges(&p.graph, &rects, &clusters, &options(None));
    g.routes.clear();
    g.label_pos.clear();
    for (i, route) in routes.into_iter().enumerate() {
        if let (Some(Some(eid)), true) = (p.edge_ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in labels.into_iter().enumerate() {
        if let (Some(Some(eid)), Some(pos)) = (p.edge_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
    clip_routes(&p, g);
}

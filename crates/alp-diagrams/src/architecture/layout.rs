//! First layout for Architecture (M-HLD step 3): the layered engine with groups as clusters, and
//! edges routed from the sides their ports name. Step 5 replaces the placement with one seeded
//! by the ports and `align` hints; the port routing stays.
//!
//! Every group, service and junction gets a rectangle (an empty group gets a default-sized frame
//! below the diagram), and every edge with two placed ends gets a route.

use super::model::Architecture;
use super::scene::{icon_box, label_size, service_size, JUNCTION};
use super::syntax::Port;
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect, Size};
use std::collections::HashMap;

/// Length of the straight piece leaving a port before the first bend.
const STUB: f64 = 20.0;
/// Size of a group with nothing in it.
const EMPTY_GROUP: Size = Size::new(160.0, 90.0);

fn horizontal(p: Port) -> bool {
    matches!(p, Port::L | Port::R)
}

pub fn auto_layout(m: &Architecture, opts: &LayoutOptions<'_>) -> Geometry {
    let meas = opts.measurer;
    let gidx: HashMap<&str, u32> = m.groups.iter().enumerate().map(|(i, g)| (g.id.as_str(), i as u32)).collect();
    let cluster = |p: &Option<String>| p.as_deref().and_then(|p| gidx.get(p).copied());
    let mut nodes = Vec::new();
    for s in &m.services {
        nodes.push(lay::Node { id: s.eid.0, size: service_size(s, meas), cluster: cluster(&s.parent) });
    }
    for j in &m.junctions {
        nodes.push(lay::Node { id: j.eid.0, size: Size::new(JUNCTION, JUNCTION), cluster: cluster(&j.parent) });
    }
    // Most edges horizontal → left to right, else top to bottom. Each layout edge runs from the
    // end that the port puts first in that direction, so `a:L -- R:b` places `b` before `a`.
    let horiz = m.edges.iter().filter(|e| horizontal(e.lhs.port)).count();
    let lr = horiz * 2 >= m.edges.len().max(1) && !m.edges.is_empty();
    let mut edges = Vec::new();
    for e in &m.edges {
        let (Some(a), Some(b)) = (m.eid_of(&e.lhs.id), m.eid_of(&e.rhs.id)) else {
            continue;
        };
        let back = matches!(e.lhs.port, Port::L | Port::T);
        let (from, to) = if back { (b.0, a.0) } else { (a.0, b.0) };
        edges.push(lay::Edge { from, to, min_len: 1, label: e.title.as_deref().map(|t| label_size(t, meas)) });
    }
    let clusters = m
        .groups
        .iter()
        .map(|g| lay::Cluster {
            id: gidx[g.id.as_str()],
            parent: cluster(&g.parent),
            title: Size::new(
                g.title.as_deref().map_or(0.0, |t| label_size(t, meas).width) + 40.0,
                32.0,
            ),
            direction: None,
        })
        .collect();
    let graph = lay::Graph {
        direction: if lr { lay::Direction::LR } else { lay::Direction::TB },
        nodes,
        edges,
        clusters,
    };
    let o = lay::Options {
        coord: lay::CoordAlgo::BrandesKoepf,
        routing: lay::Routing::Orthogonal,
        node_spacing: opts.node_spacing.max(40.0),
        rank_spacing: opts.rank_spacing.max(60.0),
        ..lay::Options::default()
    };
    let layout = lay::layered(&graph, &o);
    let mut g = Geometry::default();
    for (id, r) in &layout.rects {
        g.rects.insert(ElementId(*id), *r);
    }
    for (i, grp) in m.groups.iter().enumerate() {
        if let Some(r) = layout.clusters.get(&(i as u32)) {
            g.rects.insert(grp.eid, *r);
        }
    }
    // Groups the engine did not place (empty ones): a row of frames below everything.
    let bottom = g.bounds().map_or(0.0, |b| b.y1 + 40.0);
    let mut x = g.bounds().map_or(0.0, |b| b.x0);
    for grp in &m.groups {
        if let std::collections::hash_map::Entry::Vacant(v) = g.rects.entry(grp.eid) {
            v.insert(Rect::from_origin_size((x, bottom), EMPTY_GROUP));
            x += EMPTY_GROUP.width + 40.0;
        }
    }
    reroute(m, &mut g, meas);
    g
}

/// The attachment point of `port` on rectangle `r` and the outward direction.
fn port_point(r: Rect, port: Port) -> (Point, (f64, f64)) {
    let c = r.center();
    match port {
        Port::L => (Point::new(r.x0, c.y), (-1.0, 0.0)),
        Port::R => (Point::new(r.x1, c.y), (1.0, 0.0)),
        Port::T => (Point::new(c.x, r.y0), (0.0, -1.0)),
        Port::B => (Point::new(c.x, r.y1), (0.0, 1.0)),
    }
}

/// An orthogonal route from `a`'s `pa` side to `b`'s `pb` side: a stub out of each port and
/// one or two bends between.
pub fn port_route(a: Rect, pa: Port, b: Rect, pb: Port) -> Vec<Point> {
    let (p0, n0) = port_point(a, pa);
    let (p1, n1) = port_point(b, pb);
    let s0 = Point::new(p0.x + n0.0 * STUB, p0.y + n0.1 * STUB);
    let s1 = Point::new(p1.x + n1.0 * STUB, p1.y + n1.1 * STUB);
    let mut pts = vec![p0, s0];
    match (horizontal(pa), horizontal(pb)) {
        (true, true) => {
            let mx = (s0.x + s1.x) / 2.0;
            pts.push(Point::new(mx, s0.y));
            pts.push(Point::new(mx, s1.y));
        }
        (false, false) => {
            let my = (s0.y + s1.y) / 2.0;
            pts.push(Point::new(s0.x, my));
            pts.push(Point::new(s1.x, my));
        }
        (true, false) => pts.push(Point::new(s1.x, s0.y)),
        (false, true) => pts.push(Point::new(s0.x, s1.y)),
    }
    pts.push(s1);
    pts.push(p1);
    simplify(pts)
}

/// Drop repeated and collinear points.
fn simplify(pts: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_some_and(|q| (q.x - p.x).abs() < 1e-6 && (q.y - p.y).abs() < 1e-6) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let cross = (b.x - a.x) * (p.y - b.y) - (b.y - a.y) * (p.x - b.x);
            let same_way = (b.x - a.x) * (p.x - b.x) + (b.y - a.y) * (p.y - b.y) >= 0.0;
            if cross.abs() < 1e-6 && same_way {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Recompute every edge route and label position from the rectangles in `g`.
pub fn reroute(m: &Architecture, g: &mut Geometry, _meas: &dyn TextMeasurer) {
    g.routes.clear();
    g.label_pos.clear();
    let attach = |id: &str| -> Option<Rect> {
        let eid = m.eid_of(id)?;
        let r = *g.rects.get(&eid)?;
        Some(match m.services.iter().find(|s| s.eid == eid) {
            Some(_) => icon_box(r),
            None => r,
        })
    };
    let mut routes = Vec::new();
    for e in &m.edges {
        let (Some(a), Some(b)) = (attach(&e.lhs.id), attach(&e.rhs.id)) else {
            continue;
        };
        let route = port_route(a, e.lhs.port, b, e.rhs.port);
        if e.title.is_some() {
            if let Some(p) = longest_mid(&route) {
                g.label_pos.insert(e.eid, p);
            }
        }
        routes.push((e.eid, route));
    }
    g.routes.extend(routes);
}

/// Middle of the longest segment of `route`.
fn longest_mid(route: &[Point]) -> Option<Point> {
    route
        .windows(2)
        .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
        .map(|w| w[0].midpoint(w[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_leave_and_enter_through_their_ports() {
        let a = Rect::new(0.0, 0.0, 80.0, 80.0);
        let b = Rect::new(200.0, 100.0, 280.0, 180.0);
        let r = port_route(a, Port::R, b, Port::L);
        assert_eq!(r.first(), Some(&Point::new(80.0, 40.0)));
        assert_eq!(r.last(), Some(&Point::new(200.0, 140.0)));
        assert!(r.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y), "orthogonal: {r:?}");
        let r = port_route(a, Port::B, b, Port::T);
        assert_eq!(r.first(), Some(&Point::new(40.0, 80.0)));
        assert_eq!(r.last(), Some(&Point::new(240.0, 100.0)));
        let r = port_route(a, Port::R, b, Port::T);
        assert!(r.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y), "orthogonal: {r:?}");
    }
}

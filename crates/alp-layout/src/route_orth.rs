//! Orthogonal routing of layered layouts.
//!
//! Every edge is routed in the frame of its level (cross axis `c`, flow axis
//! `f`, flow increasing). It leaves its upstream end perpendicular to the
//! ranks, runs in the channel between two ranks to the column of the next
//! dummy node (or the port of the downstream end) and continues there. Back
//! edges are routed in flow order too (their chain is reversed), so they
//! follow their dummy column beside the nodes instead of crossing them.
//!
//! Within a channel the horizontal segments get tracks: segments whose
//! extents overlap are ordered to avoid crossings (pairwise costs, cycles
//! broken deterministically), the others share a track. Ports on a node side
//! are spread so that parallel edges never share a segment.

use std::collections::{BTreeMap, HashMap, HashSet};

use kurbo::{Point, Rect, Size};

use crate::route::{self_loop, Waypoints, LOOP_REACH};
use crate::{Direction, Graph, Options};

/// Minimum distance between a track and a rank border.
const MARGIN: f64 = 6.0;
/// Preferred distance between tracks.
const TRACK_STEP: f64 = 10.0;
/// Preferred distance between ports on one node side.
const PORT_STEP: f64 = 10.0;

/// Layout frame: `c` across the ranks, `f` along the flow.
#[derive(Clone, Copy)]
struct Frame(Direction);

impl Frame {
    fn to(self, p: Point) -> Point {
        match self.0 {
            Direction::TB => p,
            Direction::BT => Point::new(p.x, -p.y),
            Direction::LR => Point::new(p.y, p.x),
            Direction::RL => Point::new(p.y, -p.x),
        }
    }

    fn back(self, p: Point) -> Point {
        match self.0 {
            Direction::TB => p,
            Direction::BT => Point::new(p.x, -p.y),
            Direction::LR => Point::new(p.y, p.x),
            Direction::RL => Point::new(-p.y, p.x),
        }
    }

    fn rect(self, r: Rect) -> Rect {
        Rect::from_points(
            self.to(Point::new(r.x0, r.y0)),
            self.to(Point::new(r.x1, r.y1)),
        )
    }

    fn size(self, s: Size) -> Size {
        match self.0 {
            Direction::TB | Direction::BT => s,
            Direction::LR | Direction::RL => Size::new(s.height, s.width),
        }
    }
}

fn dir_index(d: Direction) -> u8 {
    match d {
        Direction::TB => 0,
        Direction::BT => 1,
        Direction::LR => 2,
        Direction::RL => 3,
    }
}

fn dir_of(i: u8) -> Direction {
    [Direction::TB, Direction::BT, Direction::LR, Direction::RL][i as usize % 4]
}

/// Makes every segment of the route horizontal or vertical (inserts an
/// elbow where a segment is diagonal) and drops repeated points.
pub(crate) fn make_axis_aligned(route: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(route.len() + 2);
    for &p in route {
        if let Some(&q) = out.last() {
            if (p.x - q.x).abs() > 1e-9 && (p.y - q.y).abs() > 1e-9 {
                out.push(Point::new(p.x, q.y));
            }
        }
        out.push(p);
    }
    out
}

/// Removes repeated points and collinear middle points.
fn simplify(route: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(route.len());
    for p in route {
        if out.last().is_some_and(|q| q.distance(p) < 1e-9) {
            continue;
        }
        while out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let same_x = (a.x - b.x).abs() < 1e-9 && (b.x - p.x).abs() < 1e-9;
            let same_y = (a.y - b.y).abs() < 1e-9 && (b.y - p.y).abs() < 1e-9;
            if same_x || same_y {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    out
}

/// Fallback for edges the channel router cannot handle (no chain, or an end
/// inside a cluster the chain skips): the free router, made axis-aligned.
fn fallback(
    g: &Graph,
    sorted: &[(u64, Rect)],
    rects: &HashMap<u64, Rect>,
    i: usize,
    o: &Options,
) -> Vec<Point> {
    let e = &g.edges[i];
    let obstacles: Vec<Rect> = sorted
        .iter()
        .filter(|(id, _)| *id != e.from && *id != e.to)
        .map(|(_, r)| *r)
        .collect();
    let r = crate::free_route::route(&[(e.from, e.to)], rects, &obstacles, o);
    simplify(make_axis_aligned(&r.into_iter().next().unwrap_or_default()))
}

/// See [`crate::route::route_all`]; this is the `Routing::Orthogonal` path.
pub(crate) fn route_all(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    boxes: &HashMap<u32, Rect>,
    way: &HashMap<usize, Waypoints>,
    o: &Options,
) -> (Vec<Vec<Point>>, Vec<Option<Point>>) {
    let n = g.edges.len();
    let mut routes: Vec<Vec<Point>> = vec![Vec::new(); n];
    let mut labels: Vec<Option<Point>> = vec![None; n];
    let mut reserved: Vec<Option<Point>> = vec![None; n];
    let mut groups: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
    let mut loops: HashMap<u64, usize> = HashMap::new();
    let mut looped: HashSet<u64> = HashSet::new();
    let mut need_place = vec![false; n];
    let mut sorted: Vec<(u64, Rect)> = rects.iter().map(|(k, r)| (*k, *r)).collect();
    sorted.sort_by_key(|(k, _)| *k);
    for (i, e) in g.edges.iter().enumerate() {
        let (Some(&ra), Some(_)) = (rects.get(&e.from), rects.get(&e.to)) else {
            continue;
        };
        if e.from == e.to {
            looped.insert(e.from);
            let k = loops.entry(e.from).or_insert(0);
            let (route, label) = self_loop(ra, *k, e.label.is_some());
            *k += 1;
            routes[i] = route;
            labels[i] = label;
            continue;
        }
        match way.get(&i) {
            Some(w) if w.local => groups.entry(dir_index(w.dir)).or_default().push(i),
            _ => {
                routes[i] = fallback(g, &sorted, rects, i, o);
                need_place[i] = e.label.is_some();
            }
        }
    }
    for (d, edges) in &groups {
        let (routed, bad) = route_group(g, rects, boxes, way, edges, Frame(dir_of(*d)), &looped);
        for i in bad {
            routes[i] = fallback(g, &sorted, rects, i, o);
            need_place[i] = g.edges[i].label.is_some();
        }
        for (i, route) in routed {
            if let Some(l) = way[&i].label.filter(|_| g.edges[i].label.is_some()) {
                reserved[i] = Some(l);
            } else {
                need_place[i] = g.edges[i].label.is_some();
            }
            routes[i] = route;
        }
    }
    let sizes: Vec<Option<Size>> = (0..n)
        .map(|i| {
            if need_place[i] {
                g.edges[i].label.map(crate::prep::clean)
            } else {
                None
            }
        })
        .collect();
    let node_rects: Vec<Rect> = sorted.iter().map(|(_, r)| *r).collect();
    let placed = crate::labels::place(&routes, &sizes, &node_rects);
    for i in 0..n {
        if labels[i].is_none() {
            labels[i] = reserved[i].or(placed[i]);
        }
    }
    (routes, labels)
}

/// One edge of a group, in flow order and the group's frame.
struct Item {
    idx: usize,
    rev: bool,
    u_id: u64,
    v_id: u64,
    u: Rect,
    v: Rect,
    /// Flow coordinate of the rank of `u` and of `v`.
    uf: f64,
    vf: f64,
    mid: Vec<Point>,
}

/// Flow extent of a rank.
#[derive(Clone, Copy)]
struct Ext {
    near: f64,
    far: f64,
}

fn lkey(f: f64) -> i64 {
    (f * 100.0).round() as i64
}

/// Spreads ports (sorted `want` positions) over `[c0, c1]`.
fn spread(c0: f64, c1: f64, want: &[f64]) -> Vec<f64> {
    let n = want.len();
    let m = ((c1 - c0) / 6.0).clamp(0.0, 6.0);
    let (lo, hi) = (c0 + m, c1 - m);
    if n == 0 || hi <= lo {
        return vec![(c0 + c1) / 2.0; n];
    }
    let sep = if n > 1 {
        PORT_STEP.min((hi - lo) / (n - 1) as f64)
    } else {
        0.0
    };
    let mut p: Vec<f64> = want.iter().map(|&x| x.clamp(lo, hi)).collect();
    for k in 1..n {
        p[k] = p[k].max(p[k - 1] + sep);
    }
    if p[n - 1] > hi {
        p[n - 1] = hi;
        for k in (0..n - 1).rev() {
            p[k] = p[k].min(p[k + 1] - sep);
        }
    }
    p
}

/// Preferred port positions of an edge without dummies.
fn direct_ports(u: Rect, v: Rect) -> (f64, f64) {
    let (cu, cv) = (u.center().x, v.center().x);
    let m = |r: Rect| ((r.x1 - r.x0) / 6.0).clamp(0.0, 6.0);
    let (lo, hi) = (
        u.x0.max(v.x0) + m(u).max(m(v)),
        u.x1.min(v.x1) - m(u).max(m(v)),
    );
    if lo <= hi {
        let s = ((cu + cv) / 2.0).clamp(lo, hi);
        (s, s)
    } else {
        (cv.clamp(u.x0, u.x1), cu.clamp(v.x0, v.x1))
    }
}

/// Assigns tracks to the horizontal segments `(a, b)` of one channel
/// (`a` is the cross position at the upstream rank, `b` at the downstream
/// one). Returns the track index of every segment and the track count.
/// Overlapping segments get ordered tracks that avoid crossings where
/// possible; the others share tracks.
pub(crate) fn assign_tracks(segs: &[(f64, f64)]) -> (Vec<usize>, usize) {
    const EPS: f64 = 1e-6;
    let n = segs.len();
    let range = |s: (f64, f64)| (s.0.min(s.1), s.0.max(s.1));
    let inside = |x: f64, r: (f64, f64)| x > r.0 + EPS && x < r.1 - EPS;
    // above[i] lists the segments that must lie below segment i.
    let mut below: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for i in 0..n {
        for j in i + 1..n {
            let (ri, rj) = (range(segs[i]), range(segs[j]));
            if ri.0 > rj.1 + 2.0 || rj.0 > ri.1 + 2.0 {
                continue;
            }
            let i_above = usize::from(inside(segs[j].0, ri)) + usize::from(inside(segs[i].1, rj));
            let j_above = usize::from(inside(segs[i].0, rj)) + usize::from(inside(segs[j].1, ri));
            let (hi, lo) = if j_above < i_above { (j, i) } else { (i, j) };
            below[hi].push(lo);
            indeg[lo] += 1;
        }
    }
    let mut track = vec![0usize; n];
    let mut done = vec![false; n];
    let mut count = 0;
    while count < n {
        let pick = (0..n)
            .find(|&v| !done[v] && indeg[v] == 0)
            .or_else(|| (0..n).find(|&v| !done[v]));
        let Some(v) = pick else { break };
        done[v] = true;
        count += 1;
        for &w in &below[v] {
            if !done[w] {
                track[w] = track[w].max(track[v] + 1);
                indeg[w] = indeg[w].saturating_sub(1);
            }
        }
    }
    let tracks = track.iter().copied().max().map_or(0, |m| m + 1);
    (track, tracks)
}

/// Position of track `t` of `count` in the channel `[lo, hi]`.
fn track_y(lo: f64, hi: f64, t: usize, count: usize) -> f64 {
    let span = hi - lo;
    if span <= 2.0 * MARGIN + 1.0 {
        return lo + span * (t + 1) as f64 / (count + 1) as f64;
    }
    let avail = span - 2.0 * MARGIN;
    let step = if count > 1 {
        TRACK_STEP.min(avail / (count - 1) as f64)
    } else {
        0.0
    };
    (lo + hi) / 2.0 + (t as f64 - (count as f64 - 1.0) / 2.0) * step
}

/// A horizontal segment of one edge in the channel between two ranks.
struct Seg {
    k: usize,
    j: usize,
    a: f64,
    b: f64,
    f0: f64,
    f1: f64,
}

/// Routes the local edges of one direction. Returns the routes (in the
/// original `from -> to` orientation) and the edges it could not handle.
fn route_group(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    boxes: &HashMap<u32, Rect>,
    way: &HashMap<usize, Waypoints>,
    edges: &[usize],
    fr: Frame,
    looped: &HashSet<u64>,
) -> (Vec<(usize, Vec<Point>)>, Vec<usize>) {
    let mut bad = Vec::new();
    // Rectangles as laid out: a node with a self loop reserves room to its right.
    let lrects: HashMap<u64, Rect> = rects
        .iter()
        .map(|(id, r)| {
            let room = if looped.contains(id) {
                LOOP_REACH + 10.0
            } else {
                0.0
            };
            (*id, Rect::new(r.x0, r.y0, r.x1 + room, r.y1))
        })
        .collect();
    let items = build_items(g, rects, &lrects, way, edges, fr, &mut bad);
    let ext = extents(fr, &lrects, boxes, &items, edges, way, g);
    let mut sides: BTreeMap<(u64, bool), Vec<(f64, usize)>> = BTreeMap::new();
    for (k, it) in items.iter().enumerate() {
        let (du, dv) = match (it.mid.first(), it.mid.last()) {
            (Some(f), Some(l)) => (f.x, l.x),
            _ => direct_ports(it.u, it.v),
        };
        sides.entry((it.u_id, false)).or_default().push((du, k));
        sides.entry((it.v_id, true)).or_default().push((dv, k));
    }
    let mut port_out = vec![0.0; items.len()];
    let mut port_in = vec![0.0; items.len()];
    for ((_, enter), list) in &mut sides {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let first = &items[list[0].1];
        let r = if *enter { first.v } else { first.u };
        let want: Vec<f64> = list.iter().map(|x| x.0).collect();
        for (&(_, k), p) in list.iter().zip(spread(r.x0, r.x1, &want)) {
            if *enter {
                port_in[k] = p;
            } else {
                port_out[k] = p;
            }
        }
    }
    let end_x = |k: usize, j: usize| -> (f64, f64) {
        let m = items[k].mid.len();
        let a = if j == 0 {
            port_out[k]
        } else {
            items[k].mid[j - 1].x
        };
        let b = if j == m {
            port_in[k]
        } else {
            items[k].mid[j].x
        };
        (a, b)
    };
    let mut gaps: BTreeMap<(i64, i64), Vec<Seg>> = BTreeMap::new();
    for (k, it) in items.iter().enumerate() {
        let fs: Vec<f64> = std::iter::once(it.uf)
            .chain(it.mid.iter().map(|p| p.y))
            .chain(std::iter::once(it.vf))
            .collect();
        for j in 0..=it.mid.len() {
            let (a, b) = end_x(k, j);
            if (a - b).abs() > 1e-9 {
                let seg = Seg {
                    k,
                    j,
                    a,
                    b,
                    f0: fs[j],
                    f1: fs[j + 1],
                };
                gaps.entry((lkey(fs[j]), lkey(fs[j + 1])))
                    .or_default()
                    .push(seg);
            }
        }
    }
    let mut ty: HashMap<(usize, usize), f64> = HashMap::new();
    for ((k0, k1), segs) in &gaps {
        let lo = ext.get(k0).map_or(segs[0].f0, |e| e.far);
        let hi = ext.get(k1).map_or(segs[0].f1, |e| e.near);
        let pairs: Vec<(f64, f64)> = segs.iter().map(|s| (s.a, s.b)).collect();
        let (tracks, count) = assign_tracks(&pairs);
        for (s, t) in segs.iter().zip(tracks) {
            ty.insert((s.k, s.j), track_y(lo, hi, t, count));
        }
    }
    let mut out = Vec::with_capacity(items.len());
    for (k, it) in items.iter().enumerate() {
        let mut pts = vec![Point::new(port_out[k], it.u.y1)];
        for j in 0..=it.mid.len() {
            if let Some(&y) = ty.get(&(k, j)) {
                let (a, b) = end_x(k, j);
                pts.push(Point::new(a, y));
                pts.push(Point::new(b, y));
            }
        }
        pts.push(Point::new(port_in[k], it.v.y0));
        let mut route: Vec<Point> = pts.into_iter().map(|p| fr.back(p)).collect();
        if it.rev {
            route.reverse();
        }
        out.push((it.idx, simplify(route)));
    }
    (out, bad)
}

/// Builds the items of a group; edges whose chain is inconsistent with the
/// end rectangles go to `bad`.
fn build_items(
    g: &Graph,
    rects: &HashMap<u64, Rect>,
    lrects: &HashMap<u64, Rect>,
    way: &HashMap<usize, Waypoints>,
    edges: &[usize],
    fr: Frame,
    bad: &mut Vec<usize>,
) -> Vec<Item> {
    let mut items = Vec::new();
    for &i in edges {
        let e = &g.edges[i];
        let (a, b) = (fr.rect(rects[&e.from]), fr.rect(rects[&e.to]));
        let (fa, fb) = (
            fr.rect(lrects[&e.from]).center().y,
            fr.rect(lrects[&e.to]).center().y,
        );
        let mut mid: Vec<Point> = way[&i].points.iter().map(|&p| fr.to(p)).collect();
        let rev = fa > fb;
        let (u, v, u_id, v_id, uf, vf) = if rev {
            mid.reverse();
            (b, a, e.to, e.from, fb, fa)
        } else {
            (a, b, e.from, e.to, fa, fb)
        };
        let mut f = uf;
        let ok = mid.iter().all(|p| {
            let up = p.y > f + 1e-6;
            f = p.y;
            up
        }) && vf > f + 1e-6;
        if ok {
            items.push(Item {
                idx: i,
                rev,
                u_id,
                v_id,
                u,
                v,
                uf,
                vf,
                mid,
            });
        } else {
            bad.push(i);
        }
    }
    items
}

/// Builds the rank extents of one frame.
fn extents(
    fr: Frame,
    rects: &HashMap<u64, Rect>,
    boxes: &HashMap<u32, Rect>,
    items: &[Item],
    edges: &[usize],
    way: &HashMap<usize, Waypoints>,
    g: &Graph,
) -> HashMap<i64, Ext> {
    let mut ext: HashMap<i64, Ext> = HashMap::new();
    let mut add = |r: Rect| {
        let e = ext.entry(lkey(r.center().y)).or_insert(Ext {
            near: r.y0,
            far: r.y1,
        });
        e.near = e.near.min(r.y0);
        e.far = e.far.max(r.y1);
    };
    for r in rects.values().chain(boxes.values()) {
        add(fr.rect(*r));
    }
    for it in items {
        for p in &it.mid {
            add(Rect::new(p.x, p.y, p.x, p.y));
        }
    }
    for &i in edges {
        if let (Some(l), Some(s)) = (way[&i].label, g.edges[i].label) {
            add(Rect::from_center_size(
                fr.to(l),
                fr.size(crate::prep::clean(s)),
            ));
        }
    }
    ext
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disjoint_segments_share_a_track() {
        let (t, n) = assign_tracks(&[(0.0, 10.0), (50.0, 60.0)]);
        assert_eq!((t, n), (vec![0, 0], 1));
    }

    #[test]
    fn overlapping_segments_avoid_crossing() {
        // 0->10 and 5->15: the right-going pair nests without crossings only
        // when the second one lies above the first.
        let (t, n) = assign_tracks(&[(0.0, 10.0), (5.0, 15.0)]);
        assert_eq!(n, 2);
        assert!(t[1] < t[0]);
    }

    #[test]
    fn cyclic_preferences_still_terminate() {
        let segs = [(0.0, 20.0), (10.0, 30.0), (20.0, 0.0), (5.0, 25.0)];
        let (t, n) = assign_tracks(&segs);
        assert_eq!(t.len(), 4);
        assert!((1..=4).contains(&n));
    }

    #[test]
    fn diagonal_segments_get_an_elbow() {
        let r = make_axis_aligned(&[Point::new(0.0, 0.0), Point::new(5.0, 5.0)]);
        assert_eq!(r.len(), 3);
        assert!(r.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y));
    }
}

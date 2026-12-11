//! Incremental placement of nodes that have no position yet.

use std::collections::HashMap;

use kurbo::{Point, Rect, Size};

use crate::prep::{clean, Prepared};
use crate::route::{route_all, LOOP_REACH};
use crate::{Direction, Graph, Layout, Options};

const CELL: f64 = 128.0;
const MAX_CELLS: i64 = 64;
/// Candidate offsets tried along the cross axis before falling back.
const MAX_PROBES: i64 = 120;

/// Spatial hash over rectangles, used for overlap queries.
#[derive(Default)]
struct Grid {
    rects: Vec<Rect>,
    cells: HashMap<(i64, i64), Vec<usize>>,
    big: Vec<usize>,
}

fn cell_range(r: Rect) -> (i64, i64, i64, i64) {
    let f = |v: f64| (v / CELL).floor() as i64;
    (f(r.x0), f(r.y0), f(r.x1), f(r.y1))
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

impl Grid {
    fn insert(&mut self, r: Rect) {
        let k = self.rects.len();
        self.rects.push(r);
        let (x0, y0, x1, y1) = cell_range(r);
        if x1 - x0 > MAX_CELLS || y1 - y0 > MAX_CELLS {
            self.big.push(k);
            return;
        }
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                self.cells.entry((cx, cy)).or_default().push(k);
            }
        }
    }

    fn hits(&self, r: Rect) -> bool {
        if self.big.iter().any(|&k| overlaps(self.rects[k], r)) {
            return true;
        }
        let (x0, y0, x1, y1) = cell_range(r);
        if x1 - x0 > MAX_CELLS || y1 - y0 > MAX_CELLS {
            return self.rects.iter().any(|&b| overlaps(b, r));
        }
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let hit = self
                    .cells
                    .get(&(cx, cy))
                    .is_some_and(|v| v.iter().any(|&k| overlaps(self.rects[k], r)));
                if hit {
                    return true;
                }
            }
        }
        false
    }
}

/// Maps rectangles to a frame where flow runs along +f and the cross axis is c.
#[derive(Clone, Copy)]
struct Frame(Direction);

impl Frame {
    fn fc(self, p: Point) -> (f64, f64) {
        match self.0 {
            Direction::TB => (p.y, p.x),
            Direction::BT => (-p.y, p.x),
            Direction::LR => (p.x, p.y),
            Direction::RL => (-p.x, p.y),
        }
    }

    fn point(self, f: f64, c: f64) -> Point {
        match self.0 {
            Direction::TB => Point::new(c, f),
            Direction::BT => Point::new(c, -f),
            Direction::LR => Point::new(f, c),
            Direction::RL => Point::new(-f, c),
        }
    }

    /// Half extents along (flow, cross).
    fn half(self, s: Size) -> (f64, f64) {
        match self.0 {
            Direction::TB | Direction::BT => (s.height / 2.0, s.width / 2.0),
            Direction::LR | Direction::RL => (s.width / 2.0, s.height / 2.0),
        }
    }
}

/// Bounding rectangles of the clusters that contain at least one placed node.
pub(crate) fn cluster_rects(
    g: &Graph,
    p: &Prepared,
    rects: &HashMap<u64, Rect>,
    o: &Options,
) -> HashMap<u32, Rect> {
    let mut boxes: HashMap<usize, Rect> = HashMap::new();
    for (i, id) in p.node_ids.iter().enumerate() {
        let Some(r) = id.and_then(|id| rects.get(&id)) else {
            continue;
        };
        for c in p.node_chain(i) {
            boxes
                .entry(c)
                .and_modify(|b| *b = b.union(*r))
                .or_insert(*r);
        }
    }
    // Deepest clusters first so a parent also encloses its children's padding.
    let mut order: Vec<usize> = boxes.keys().copied().collect();
    order.sort_by_key(|&c| (std::cmp::Reverse(p.cluster_depth[c]), c));
    let pad = o.cluster_padding.max(0.0);
    let mut done: HashMap<usize, Rect> = HashMap::new();
    for c in order {
        let mut b = boxes[&c];
        for (&d, r) in &done {
            if p.cluster_parent[d] == Some(c) {
                b = b.union(*r);
            }
        }
        let title: Size = clean(g.clusters[p.cluster_src[c]].title);
        let w = (b.width() + 2.0 * pad).max(title.width + 2.0 * pad);
        let cx = b.center().x;
        done.insert(
            c,
            Rect::new(
                cx - w / 2.0,
                b.y0 - pad - title.height,
                cx + w / 2.0,
                b.y1 + pad,
            ),
        );
    }
    done.into_iter()
        .map(|(c, r)| (p.cluster_ids[c], r))
        .collect()
}

/// See [`crate::place_incremental`].
pub(crate) fn place(g: &Graph, fixed: &HashMap<u64, Rect>, o: &Options) -> Layout {
    let p = Prepared::new(g, o);
    let frame = Frame(g.direction);
    let mut grid = Grid::default();
    let mut rects: HashMap<u64, Rect> = HashMap::new();
    let mut hull: Option<Rect> = None;
    let mut todo = Vec::new();
    for (i, id) in p.node_ids.iter().enumerate() {
        let Some(id) = *id else { continue };
        match fixed.get(&id).filter(|r| r.is_finite()) {
            Some(&r) => {
                rects.insert(id, r);
                grid.insert(r);
                hull = Some(hull.map_or(r, |h| h.union(r)));
            }
            None => todo.push(i),
        }
    }
    let n = p.sizes.len();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in p.edges.iter().flatten() {
        if a != b {
            succs[a].push(b);
            preds[b].push(a);
        }
    }
    let rect_of =
        |rects: &HashMap<u64, Rect>, v: usize| p.node_ids[v].and_then(|id| rects.get(&id).copied());
    while !todo.is_empty() {
        let pick = todo
            .iter()
            .position(|&v| {
                preds[v]
                    .iter()
                    .chain(&succs[v])
                    .any(|&w| rect_of(&rects, w).is_some())
            })
            .unwrap_or(0);
        let v = todo.remove(pick);
        let size = p.sizes[v];
        let room = if p.has_loop[v] {
            LOOP_REACH + 10.0
        } else {
            0.0
        };
        let (hf, hc) = frame.half(Size::new(size.width + room, size.height));
        let before: Vec<Rect> = preds[v]
            .iter()
            .filter_map(|&w| rect_of(&rects, w))
            .collect();
        let after: Vec<Rect> = succs[v]
            .iter()
            .filter_map(|&w| rect_of(&rects, w))
            .collect();
        let cross_of = |rs: &[Rect]| {
            rs.iter().map(|r| frame.fc(r.center()).1).sum::<f64>() / rs.len().max(1) as f64
        };
        let ext = |r: &Rect| {
            let (f, _) = frame.fc(r.center());
            let (h, _) = frame.half(r.size());
            (f - h, f + h)
        };
        let (flow, cross) = if !before.is_empty() {
            let far = before
                .iter()
                .map(|r| ext(r).1)
                .fold(f64::NEG_INFINITY, f64::max);
            let all: Vec<Rect> = before.iter().chain(&after).copied().collect();
            (far + o.rank_spacing + hf, cross_of(&all))
        } else if !after.is_empty() {
            let near = after.iter().map(|r| ext(r).0).fold(f64::INFINITY, f64::min);
            (near - o.rank_spacing - hf, cross_of(&after))
        } else if let Some(h) = hull {
            let (f0, _) = ext(&h);
            let cmax = [h.origin(), Point::new(h.x1, h.y1)]
                .iter()
                .map(|&q| frame.fc(q).1)
                .fold(f64::NEG_INFINITY, f64::max);
            (f0 + hf, cmax + o.node_spacing + hc)
        } else {
            (hf, hc)
        };
        let build = |c: f64| {
            let centre = frame.point(flow, c);
            let x0 = centre.x - (size.width + room) / 2.0;
            Rect::new(
                x0,
                centre.y - size.height / 2.0,
                x0 + size.width,
                centre.y + size.height / 2.0,
            )
        };
        let probe = |c: f64| {
            let r = build(c);
            let full = Rect::new(r.x0, r.y0, r.x1 + room, r.y1)
                .inflate(o.node_spacing / 2.0, o.node_spacing / 2.0);
            !grid.hits(full)
        };
        let step = (2.0 * hc + o.node_spacing).max(10.0) / 2.0;
        let mut chosen = None;
        for k in 0..=MAX_PROBES {
            let off = if k % 2 == 0 { k / 2 } else { -(k + 1) / 2 } as f64;
            if probe(cross + off * step) {
                chosen = Some(cross + off * step);
                break;
            }
        }
        let c = chosen.unwrap_or_else(|| {
            let h = hull.unwrap_or(Rect::ZERO);
            let cmax = [h.origin(), Point::new(h.x1, h.y1)]
                .iter()
                .map(|&q| frame.fc(q).1)
                .fold(f64::NEG_INFINITY, f64::max);
            cmax + o.node_spacing + hc + step
        });
        let r = build(c);
        let guard = Rect::new(r.x0, r.y0, r.x1 + room, r.y1);
        if let Some(id) = p.node_ids[v] {
            rects.insert(id, r);
        }
        grid.insert(guard);
        hull = Some(hull.map_or(guard, |h| h.union(guard)));
    }
    let clusters = cluster_rects(g, &p, &rects, o);
    let (routes, label_pos) = route_all(g, &rects, &clusters, &HashMap::new(), o);
    Layout {
        rects,
        clusters,
        routes,
        label_pos,
    }
}

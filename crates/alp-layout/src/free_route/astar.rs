//! A* with a bend penalty on a sparse grid of rectangle borders.

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

use kurbo::{Point, Rect};

use super::geom::{port, seg_hits_rect, seg_on_border, simplify};

/// Cost of one bend, in points of path length.
const BEND_PENALTY: f64 = 30.0;
/// Reach of the search box around the two end rectangles.
const SEARCH_GROW: f64 = 200.0;
/// Safety cap on expanded states.
const MAX_EXPANSIONS: usize = 400_000;

#[derive(Clone, Copy, PartialEq)]
struct Key(f64);
impl Eq for Key {}
impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

fn sorted_unique(mut v: Vec<f64>) -> Vec<f64> {
    v.retain(|x| x.is_finite());
    v.sort_by(f64::total_cmp);
    v.dedup();
    v
}

fn index_of(v: &[f64], x: f64) -> Option<usize> {
    v.binary_search_by(|a| a.total_cmp(&x)).ok()
}

/// Finds an obstacle-free orthogonal route from `ra` to `rb`, or `None`.
/// `obstacles` must not contain rectangles that enclose an end.
pub(super) fn search(ra: Rect, rb: Rect, obstacles: &[Rect], margin: f64) -> Option<Vec<Point>> {
    let bbox = ra.union(rb).inflate(SEARCH_GROW, SEARCH_GROW);
    let rel: Vec<Rect> = obstacles
        .iter()
        .copied()
        .filter(|r| r.x0 < bbox.x1 && r.x1 > bbox.x0 && r.y0 < bbox.y1 && r.y1 > bbox.y0)
        .collect();
    let mut xs = vec![bbox.x0, bbox.x1];
    let mut ys = vec![bbox.y0, bbox.y1];
    for r in rel.iter().chain([&ra, &rb]) {
        xs.extend([r.x0 - margin, r.x1 + margin]);
        ys.extend([r.y0 - margin, r.y1 + margin]);
    }
    for r in [&ra, &rb] {
        xs.extend([r.x0, r.x1, r.center().x]);
        ys.extend([r.y0, r.y1, r.center().y]);
    }
    xs.retain(|&x| x >= bbox.x0 && x <= bbox.x1);
    ys.retain(|&y| y >= bbox.y0 && y <= bbox.y1);
    let (xs, ys) = (sorted_unique(xs), sorted_unique(ys));
    let ny = ys.len();
    let pt = |i: usize, j: usize| Point::new(xs[i], ys[j]);
    let node_of = |p: Point| Some((index_of(&xs, p.x)?, index_of(&ys, p.y)?));
    let starts: Vec<(usize, usize)> = (0..4).filter_map(|d| node_of(port(ra, d))).collect();
    let goals: Vec<(usize, usize)> = (0..4).filter_map(|d| node_of(port(rb, d))).collect();
    if starts.is_empty() || goals.is_empty() {
        return None;
    }
    let blocked = |a: Point, b: Point| {
        rel.iter().any(|r| seg_hits_rect(a, b, *r))
            || [ra, rb]
                .iter()
                .any(|r| seg_hits_rect(a, b, *r) || seg_on_border(a, b, *r))
    };
    let heur = |i: usize, j: usize| {
        goals
            .iter()
            .map(|&(gi, gj)| (xs[i] - xs[gi]).abs() + (ys[j] - ys[gj]).abs())
            .fold(f64::INFINITY, f64::min)
    };
    let total = xs.len() * ny * 5;
    let mut dist = vec![f64::INFINITY; total];
    let mut parent = vec![usize::MAX; total];
    let mut heap = BinaryHeap::new();
    for &(i, j) in &starts {
        let s = (i * ny + j) * 5 + 4;
        dist[s] = 0.0;
        heap.push(Reverse((Key(heur(i, j)), s)));
    }
    let mut expanded = 0;
    while let Some(Reverse((_, s))) = heap.pop() {
        let (cell, d) = (s / 5, s % 5);
        let (i, j) = (cell / ny, cell % ny);
        if d < 4 && goals.contains(&(i, j)) {
            return Some(rebuild(s, &parent, ny, &xs, &ys));
        }
        expanded += 1;
        if expanded > MAX_EXPANSIONS {
            return None;
        }
        let g = dist[s];
        for nd in 0..4 {
            if d < 4 && nd == (d + 2) % 4 {
                continue;
            }
            let (ni, nj) = match nd {
                0 => (i + 1, j),
                1 => (i, j + 1),
                2 => (i.wrapping_sub(1), j),
                _ => (i, j.wrapping_sub(1)),
            };
            if ni >= xs.len() || nj >= ny {
                continue;
            }
            let (a, b) = (pt(i, j), pt(ni, nj));
            if blocked(a, b) {
                continue;
            }
            let bend = if d < 4 && d != nd { BEND_PENALTY } else { 0.0 };
            let ng = g + a.distance(b) + bend;
            let ns = (ni * ny + nj) * 5 + nd;
            if ng < dist[ns] {
                dist[ns] = ng;
                parent[ns] = s;
                heap.push(Reverse((Key(ng + heur(ni, nj)), ns)));
            }
        }
    }
    None
}

fn rebuild(mut s: usize, parent: &[usize], ny: usize, xs: &[f64], ys: &[f64]) -> Vec<Point> {
    let mut pts = Vec::new();
    loop {
        let cell = s / 5;
        pts.push(Point::new(xs[cell / ny], ys[cell % ny]));
        if parent[s] == usize::MAX {
            break;
        }
        s = parent[s];
    }
    pts.reverse();
    simplify(pts)
}

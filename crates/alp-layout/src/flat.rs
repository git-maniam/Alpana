//! Flat (cluster-free) layout: components, packing and direction transform.

use kurbo::{Point, Size};

use crate::component::{layout_component, Chain, CompEdge};
use crate::{Direction, Options};

/// An edge of the flat problem.
pub(crate) struct FEdge {
    pub from: usize,
    pub to: usize,
    pub min_len: u32,
    /// Label size in the final frame.
    pub label: Option<Size>,
}

/// Result of a flat layout, in the final frame.
pub(crate) struct FlatResult {
    /// Centre of every item relative to the top-left of `extent`.
    pub centers: Vec<Point>,
    /// Size of the whole drawing, including edge waypoints.
    pub extent: Size,
    /// One chain per edge (original orientation).
    pub chains: Vec<Chain>,
}

fn find(parent: &mut [usize], mut v: usize) -> usize {
    while parent[v] != v {
        parent[v] = parent[parent[v]];
        v = parent[v];
    }
    v
}

fn swapped(s: Size, dir: Direction) -> Size {
    match dir {
        Direction::TB | Direction::BT => s,
        Direction::LR | Direction::RL => Size::new(s.height, s.width),
    }
}

fn transform(p: Point, h: f64, dir: Direction) -> Point {
    match dir {
        Direction::TB => p,
        Direction::BT => Point::new(p.x, h - p.y),
        Direction::LR => Point::new(p.y, p.x),
        Direction::RL => Point::new(h - p.y, p.x),
    }
}

/// Lays out `sizes` (final-frame item sizes) connected by `edges`.
/// Connected components are laid out independently and packed side by side.
pub(crate) fn layout_flat(
    sizes: &[Size],
    edges: &[FEdge],
    dir: Direction,
    o: &Options,
) -> FlatResult {
    let n = sizes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for e in edges {
        let (a, b) = (find(&mut parent, e.from), find(&mut parent, e.to));
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }
    let root: Vec<usize> = (0..n).map(|v| find(&mut parent, v)).collect();
    let mut local = vec![0usize; n];
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); n];
    for v in 0..n {
        local[v] = members[root[v]].len();
        members[root[v]].push(v);
    }
    let mut comp_edges: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, e) in edges.iter().enumerate() {
        comp_edges[root[e.from]].push(i);
    }
    let mut centers = vec![Point::ZERO; n];
    let mut chains = vec![Chain::default(); edges.len()];
    let (mut ox, mut height) = (0.0f64, 0.0f64);
    let mut first = true;
    for r in 0..n {
        if members[r].is_empty() {
            continue;
        }
        let csizes: Vec<Size> = members[r].iter().map(|&v| swapped(sizes[v], dir)).collect();
        let cedges: Vec<CompEdge> = comp_edges[r]
            .iter()
            .map(|&i| CompEdge {
                from: local[edges[i].from],
                to: local[edges[i].to],
                min_len: edges[i].min_len,
                label: edges[i].label.map(|s| swapped(s, dir)),
            })
            .collect();
        let res = layout_component(&csizes, &cedges, o);
        if !first {
            ox += o.node_spacing;
        }
        first = false;
        let shift = |p: Point| Point::new(p.x + ox, p.y);
        for (k, &v) in members[r].iter().enumerate() {
            centers[v] = shift(res.centers[k]);
        }
        for (k, &i) in comp_edges[r].iter().enumerate() {
            let c = &res.chains[k];
            chains[i] = Chain {
                points: c.points.iter().map(|&p| shift(p)).collect(),
                label: c.label.map(shift),
            };
        }
        ox += res.extent.width;
        height = height.max(res.extent.height);
    }
    for c in &mut centers {
        *c = transform(*c, height, dir);
    }
    for c in &mut chains {
        for p in &mut c.points {
            *p = transform(*p, height, dir);
        }
        c.label = c.label.map(|p| transform(p, height, dir));
    }
    FlatResult {
        centers,
        extent: swapped(Size::new(ox, height), dir),
        chains,
    }
}

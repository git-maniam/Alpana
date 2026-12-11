//! Layered layout of one connected component, in the top-to-bottom frame.

use kurbo::{Point, Size};

use crate::coord::{assign_x, CoordInput};
use crate::coord_bk::assign_x as assign_x_bk;
use crate::cycles::reversed_edges;
use crate::order::{initial_layers, reduce_crossings, Adj};
use crate::rank::assign_ranks;
use crate::{CoordAlgo, Options};

/// An edge of a component (local node indices, sizes in the TB frame).
pub(crate) struct CompEdge {
    pub from: usize,
    pub to: usize,
    pub min_len: u32,
    pub label: Option<Size>,
}

/// Waypoints of one edge, in its original `from -> to` orientation.
#[derive(Clone, Debug, Default)]
pub(crate) struct Chain {
    /// Dummy-node positions between the endpoints.
    pub points: Vec<Point>,
    /// Centre of the label, if the edge has one.
    pub label: Option<Point>,
}

/// Result of laying out one component.
pub(crate) struct CompResult {
    /// Centre of every node, relative to the top-left of `extent`.
    pub centers: Vec<Point>,
    /// Bounding size including dummy nodes.
    pub extent: Size,
    /// One chain per input edge.
    pub chains: Vec<Chain>,
}

/// Lays out a connected component; all sizes are in the TB frame.
pub(crate) fn layout_component(sizes: &[Size], edges: &[CompEdge], o: &Options) -> CompResult {
    let n = sizes.len();
    let doubled = edges.iter().any(|e| e.label.is_some());
    let mult = if doubled { 2 } else { 1 };
    let pairs: Vec<(usize, usize)> = edges.iter().map(|e| (e.from, e.to)).collect();
    let rev = reversed_edges(n, &pairs);
    let eff: Vec<(usize, usize, u32)> = edges
        .iter()
        .zip(&rev)
        .map(|(e, &r)| {
            let (a, b) = if r { (e.to, e.from) } else { (e.from, e.to) };
            (a, b, e.min_len * mult)
        })
        .collect();
    let mut rank = assign_ranks(n, &eff);
    let mut width: Vec<f64> = sizes.iter().map(|s| s.width).collect();
    let mut height: Vec<f64> = sizes.iter().map(|s| s.height).collect();
    let mut up: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut down: Vec<Vec<usize>> = vec![Vec::new(); n];
    // Per edge: (dummy ids in effective order, index of the label dummy).
    let mut dummies: Vec<(Vec<usize>, Option<usize>)> = Vec::with_capacity(edges.len());
    for (e, &(a, b, _)) in eff.iter().enumerate() {
        let len = (rank[b] - rank[a]) as usize;
        let label_at = (edges[e].label.is_some() && len >= 2).then(|| len / 2 - 1);
        let mut ids = Vec::with_capacity(len.saturating_sub(1));
        let mut prev = a;
        for k in 0..len.saturating_sub(1) {
            let d = rank.len();
            rank.push(rank[a] + 1 + k as u32);
            let (w, h) = match (label_at, edges[e].label) {
                (Some(at), Some(s)) if at == k => (s.width, s.height),
                _ => (0.0, 0.0),
            };
            width.push(w);
            height.push(h);
            up.push(Vec::new());
            down.push(Vec::new());
            down[prev].push(d);
            up[d].push(prev);
            ids.push(d);
            prev = d;
        }
        down[prev].push(b);
        up[b].push(prev);
        dummies.push((ids, label_at));
    }
    let total = rank.len();
    let adj = Adj { up, down };
    let nlayers = rank.iter().copied().max().map_or(0, |m| m as usize + 1);
    let mut layers = initial_layers(&rank, &adj, nlayers);
    reduce_crossings(&mut layers, &adj, total);
    let is_dummy: Vec<bool> = (0..total).map(|v| v >= n).collect();
    let input = CoordInput {
        layers: &layers,
        adj: &adj,
        width: &width,
        dummy: &is_dummy,
        spacing: o.node_spacing,
    };
    let x = match o.coord {
        CoordAlgo::Barycentric => assign_x(&input),
        CoordAlgo::BrandesKoepf => assign_x_bk(&input),
    };
    let gap = if doubled {
        o.rank_spacing / 2.0
    } else {
        o.rank_spacing
    };
    let mut y_of = Vec::with_capacity(nlayers);
    let mut cursor = 0.0;
    let mut prev_h = 0.0;
    for (r, layer) in layers.iter().enumerate() {
        let h = layer.iter().map(|&v| height[v]).fold(0.0, f64::max);
        cursor += if r == 0 {
            h / 2.0
        } else {
            prev_h / 2.0 + gap + h / 2.0
        };
        y_of.push(cursor);
        prev_h = h;
    }
    let bottom = cursor + prev_h / 2.0;
    let min_x = (0..total)
        .map(|v| x[v] - width[v] / 2.0)
        .fold(f64::INFINITY, f64::min);
    let max_x = (0..total)
        .map(|v| x[v] + width[v] / 2.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let at = |v: usize| Point::new(x[v] - min_x, y_of[rank[v] as usize]);
    let chains = dummies
        .iter()
        .zip(&rev)
        .map(|((ids, label_at), &r)| {
            let mut points: Vec<Point> = ids.iter().map(|&d| at(d)).collect();
            let label = label_at.map(|k| points[k]);
            if r {
                points.reverse();
            }
            Chain { points, label }
        })
        .collect();
    CompResult {
        centers: (0..n).map(at).collect(),
        extent: Size::new((max_x - min_x).max(0.0), bottom.max(0.0)),
        chains,
    }
}

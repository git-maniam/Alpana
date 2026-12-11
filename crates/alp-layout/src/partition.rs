//! Partitioned (lane) layout.
//!
//! The ranks come from the plain layered layout, so they are shared by all
//! partitions. The cross axis is then rebuilt: every partition gets a band
//! as wide as its widest rank slice plus padding, bands are stacked in
//! partition-id order, and the nodes of a partition are ordered inside their
//! slices by barycentre sweeps over the whole graph. Clusters are ignored:
//! the lanes are the grouping.

mod route;

use std::collections::{BTreeSet, HashMap, HashSet};

use kurbo::{Rect, Vec2};

use crate::{layered, Direction, Graph, Layout, Options, Partitioned};
use route::{route_all, RankInfo};

/// Flow-axis overlap below this does not join two nodes into one rank.
const RANK_EPS: f64 = 1e-6;
/// Number of barycentre sweeps.
const SWEEPS: usize = 4;

/// One partition's nodes within one rank, in cross-axis order.
struct Slice {
    lane: usize,
    nodes: Vec<u64>,
}

/// See [`crate::layered_partitioned`].
pub(crate) fn layout(g: &Graph, partition: &HashMap<u64, u32>, o: &Options) -> Partitioned {
    let mut flat = g.clone();
    flat.clusters.clear();
    for n in &mut flat.nodes {
        n.cluster = None;
    }
    let base = layered(&flat, o);
    let horizontal = matches!(g.direction, Direction::LR | Direction::RL);
    let mut seen = HashSet::new();
    let order: Vec<u64> = g
        .nodes
        .iter()
        .filter(|n| base.rects.contains_key(&n.id) && seen.insert(n.id))
        .map(|n| n.id)
        .collect();
    if order.is_empty() {
        return Partitioned::default();
    }
    let cross = |r: Rect| {
        if horizontal {
            (r.y0, r.y1)
        } else {
            (r.x0, r.x1)
        }
    };
    let flow = |r: Rect| {
        if horizontal {
            (r.x0, r.x1)
        } else {
            (r.y0, r.y1)
        }
    };
    let lane_ids: Vec<u32> = order
        .iter()
        .map(|id| partition.get(id).copied().unwrap_or(0))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let lane_of: HashMap<u64, usize> = order
        .iter()
        .map(|id| {
            let p = partition.get(id).copied().unwrap_or(0);
            (*id, lane_ids.binary_search(&p).unwrap_or(0))
        })
        .collect();
    let (rank_of, rank_flow) = ranks(&order, &base.rects, flow);
    let size = |id: u64| {
        let (a, b) = cross(base.rects[&id]);
        b - a
    };
    // Slices in (rank, lane) order, nodes sorted by their layered position.
    let mut slices: Vec<Vec<Slice>> = (0..rank_flow.len()).map(|_| Vec::new()).collect();
    let mut by_cell: HashMap<(usize, usize), Vec<u64>> = HashMap::new();
    for &id in &order {
        by_cell
            .entry((rank_of[&id], lane_of[&id]))
            .or_default()
            .push(id);
    }
    for ((rank, lane), mut nodes) in by_cell {
        nodes.sort_by(|a, b| {
            let (ca, cb) = (cross(base.rects[a]), cross(base.rects[b]));
            (ca.0 + ca.1).total_cmp(&(cb.0 + cb.1))
        });
        slices[rank].push(Slice { lane, nodes });
    }
    for rank in &mut slices {
        rank.sort_by_key(|s| s.lane);
    }
    let pad = o.node_spacing / 2.0;
    let slice_width = |s: &Slice| {
        s.nodes.iter().map(|&n| size(n)).sum::<f64>() + o.node_spacing * (s.nodes.len() - 1) as f64
    };
    let mut width = vec![0.0f64; lane_ids.len()];
    for s in slices.iter().flatten() {
        width[s.lane] = width[s.lane].max(slice_width(s) + 2.0 * pad);
    }
    let origin = order
        .iter()
        .map(|id| cross(base.rects[id]).0)
        .fold(f64::INFINITY, f64::min)
        - pad;
    let mut offset = Vec::with_capacity(width.len());
    let mut acc = origin;
    for w in &width {
        offset.push(acc);
        acc += w;
    }
    let mut pos: HashMap<u64, f64> = HashMap::new();
    let mut nbrs: HashMap<u64, Vec<u64>> = HashMap::new();
    for e in &g.edges {
        if e.from != e.to && lane_of.contains_key(&e.from) && lane_of.contains_key(&e.to) {
            nbrs.entry(e.from).or_default().push(e.to);
            nbrs.entry(e.to).or_default().push(e.from);
        }
    }
    let place = |s: &Slice, want: f64, pos: &mut HashMap<u64, f64>| {
        let total = slice_width(s);
        let (lo, hi) = (offset[s.lane] + pad, offset[s.lane] + width[s.lane] - pad);
        let start = (want - total / 2.0).clamp(lo, (hi - total).max(lo));
        let mut x = start;
        for &n in &s.nodes {
            pos.insert(n, x + size(n) / 2.0);
            x += size(n) + o.node_spacing;
        }
    };
    for rank in &slices {
        for s in rank {
            place(s, offset[s.lane] + width[s.lane] / 2.0, &mut pos);
        }
    }
    for sweep in 0..SWEEPS {
        let down = sweep % 2 == 0;
        let ranks: Vec<usize> = if down {
            (0..slices.len()).collect()
        } else {
            (0..slices.len()).rev().collect()
        };
        for r in ranks {
            for s in &mut slices[r] {
                let key = |id: u64, pos: &HashMap<u64, f64>| {
                    let v: Vec<f64> = nbrs
                        .get(&id)
                        .into_iter()
                        .flatten()
                        .filter(|n| (rank_of[*n] < r) == down && rank_of[*n] != r)
                        .map(|n| pos[n])
                        .collect();
                    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
                };
                let keys: Vec<(u64, f64)> = s
                    .nodes
                    .iter()
                    .map(|&n| (n, key(n, &pos).unwrap_or(pos[&n])))
                    .collect();
                let mut sorted = keys.clone();
                sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
                s.nodes = sorted.iter().map(|k| k.0).collect();
                let want = keys.iter().map(|k| k.1).sum::<f64>() / keys.len() as f64;
                place(s, want, &mut pos);
            }
        }
    }
    let mut rects = HashMap::new();
    for &id in &order {
        let r = base.rects[&id];
        let c = pos[&id] - (cross(r).0 + cross(r).1) / 2.0;
        rects.insert(
            id,
            r + if horizontal {
                Vec2::new(0.0, c)
            } else {
                Vec2::new(c, 0.0)
            },
        );
    }
    let fl = (
        order
            .iter()
            .map(|id| flow(rects[id]).0)
            .fold(f64::INFINITY, f64::min)
            - pad,
        order
            .iter()
            .map(|id| flow(rects[id]).1)
            .fold(f64::NEG_INFINITY, f64::max)
            + pad,
    );
    let mut bands = HashMap::new();
    for (k, &lane) in lane_ids.iter().enumerate() {
        let (c0, c1) = (offset[k], offset[k] + width[k]);
        bands.insert(
            lane,
            if horizontal {
                Rect::new(fl.0, c0, fl.1, c1)
            } else {
                Rect::new(c0, fl.0, c1, fl.1)
            },
        );
    }
    let info = RankInfo {
        rank_of,
        spans: rank_flow,
        horizontal,
    };
    let (routes, label_pos) = route_all(&flat, &rects, &info, o);
    let layout = Layout {
        rects,
        clusters: HashMap::new(),
        routes,
        label_pos,
    };
    Partitioned { layout, bands }
}

/// Groups nodes into ranks: nodes whose flow-axis extents overlap share a
/// rank (different ranks are separated by the rank spacing, whatever the
/// alignment inside a rank). Returns the rank of every node and the flow
/// extent of every rank.
fn ranks(
    order: &[u64],
    rects: &HashMap<u64, Rect>,
    extent: impl Fn(Rect) -> (f64, f64),
) -> (HashMap<u64, usize>, Vec<(f64, f64)>) {
    let mut sorted: Vec<((f64, f64), u64)> =
        order.iter().map(|&id| (extent(rects[&id]), id)).collect();
    sorted.sort_by(|a, b| a.0 .0.total_cmp(&b.0 .0).then(a.1.cmp(&b.1)));
    let mut rank_of = HashMap::new();
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for ((lo, hi), id) in sorted {
        match spans.last_mut() {
            Some(s) if lo < s.1 - RANK_EPS => s.1 = s.1.max(hi),
            _ => spans.push((lo, hi)),
        }
        rank_of.insert(id, spans.len() - 1);
    }
    (rank_of, spans)
}

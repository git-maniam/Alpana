//! Hierarchical layout: every cluster is laid out as its own flat layout and
//! then enters its parent as a single item (so clusters can never overlap
//! and always contain exactly their members).

use std::collections::HashMap;

use kurbo::{Point, Rect, Size, Vec2};

use crate::flat::{layout_flat, FEdge, FlatResult};
use crate::prep::{clean, Prepared};
use crate::route::{route_all, Waypoints, LOOP_REACH};
use crate::{Direction, Graph, Layout, Options};

/// An item of one level: a node or a nested cluster (indices into `Prepared`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Item {
    Node(usize),
    Cluster(usize),
}

/// One laid-out level (a cluster, or the root when `cluster` is `None`).
struct Level {
    cluster: Option<usize>,
    items: Vec<Item>,
    res: FlatResult,
    /// Offset of the flat layout inside the cluster rectangle.
    inner: Vec2,
    /// Real edge index per flat edge.
    edge_ids: Vec<usize>,
    /// Whether both ends of each flat edge are plain nodes of this level.
    local: Vec<bool>,
    /// Flow direction of this level.
    dir: Direction,
}

/// Extra width reserved to the right of a node that has a self loop.
fn loop_room(p: &Prepared, node: usize) -> f64 {
    if p.has_loop[node] {
        LOOP_REACH + 10.0
    } else {
        0.0
    }
}

/// Lifts every real edge to the level of the deepest cluster containing both
/// endpoints. Returns `(level, lifted from, lifted to, edge index)`.
fn lift_edges(p: &Prepared) -> Vec<(Option<usize>, Item, Item, usize)> {
    let mut out = Vec::new();
    for (i, e) in p.edges.iter().enumerate() {
        let Some((a, b)) = *e else { continue };
        if a == b {
            continue;
        }
        let (mut ca, mut cb) = (p.node_chain(a), p.node_chain(b));
        ca.reverse();
        cb.reverse();
        let k = ca.iter().zip(&cb).take_while(|(x, y)| x == y).count();
        let level = if k > 0 { Some(ca[k - 1]) } else { None };
        let lift =
            |chain: &[usize], n: usize| chain.get(k).map_or(Item::Node(n), |&c| Item::Cluster(c));
        out.push((level, lift(&ca, a), lift(&cb, b), i));
    }
    out
}

fn effective_direction(g: &Graph, p: &Prepared, c: Option<usize>) -> Direction {
    let mut cur = c;
    while let Some(i) = cur {
        if let Some(d) = g.clusters[p.cluster_src[i]].direction {
            return d;
        }
        cur = p.cluster_parent[i];
    }
    g.direction
}

/// Lays out the whole graph and routes its edges.
pub(crate) fn layout_hierarchy(g: &Graph, p: &Prepared, o: &Options) -> Layout {
    let nc = p.cluster_ids.len();
    let mut members: Vec<Vec<Item>> = vec![Vec::new(); nc + 1];
    let slot = |c: Option<usize>| c.unwrap_or(nc);
    for (i, id) in p.node_ids.iter().enumerate() {
        if id.is_some() {
            members[slot(p.node_cluster[i])].push(Item::Node(i));
        }
    }
    for c in 0..nc {
        members[slot(p.cluster_parent[c])].push(Item::Cluster(c));
    }
    let mut edges_of: HashMap<usize, Vec<(Item, Item, usize)>> = HashMap::new();
    for (lvl, a, b, i) in lift_edges(p) {
        edges_of.entry(slot(lvl)).or_default().push((a, b, i));
    }
    let mut order: Vec<usize> = (0..nc).collect();
    order.sort_by_key(|&c| (std::cmp::Reverse(p.cluster_depth[c]), c));
    order.push(nc);
    let mut box_size: HashMap<usize, Size> = HashMap::new();
    let mut levels: Vec<Level> = Vec::new();
    for s in order {
        let cluster = (s < nc).then_some(s);
        let items = std::mem::take(&mut members[s]);
        let index: HashMap<Item, usize> =
            items.iter().enumerate().map(|(k, &it)| (it, k)).collect();
        let sizes: Vec<Size> = items
            .iter()
            .map(|it| match *it {
                Item::Node(n) => Size::new(p.sizes[n].width + loop_room(p, n), p.sizes[n].height),
                Item::Cluster(c) => box_size.get(&c).copied().unwrap_or_default(),
            })
            .collect();
        let mut fedges = Vec::new();
        let mut edge_ids = Vec::new();
        let mut local = Vec::new();
        for &(a, b, i) in edges_of.get(&s).map_or(&[][..], |v| v.as_slice()) {
            if let (Some(&u), Some(&v)) = (index.get(&a), index.get(&b)) {
                fedges.push(FEdge {
                    from: u,
                    to: v,
                    min_len: p.min_len[i],
                    label: g.edges[i].label.map(clean),
                });
                edge_ids.push(i);
                local.push(matches!((a, b), (Item::Node(_), Item::Node(_))));
            }
        }
        let dir = effective_direction(g, p, cluster);
        let res = layout_flat(&sizes, &fedges, dir, o);
        let mut inner = Vec2::ZERO;
        if let Some(c) = cluster {
            let title = clean(g.clusters[p.cluster_src[c]].title);
            let pad = o.cluster_padding.max(0.0);
            let w = (res.extent.width + 2.0 * pad).max(title.width + 2.0 * pad);
            let h = res.extent.height + 2.0 * pad + title.height;
            inner = Vec2::new((w - res.extent.width) / 2.0, pad + title.height);
            box_size.insert(c, Size::new(w, h));
        }
        levels.push(Level {
            cluster,
            items,
            res,
            inner,
            edge_ids,
            local,
            dir,
        });
    }
    // Top-down: the root level was pushed last.
    let mut origin: HashMap<Option<usize>, Point> = HashMap::new();
    origin.insert(None, Point::ZERO);
    let mut out = Layout::default();
    let mut way: HashMap<usize, Waypoints> = HashMap::new();
    for lv in levels.iter().rev() {
        let base = origin.get(&lv.cluster).copied().unwrap_or(Point::ZERO);
        for (k, it) in lv.items.iter().enumerate() {
            let c = base + lv.res.centers[k].to_vec2();
            match *it {
                Item::Node(n) => {
                    let s = p.sizes[n];
                    let x0 = c.x - (s.width + loop_room(p, n)) / 2.0;
                    let r = Rect::new(x0, c.y - s.height / 2.0, x0 + s.width, c.y + s.height / 2.0);
                    if let Some(id) = p.node_ids[n] {
                        out.rects.insert(id, r);
                    }
                }
                Item::Cluster(ci) => {
                    let r =
                        Rect::from_center_size(c, box_size.get(&ci).copied().unwrap_or_default());
                    out.clusters.insert(p.cluster_ids[ci], r);
                    origin.insert(Some(ci), r.origin() + levels_inner(&levels, ci));
                }
            }
        }
        for (k, &i) in lv.edge_ids.iter().enumerate() {
            let ch = &lv.res.chains[k];
            way.insert(
                i,
                Waypoints {
                    points: ch.points.iter().map(|&q| q + base.to_vec2()).collect(),
                    label: ch.label.map(|q| q + base.to_vec2()),
                    dir: lv.dir,
                    local: lv.local[k],
                },
            );
        }
    }
    let (routes, labels) = route_all(g, &out.rects, &out.clusters, &way, o);
    out.routes = routes;
    out.label_pos = labels;
    out
}

fn levels_inner(levels: &[Level], c: usize) -> Vec2 {
    levels
        .iter()
        .find(|l| l.cluster == Some(c))
        .map_or(Vec2::ZERO, |l| l.inner)
}

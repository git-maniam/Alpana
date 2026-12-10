//! Sanitised, index-based view of a [`Graph`].

use std::collections::hash_map::Entry;
use std::collections::HashMap;

use kurbo::Size;

use crate::{Graph, Options};

/// Largest `min_len` honoured; bigger values would explode the dummy chains.
pub(crate) const MAX_MIN_LEN: u32 = 40;

/// Index-based copy of the graph with bad input repaired.
pub(crate) struct Prepared {
    /// Node id per index; duplicates are `None`.
    pub node_ids: Vec<Option<u64>>,
    /// Finite, non-negative node sizes.
    pub sizes: Vec<Size>,
    /// Innermost cluster index per node.
    pub node_cluster: Vec<Option<usize>>,
    /// Cluster id per cluster index (duplicates dropped, so ids are unique).
    pub cluster_ids: Vec<u32>,
    /// Index into `Graph::clusters` per cluster index.
    pub cluster_src: Vec<usize>,
    /// Parent cluster index per cluster index, acyclic.
    pub cluster_parent: Vec<Option<usize>>,
    /// Nesting depth per cluster index (roots have depth 0).
    pub cluster_depth: Vec<usize>,
    /// Edge endpoints as node indices, `None` if an endpoint is missing.
    pub edges: Vec<Option<(usize, usize)>>,
    /// Edge `min_len`, clamped to `1..=MAX_MIN_LEN`.
    pub min_len: Vec<u32>,
    /// Whether the node has a self loop.
    pub has_loop: Vec<bool>,
}

pub(crate) fn clean(s: Size) -> Size {
    let f = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
    Size::new(f(s.width), f(s.height))
}

impl Prepared {
    /// Builds the sanitised view.
    pub(crate) fn new(g: &Graph, _o: &Options) -> Self {
        let mut node_index = HashMap::new();
        let mut node_ids = Vec::with_capacity(g.nodes.len());
        for (i, n) in g.nodes.iter().enumerate() {
            if let Entry::Vacant(e) = node_index.entry(n.id) {
                e.insert(i);
                node_ids.push(Some(n.id));
            } else {
                node_ids.push(None);
            }
        }
        let mut cmap: HashMap<u32, usize> = HashMap::new();
        let mut cluster_ids = Vec::new();
        let mut cluster_src = Vec::new();
        for (i, c) in g.clusters.iter().enumerate() {
            if let Entry::Vacant(e) = cmap.entry(c.id) {
                e.insert(cluster_ids.len());
                cluster_ids.push(c.id);
                cluster_src.push(i);
            }
        }
        let mut cluster_parent: Vec<Option<usize>> = cluster_src
            .iter()
            .map(|&i| g.clusters[i].parent.and_then(|p| cmap.get(&p).copied()))
            .collect();
        let nc = cluster_ids.len();
        for c in 0..nc {
            let (mut cur, mut steps) = (c, 0usize);
            while let Some(p) = cluster_parent[cur] {
                cur = p;
                steps += 1;
                if steps > nc {
                    cluster_parent[c] = None;
                    break;
                }
            }
        }
        let cluster_depth = (0..nc)
            .map(|c| {
                let (mut cur, mut d) = (c, 0);
                while let Some(p) = cluster_parent[cur] {
                    cur = p;
                    d += 1;
                }
                d
            })
            .collect();
        let node_cluster = g
            .nodes
            .iter()
            .map(|n| n.cluster.and_then(|c| cmap.get(&c).copied()))
            .collect();
        let mut has_loop = vec![false; g.nodes.len()];
        let edges = g
            .edges
            .iter()
            .map(|e| {
                let a = *node_index.get(&e.from)?;
                let b = *node_index.get(&e.to)?;
                if a == b {
                    has_loop[a] = true;
                }
                Some((a, b))
            })
            .collect();
        Self {
            node_ids,
            sizes: g.nodes.iter().map(|n| clean(n.size)).collect(),
            node_cluster,
            cluster_ids,
            cluster_src,
            cluster_parent,
            cluster_depth,
            edges,
            min_len: g
                .edges
                .iter()
                .map(|e| e.min_len.clamp(1, MAX_MIN_LEN))
                .collect(),
            has_loop,
        }
    }

    /// Cluster ancestry of a node, innermost first.
    pub(crate) fn node_chain(&self, node: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut cur = self.node_cluster[node];
        while let Some(c) = cur {
            chain.push(c);
            cur = self.cluster_parent[c];
        }
        chain
    }
}

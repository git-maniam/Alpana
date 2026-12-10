//! Rank assignment: longest path followed by tightening.

use std::collections::VecDeque;

/// Assigns a rank to every node of an acyclic graph. `edges` are
/// `(from, to, min_len)` with `min_len >= 1`; every edge satisfies
/// `rank[to] - rank[from] >= min_len`. Ranks are normalised to start at 0.
///
/// Longest-path layering first, then a reverse-topological tightening pass:
/// a node with at least as many out-edges as in-edges moves as late as its
/// successors allow, which shortens long edges and pulls sources next to
/// their targets.
pub(crate) fn assign_ranks(n: usize, edges: &[(usize, usize, u32)]) -> Vec<u32> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    let mut outdeg = vec![0usize; n];
    for (e, &(u, v, _)) in edges.iter().enumerate() {
        out[u].push(e);
        indeg[v] += 1;
        outdeg[u] += 1;
    }
    let mut remaining = indeg.clone();
    let mut queue: VecDeque<usize> = (0..n).filter(|&v| remaining[v] == 0).collect();
    let mut topo = Vec::with_capacity(n);
    let mut rank = vec![0u32; n];
    while let Some(u) = queue.pop_front() {
        topo.push(u);
        for &e in &out[u] {
            let (_, v, len) = edges[e];
            rank[v] = rank[v].max(rank[u] + len);
            remaining[v] -= 1;
            if remaining[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    for &u in topo.iter().rev() {
        if outdeg[u] == 0 || outdeg[u] < indeg[u] {
            continue;
        }
        let limit = out[u]
            .iter()
            .map(|&e| rank[edges[e].1] - edges[e].2)
            .min()
            .unwrap_or(rank[u]);
        if limit > rank[u] {
            rank[u] = limit;
        }
    }
    let min = rank.iter().copied().min().unwrap_or(0);
    for r in &mut rank {
        *r -= min;
    }
    rank
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_ranks() {
        let r = assign_ranks(3, &[(0, 1, 1), (1, 2, 1)]);
        assert_eq!(r, vec![0, 1, 2]);
    }

    #[test]
    fn source_pulled_down() {
        // 0 -> 1 -> 2 -> 3 and 4 -> 3: node 4 sits right above 3.
        let r = assign_ranks(5, &[(0, 1, 1), (1, 2, 1), (2, 3, 1), (4, 3, 1)]);
        assert_eq!(r[3], 3);
        assert_eq!(r[4], 2);
    }

    #[test]
    fn honours_min_len() {
        let r = assign_ranks(2, &[(0, 1, 3)]);
        assert_eq!(r, vec![0, 3]);
    }
}

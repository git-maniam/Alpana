//! Crossing reduction: DFS initial order, barycentre sweeps and transpose.

/// Maximum number of barycentre sweeps.
const MAX_SWEEPS: usize = 24;

/// Neighbour lists of a layered graph; every edge joins adjacent ranks.
pub(crate) struct Adj {
    /// Neighbours in the previous layer.
    pub up: Vec<Vec<usize>>,
    /// Neighbours in the next layer.
    pub down: Vec<Vec<usize>>,
}

/// Initial layers from a DFS that follows `down` edges, starting at the
/// lowest-ranked nodes first.
pub(crate) fn initial_layers(rank: &[u32], adj: &Adj, nlayers: usize) -> Vec<Vec<usize>> {
    let n = rank.len();
    let mut starts: Vec<usize> = (0..n).collect();
    starts.sort_by_key(|&v| (rank[v], v));
    let mut seen = vec![false; n];
    let mut layers = vec![Vec::new(); nlayers];
    let mut stack = Vec::new();
    for s in starts {
        if seen[s] {
            continue;
        }
        stack.push(s);
        while let Some(v) = stack.pop() {
            if seen[v] {
                continue;
            }
            seen[v] = true;
            layers[rank[v] as usize].push(v);
            for &w in adj.down[v].iter().rev() {
                if !seen[w] {
                    stack.push(w);
                }
            }
        }
    }
    layers
}

fn positions(layers: &[Vec<usize>], n: usize) -> Vec<usize> {
    let mut pos = vec![0; n];
    for l in layers {
        for (i, &v) in l.iter().enumerate() {
            pos[v] = i;
        }
    }
    pos
}

/// Crossings between layer `l` and `l + 1`.
fn bilayer_crossings(layers: &[Vec<usize>], adj: &Adj, pos: &[usize], l: usize) -> usize {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for &u in &layers[l] {
        for &w in &adj.down[u] {
            pairs.push((pos[u], pos[w]));
        }
    }
    pairs.sort_unstable();
    let mut tree = vec![0usize; layers[l + 1].len() + 1];
    let mut count = 0;
    for (seen, &(_, b)) in pairs.iter().enumerate() {
        // Edges already inserted with a larger bottom position cross this one.
        let mut le = 0;
        let mut i = b + 1;
        while i > 0 {
            le += tree[i];
            i -= i.isolate_lowest_one();
        }
        count += seen - le;
        let mut i = b + 1;
        while i < tree.len() {
            tree[i] += 1;
            i += i.isolate_lowest_one();
        }
    }
    count
}

/// Total number of edge crossings of an ordering.
pub(crate) fn total_crossings(layers: &[Vec<usize>], adj: &Adj, n: usize) -> usize {
    let pos = positions(layers, n);
    (0..layers.len().saturating_sub(1))
        .map(|l| bilayer_crossings(layers, adj, &pos, l))
        .sum()
}

fn cross_pair(adj: &Adj, pos: &[usize], u: usize, v: usize) -> usize {
    let mut c = 0;
    for (nu, nv) in [(&adj.up[u], &adj.up[v]), (&adj.down[u], &adj.down[v])] {
        for &a in nu {
            for &b in nv {
                if pos[a] > pos[b] {
                    c += 1;
                }
            }
        }
    }
    c
}

fn transpose(layers: &mut [Vec<usize>], adj: &Adj, pos: &mut [usize]) {
    for _ in 0..4 {
        let mut improved = false;
        for l in layers.iter_mut() {
            for i in 0..l.len().saturating_sub(1) {
                let (u, v) = (l[i], l[i + 1]);
                if cross_pair(adj, pos, u, v) > cross_pair(adj, pos, v, u) {
                    l.swap(i, i + 1);
                    pos[u] = i + 1;
                    pos[v] = i;
                    improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
}

/// Reorders `layers` in place to reduce crossings, keeping the best ordering
/// seen. Clusters never need contiguity here: they are laid out as nested
/// layouts and enter their parent as single items.
pub(crate) fn reduce_crossings(layers: &mut Vec<Vec<usize>>, adj: &Adj, n: usize) {
    let mut best = layers.clone();
    let mut best_cross = total_crossings(layers, adj, n);
    let mut stale = 0;
    for sweep in 0..MAX_SWEEPS {
        if best_cross == 0 || stale >= 4 {
            break;
        }
        let mut pos = positions(layers, n);
        let down = sweep % 2 == 0;
        let order: Vec<usize> = if down {
            (1..layers.len()).collect()
        } else {
            (0..layers.len().saturating_sub(1)).rev().collect()
        };
        for l in order {
            let nbrs = if down { &adj.up } else { &adj.down };
            let mut keyed: Vec<(f64, usize, usize)> = layers[l]
                .iter()
                .map(|&v| {
                    let k = if nbrs[v].is_empty() {
                        pos[v] as f64
                    } else {
                        nbrs[v].iter().map(|&w| pos[w] as f64).sum::<f64>() / nbrs[v].len() as f64
                    };
                    (k, pos[v], v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (i, &(_, _, v)) in keyed.iter().enumerate() {
                layers[l][i] = v;
                pos[v] = i;
            }
        }
        transpose(layers, adj, &mut pos);
        let c = total_crossings(layers, adj, n);
        if c < best_cross {
            best_cross = c;
            best.clone_from(layers);
            stale = 0;
        } else {
            stale += 1;
        }
    }
    *layers = best;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_simple_crossing() {
        // Layer 0: [0, 1]; layer 1: [2, 3]; edges 0-3 and 1-2 cross.
        let adj = Adj {
            up: vec![vec![], vec![], vec![1], vec![0]],
            down: vec![vec![3], vec![2], vec![], vec![]],
        };
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        assert_eq!(total_crossings(&layers, &adj, 4), 1);
        reduce_crossings(&mut layers, &adj, 4);
        assert_eq!(total_crossings(&layers, &adj, 4), 0);
    }
}

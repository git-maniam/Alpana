//! Cycle breaking: depth-first search that marks back edges for reversal.

/// Returns, for each edge `(from, to)`, whether it must be reversed so the
/// graph becomes acyclic. Iterative DFS (no recursion), nodes are visited in
/// index order and edges in input order, so the result is deterministic.
pub(crate) fn reversed_edges(n: usize, edges: &[(usize, usize)]) -> Vec<bool> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (e, &(u, _)) in edges.iter().enumerate() {
        if u < n {
            adj[u].push(e);
        }
    }
    // 0 = white, 1 = grey (on the stack), 2 = black.
    let mut color = vec![0u8; n];
    let mut reversed = vec![false; edges.len()];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for start in 0..n {
        if color[start] != 0 {
            continue;
        }
        color[start] = 1;
        stack.push((start, 0));
        while let Some(top) = stack.last_mut() {
            let (u, k) = *top;
            if k >= adj[u].len() {
                color[u] = 2;
                stack.pop();
                continue;
            }
            top.1 += 1;
            let e = adj[u][k];
            let v = edges[e].1;
            if v >= n {
                continue;
            }
            match color[v] {
                0 => {
                    color[v] = 1;
                    stack.push((v, 0));
                }
                1 => reversed[e] = true,
                _ => {}
            }
        }
    }
    reversed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_simple_cycle() {
        let r = reversed_edges(3, &[(0, 1), (1, 2), (2, 0)]);
        assert_eq!(r, vec![false, false, true]);
    }

    #[test]
    fn dag_untouched() {
        let r = reversed_edges(3, &[(0, 1), (0, 2), (1, 2)]);
        assert!(r.iter().all(|&b| !b));
    }
}

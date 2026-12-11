//! Horizontal coordinate assignment.
//!
//! Iterative barycentre placement with an exact separation projection: each
//! sweep asks every node for the mean x of its neighbours in the previous
//! (or next) layer, then solves the weighted least-squares problem "stay as
//! close as possible to the request while keeping the minimum separation"
//! with the pool-adjacent-violators algorithm. Dummy nodes get a high weight
//! so long edges stay straight in the one-directional sweeps. A final phase
//! uses both neighbour layers with equal weights: unequal weights would make
//! the coupled layers drift sideways forever. Fully deterministic.

use crate::order::Adj;

/// Weight of a dummy node's request.
const DUMMY_WEIGHT: f64 = 4.0;
/// Weight of a node that has no neighbour in the sweep direction.
const IDLE_WEIGHT: f64 = 0.01;
/// Maximum number of sweep rounds per phase.
const ROUNDS: usize = 80;
/// Largest movement below which the sweeps stop.
const EPSILON: f64 = 1e-4;

/// Inputs of the coordinate assignment.
pub(crate) struct CoordInput<'a> {
    /// Nodes per layer, left to right.
    pub layers: &'a [Vec<usize>],
    /// Neighbour lists.
    pub adj: &'a Adj,
    /// Width of every node.
    pub width: &'a [f64],
    /// Whether a node is a dummy.
    pub dummy: &'a [bool],
    /// Gap between real nodes.
    pub spacing: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Sweep {
    Down,
    Up,
    Both,
}

fn separation(i: &CoordInput<'_>, u: usize, v: usize) -> f64 {
    let gap = if i.dummy[u] || i.dummy[v] {
        i.spacing * 0.5
    } else {
        i.spacing
    };
    (i.width[u] + i.width[v]) / 2.0 + gap
}

/// Weighted isotonic regression of `t` (pool adjacent violators).
pub(crate) fn isotonic(t: &[f64], w: &[f64]) -> Vec<f64> {
    // Each block: (weighted sum, weight, count).
    let mut blocks: Vec<(f64, f64, usize)> = Vec::with_capacity(t.len());
    for (&ti, &wi) in t.iter().zip(w) {
        blocks.push((ti * wi, wi, 1));
        while blocks.len() > 1 {
            let (s2, w2, c2) = blocks[blocks.len() - 1];
            let (s1, w1, c1) = blocks[blocks.len() - 2];
            if s1 / w1 <= s2 / w2 {
                break;
            }
            blocks.truncate(blocks.len() - 2);
            blocks.push((s1 + s2, w1 + w2, c1 + c2));
        }
    }
    let mut out = Vec::with_capacity(t.len());
    for (s, w, c) in blocks {
        out.extend(std::iter::repeat_n(s / w, c));
    }
    out
}

fn place_layer(i: &CoordInput<'_>, x: &mut [f64], l: usize, mode: Sweep) {
    let layer = &i.layers[l];
    if layer.is_empty() {
        return;
    }
    let mut off = vec![0.0; layer.len()];
    for k in 1..layer.len() {
        off[k] = off[k - 1] + separation(i, layer[k - 1], layer[k]);
    }
    let mut target = Vec::with_capacity(layer.len());
    let mut weight = Vec::with_capacity(layer.len());
    for (k, &v) in layer.iter().enumerate() {
        let mut sum = 0.0;
        let mut cnt = 0usize;
        if mode != Sweep::Up {
            sum += i.adj.up[v].iter().map(|&w| x[w]).sum::<f64>();
            cnt += i.adj.up[v].len();
        }
        if mode != Sweep::Down {
            sum += i.adj.down[v].iter().map(|&w| x[w]).sum::<f64>();
            cnt += i.adj.down[v].len();
        }
        let (want, wt) = if cnt == 0 {
            (x[v], IDLE_WEIGHT)
        } else if i.dummy[v] && mode != Sweep::Both {
            (sum / cnt as f64, DUMMY_WEIGHT)
        } else {
            (sum / cnt as f64, 1.0)
        };
        target.push(want - off[k]);
        weight.push(wt);
    }
    let solved = isotonic(&target, &weight);
    for (k, &v) in layer.iter().enumerate() {
        x[v] = solved[k] + off[k];
    }
}

/// Largest movement between two states, ignoring a common translation (the
/// objective is translation invariant, so the sweeps may drift sideways).
fn moved(a: &[f64], b: &[f64]) -> f64 {
    let shift = a.iter().zip(b).map(|(p, q)| q - p).sum::<f64>() / a.len().max(1) as f64;
    a.iter()
        .zip(b)
        .map(|(p, q)| (q - p - shift).abs())
        .fold(0.0, f64::max)
}

/// Returns the x coordinate (centre) of every node.
pub(crate) fn assign_x(i: &CoordInput<'_>) -> Vec<f64> {
    let n = i.width.len();
    let mut x = vec![0.0; n];
    for layer in i.layers {
        let mut cur = 0.0;
        for (k, &v) in layer.iter().enumerate() {
            if k > 0 {
                cur += separation(i, layer[k - 1], v);
            }
            x[v] = cur;
        }
        let mid = cur / 2.0;
        for &v in layer {
            x[v] -= mid;
        }
    }
    let nl = i.layers.len();
    for _ in 0..ROUNDS {
        let before = x.clone();
        for l in 1..nl {
            place_layer(i, &mut x, l, Sweep::Down);
        }
        for l in (0..nl.saturating_sub(1)).rev() {
            place_layer(i, &mut x, l, Sweep::Up);
        }
        if moved(&before, &x) < EPSILON {
            break;
        }
    }
    for _ in 0..ROUNDS {
        let before = x.clone();
        for l in 0..nl {
            place_layer(i, &mut x, l, Sweep::Both);
        }
        for l in (0..nl).rev() {
            place_layer(i, &mut x, l, Sweep::Both);
        }
        if moved(&before, &x) < EPSILON {
            break;
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isotonic_pools() {
        let r = isotonic(&[3.0, 1.0], &[1.0, 1.0]);
        assert_eq!(r, vec![2.0, 2.0]);
    }

    #[test]
    fn child_centred_below_parent() {
        let adj = Adj {
            up: vec![vec![], vec![0]],
            down: vec![vec![1], vec![]],
        };
        let layers = vec![vec![0], vec![1]];
        let i = CoordInput {
            layers: &layers,
            adj: &adj,
            width: &[10.0, 10.0],
            dummy: &[false, false],
            spacing: 20.0,
        };
        let x = assign_x(&i);
        assert!((x[0] - x[1]).abs() < 1e-9);
    }
}

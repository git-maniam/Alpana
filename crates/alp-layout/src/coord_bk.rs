//! Brandes-Koepf horizontal coordinate assignment.
//!
//! Four layouts (up/down x left/right alignment) are computed from the same
//! type-1 conflict marks; each aligns nodes with a median neighbour into
//! blocks and compacts the blocks. The result is the mean of the two median
//! values of the four layouts, aligned to the narrowest one. A final
//! projection restores the minimum separation, which the balancing alone
//! does not guarantee. Long edges (dummy chains) come out straight.

use std::collections::HashSet;

use crate::coord::{isotonic, CoordInput};

fn separation(i: &CoordInput<'_>, u: usize, v: usize) -> f64 {
    let gap = if i.dummy[u] || i.dummy[v] {
        i.spacing * 0.5
    } else {
        i.spacing
    };
    (i.width[u] + i.width[v]) / 2.0 + gap
}

/// Orientation of one of the four layouts.
#[derive(Clone, Copy)]
struct Orient {
    /// Sweep the layers bottom-up (align with lower neighbours).
    up: bool,
    /// Mirror each layer (right alignment).
    right: bool,
}

/// Unordered pairs of adjacent-layer nodes whose segment is a type-1 conflict.
type Conflicts = HashSet<(usize, usize)>;

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// Marks type-1 conflicts: non-inner segments crossing inner segments.
fn mark_conflicts(layers: &[Vec<usize>], up: &[Vec<usize>], dummy: &[bool]) -> Conflicts {
    let mut marks = Conflicts::new();
    let mut pos = vec![0usize; dummy.len()];
    for l in layers {
        for (k, &v) in l.iter().enumerate() {
            pos[v] = k;
        }
    }
    for i in 1..layers.len() {
        let (upper, lower) = (&layers[i - 1], &layers[i]);
        if upper.is_empty() || lower.is_empty() {
            continue;
        }
        let (mut k0, mut l) = (0usize, 0usize);
        for l1 in 0..lower.len() {
            let v = lower[l1];
            let inner = if dummy[v] {
                up[v].iter().copied().find(|&u| dummy[u])
            } else {
                None
            };
            if l1 + 1 == lower.len() || inner.is_some() {
                let k1 = inner.map_or(upper.len() - 1, |u| pos[u]);
                while l <= l1 {
                    let vl = lower[l];
                    for &u in &up[vl] {
                        let k = pos[u];
                        if k < k0 || k > k1 {
                            marks.insert(key(u, vl));
                        }
                    }
                    l += 1;
                }
                k0 = k1;
            }
        }
    }
    marks
}

/// One of the four layouts, in the original frame.
fn one_layout(i: &CoordInput<'_>, o: Orient, marks: &Conflicts) -> Vec<f64> {
    let n = i.width.len();
    let mut lay: Vec<Vec<usize>> = i.layers.to_vec();
    if o.up {
        lay.reverse();
    }
    if o.right {
        for l in &mut lay {
            l.reverse();
        }
    }
    let mut pos = vec![0usize; n];
    let mut lay_of = vec![0usize; n];
    for (li, l) in lay.iter().enumerate() {
        for (k, &v) in l.iter().enumerate() {
            pos[v] = k;
            lay_of[v] = li;
        }
    }
    let prev = if o.up { &i.adj.down } else { &i.adj.up };
    let (root, al) = align(&lay, prev, &pos, marks);
    let mut x = compact(i, &lay, &pos, &lay_of, &root, &al);
    if o.right {
        for v in &mut x {
            *v = -*v;
        }
    }
    x
}

/// Returns the x coordinate (centre) of every node; same contract as
/// [`crate::coord::assign_x`].
pub(crate) fn assign_x(i: &CoordInput<'_>) -> Vec<f64> {
    let n = i.width.len();
    if n == 0 {
        return Vec::new();
    }
    let marks = mark_conflicts(i.layers, &i.adj.up, i.dummy);
    let mut xs: Vec<Vec<f64>> = Vec::with_capacity(4);
    for (up, right) in [(false, false), (false, true), (true, false), (true, true)] {
        xs.push(one_layout(i, Orient { up, right }, &marks));
    }
    // Only nodes that sit in a layer take part in the width measure.
    let mut member = vec![false; n];
    for l in i.layers {
        for &v in l {
            member[v] = true;
        }
    }
    let span = |x: &[f64]| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in (0..n).filter(|&v| member[v]) {
            lo = lo.min(x[v] - i.width[v] / 2.0);
            hi = hi.max(x[v] + i.width[v] / 2.0);
        }
        (lo, hi)
    };
    let spans: Vec<(f64, f64)> = xs.iter().map(|x| span(x)).collect();
    let narrow = (0..4)
        .min_by(|&a, &b| {
            let (wa, wb) = (spans[a].1 - spans[a].0, spans[b].1 - spans[b].0);
            wa.total_cmp(&wb).then(a.cmp(&b))
        })
        .unwrap_or(0);
    let (nlo, nhi) = spans[narrow];
    for (k, x) in xs.iter_mut().enumerate() {
        // Left layouts (k even) align to the smallest left border, right
        // layouts to the largest right border.
        let d = if k % 2 == 0 {
            nlo - spans[k].0
        } else {
            nhi - spans[k].1
        };
        for v in x.iter_mut() {
            *v += d;
        }
    }
    let mut out = vec![0.0; n];
    for v in 0..n {
        let mut c = [xs[0][v], xs[1][v], xs[2][v], xs[3][v]];
        c.sort_by(f64::total_cmp);
        out[v] = (c[1] + c[2]) / 2.0;
    }
    for layer in i.layers {
        project(i, &mut out, layer);
    }
    out
}

/// Restores the minimum separation inside a layer with the smallest total
/// squared movement (no-op when the layer already complies).
fn project(i: &CoordInput<'_>, x: &mut [f64], layer: &[usize]) {
    if layer.len() < 2 {
        return;
    }
    let mut off = vec![0.0; layer.len()];
    for k in 1..layer.len() {
        off[k] = off[k - 1] + separation(i, layer[k - 1], layer[k]);
    }
    let target: Vec<f64> = layer.iter().zip(&off).map(|(&v, o)| x[v] - o).collect();
    if target.windows(2).all(|w| w[0] <= w[1]) {
        return;
    }
    let solved = isotonic(&target, &vec![1.0; layer.len()]);
    for (k, &v) in layer.iter().enumerate() {
        x[v] = solved[k] + off[k];
    }
}

/// Vertical alignment: `(root, align)` of every node, for layers in sweep
/// order with `prev[v]` the neighbours in the previous layer.
fn align(
    lay: &[Vec<usize>],
    prev: &[Vec<usize>],
    pos: &[usize],
    marks: &Conflicts,
) -> (Vec<usize>, Vec<usize>) {
    let n = pos.len();
    let mut root: Vec<usize> = (0..n).collect();
    let mut align: Vec<usize> = (0..n).collect();
    for layer in lay.iter().skip(1) {
        let mut r: isize = -1;
        for &v in layer {
            let mut ps: Vec<usize> = prev[v].clone();
            ps.sort_by_key(|&u| (pos[u], u));
            let d = ps.len();
            if d == 0 {
                continue;
            }
            let (lo, hi) = ((d - 1) / 2, d / 2);
            for m in [lo, hi] {
                if align[v] != v {
                    break;
                }
                let u = ps[m];
                if !marks.contains(&key(u, v)) && r < pos[u] as isize {
                    align[u] = v;
                    root[v] = root[u];
                    align[v] = root[v];
                    r = pos[u] as isize;
                }
                if lo == hi {
                    break;
                }
            }
        }
    }
    (root, align)
}

/// Horizontal compaction of the blocks; returns the coordinate of every node.
fn compact(
    i: &CoordInput<'_>,
    lay: &[Vec<usize>],
    pos: &[usize],
    lay_of: &[usize],
    root: &[usize],
    align: &[usize],
) -> Vec<f64> {
    let n = pos.len();
    let mut sink: Vec<usize> = (0..n).collect();
    let mut shift = vec![f64::INFINITY; n];
    let mut x = vec![0.0f64; n];
    let (mut done, mut started) = (vec![false; n], vec![false; n]);
    for r in 0..n {
        if root[r] != r || done[r] {
            continue;
        }
        started[r] = true;
        let mut stack: Vec<(usize, usize)> = vec![(r, r)];
        while let Some(&(v, w)) = stack.last() {
            if pos[w] > 0 {
                let p = lay[lay_of[w]][pos[w] - 1];
                let u = root[p];
                if !done[u] && !started[u] {
                    started[u] = true;
                    stack.push((u, u));
                    continue;
                }
                if done[u] {
                    let delta = separation(i, p, w);
                    if sink[v] == v {
                        sink[v] = sink[u];
                    }
                    if sink[v] != sink[u] {
                        let s = sink[u];
                        shift[s] = shift[s].min(x[v] - x[u] - delta);
                    } else {
                        x[v] = x[v].max(x[u] + delta);
                    }
                }
            }
            let nw = align[w];
            let top = stack.len() - 1;
            if nw == v {
                done[v] = true;
                stack.pop();
            } else {
                stack[top].1 = nw;
            }
        }
    }
    (0..n)
        .map(|v| {
            let r = root[v];
            let s = shift[sink[r]];
            x[r] + if s.is_finite() { s } else { 0.0 }
        })
        .collect()
}

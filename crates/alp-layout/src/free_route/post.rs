//! Post passes: spread ports along shared sides and nudge parallel segments.

use std::collections::BTreeMap;

use kurbo::{Point, Rect};

use super::geom::{dir_of, ends_ok, is_axis_aligned, EPS};

/// Gap between nudged parallel segments.
const TRACK_STEP: f64 = 8.0;

/// Sort key, edge index and whether the member is the edge's start.
type Member = (f64, usize, bool);

/// Counts obstacle hits of the path of edge `i`.
pub(super) type HitFn<'a> = &'a dyn Fn(usize, &[Point]) -> usize;

fn axis_of(d: usize, p: Point) -> f64 {
    if d.is_multiple_of(2) {
        p.y
    } else {
        p.x
    }
}

fn set_axis(d: usize, p: &mut Point, v: f64) {
    if d.is_multiple_of(2) {
        p.y = v;
    } else {
        p.x = v;
    }
}

fn side_extent(r: Rect, d: usize) -> (f64, f64) {
    if d.is_multiple_of(2) {
        (r.y0, r.y1)
    } else {
        (r.x0, r.x1)
    }
}

/// Gives edges that leave or enter the same side of a rectangle separate
/// ports, ordered like their far ends to limit crossings.
pub(super) fn spread_ports(
    routes: &mut [Vec<Point>],
    ids: &[(u64, u64)],
    ends: &[Option<(Rect, Rect)>],
    hits: HitFn,
) {
    // (rect id, side) -> (sort key, edge index, is start)
    let mut groups: BTreeMap<(u64, usize), Vec<Member>> = BTreeMap::new();
    let mut sides: Vec<Option<(usize, usize)>> = vec![None; routes.len()];
    for (i, r) in routes.iter().enumerate() {
        let n = r.len();
        if n < 3 || ids[i].0 == ids[i].1 || ends[i].is_none() {
            continue;
        }
        let (Some(ds), Some(dt)) = (dir_of(r[0], r[1]), dir_of(r[n - 1], r[n - 2])) else {
            continue;
        };
        sides[i] = Some((ds, dt));
        let ks = axis_of(ds, r[n - 1]);
        let kt = axis_of(dt, r[0]);
        groups
            .entry((ids[i].0, ds))
            .or_default()
            .push((ks, i, true));
        groups
            .entry((ids[i].1, dt))
            .or_default()
            .push((kt, i, false));
    }
    let mut moves: BTreeMap<usize, (Option<f64>, Option<f64>)> = BTreeMap::new();
    for ((_, d), mut members) in groups {
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let count = members.len() as f64;
        for (k, (_, i, is_start)) in members.into_iter().enumerate() {
            let Some((ra, rb)) = ends[i] else { continue };
            let (lo, hi) = side_extent(if is_start { ra } else { rb }, d);
            let pos = lo + (k as f64 + 1.0) / (count + 1.0) * (hi - lo);
            let m = moves.entry(i).or_default();
            if is_start {
                m.0 = Some(pos);
            } else {
                m.1 = Some(pos);
            }
        }
    }
    for (i, (start, end)) in moves {
        let Some((ds, dt)) = sides[i] else { continue };
        let mut new = routes[i].clone();
        let n = new.len();
        if let Some(v) = start {
            set_axis(ds, &mut new[0], v);
            set_axis(ds, &mut new[1], v);
        }
        if let Some(v) = end {
            set_axis(dt, &mut new[n - 1], v);
            set_axis(dt, &mut new[n - 2], v);
        }
        if is_axis_aligned(&new) && ends_ok(&new, ds, dt) && hits(i, &new) <= hits(i, &routes[i]) {
            routes[i] = new;
        }
    }
}

/// An axis-aligned segment: orientation, fixed coordinate and extent.
type Seg = (bool, f64, f64, f64);

fn seg_of(a: Point, b: Point) -> Option<Seg> {
    if (a.y - b.y).abs() < EPS && (a.x - b.x).abs() >= EPS {
        Some((true, a.y, a.x.min(b.x), a.x.max(b.x)))
    } else if (a.x - b.x).abs() < EPS && (a.y - b.y).abs() >= EPS {
        Some((false, a.x, a.y.min(b.y), a.y.max(b.y)))
    } else {
        None
    }
}

fn overlaps(s: Seg, placed: &[Seg]) -> bool {
    placed
        .iter()
        .any(|t| t.0 == s.0 && (t.1 - s.1).abs() < 0.5 && t.2.max(s.2) < t.3.min(s.3) - EPS)
}

/// Moves interior segments that run on top of an earlier edge's segment.
#[allow(clippy::needless_range_loop)]
pub(super) fn nudge(routes: &mut [Vec<Point>], hits: HitFn) {
    let mut placed: Vec<Seg> = Vec::new();
    for i in 0..routes.len() {
        let n = routes[i].len();
        if n >= 4 {
            let ds = dir_of(routes[i][0], routes[i][1]);
            let dt = dir_of(routes[i][n - 1], routes[i][n - 2]);
            for j in 1..n - 2 {
                let Some(s) = seg_of(routes[i][j], routes[i][j + 1]) else {
                    continue;
                };
                if !overlaps(s, &placed) {
                    continue;
                }
                for k in [1.0, -1.0, 2.0, -2.0, 3.0, -3.0] {
                    let mut new = routes[i].clone();
                    for p in &mut new[j..=j + 1] {
                        if s.0 {
                            p.y += k * TRACK_STEP;
                        } else {
                            p.x += k * TRACK_STEP;
                        }
                    }
                    let ok_ends = match (ds, dt) {
                        (Some(a), Some(b)) => ends_ok(&new, a, b),
                        _ => false,
                    };
                    let moved = seg_of(new[j], new[j + 1]);
                    if ok_ends
                        && moved.is_some_and(|m| !overlaps(m, &placed))
                        && hits(i, &new) <= hits(i, &routes[i])
                    {
                        routes[i] = new;
                        break;
                    }
                }
            }
        }
        for w in routes[i].windows(2) {
            if let Some(s) = seg_of(w[0], w[1]) {
                placed.push(s);
            }
        }
    }
}

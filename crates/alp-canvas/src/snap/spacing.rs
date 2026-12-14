//! Equal-spacing detection for [`super::snap_move`] (spec §8.6).
//!
//! On one axis, a gap is the empty span between two rects that overlap on the other axis. The
//! moving rect snaps so that one of its gaps equals another gap in the set: centred between two
//! neighbours, or placed beyond a neighbour at the distance of an existing gap.

use super::{Axis, Guide, GuideKind};
use kurbo::Rect;

/// Most `others` considered; the work is cubic in their number.
const MAX_OTHERS: usize = 64;
const EPS: f64 = 1e-9;

/// Extent along the axis the rect moves on (`Vertical` guides mean x movement).
fn span(r: Rect, axis: Axis) -> (f64, f64) {
    match axis {
        Axis::Vertical => (r.x0, r.x1),
        Axis::Horizontal => (r.y0, r.y1),
    }
}

fn cross(r: Rect, axis: Axis) -> (f64, f64) {
    match axis {
        Axis::Vertical => (r.y0, r.y1),
        Axis::Horizontal => (r.x0, r.x1),
    }
}

fn overlap(a: (f64, f64), b: (f64, f64)) -> Option<(f64, f64)> {
    let (lo, hi) = (a.0.max(b.0), a.1.min(b.1));
    (lo < hi).then_some((lo, hi))
}

/// One empty gap between two rects.
#[derive(Clone, Copy)]
struct Gap {
    lo: f64,
    hi: f64,
    /// Marker line position on the cross axis (middle of the shared extent).
    cross: f64,
    /// Whether the moving rect is one of the two sides.
    moved: bool,
}

impl Gap {
    fn size(&self) -> f64 {
        self.hi - self.lo
    }
}

/// The gap between `a` and `b` (a before b along the axis), if any and unobstructed.
fn gap_between(a: Rect, b: Rect, axis: Axis, all: &[Rect], moved: bool) -> Option<Gap> {
    let (a, b) = (span(a, axis).1 <= span(b, axis).0).then_some((a, b))?;
    let (lo, hi) = (span(a, axis).1, span(b, axis).0);
    if hi - lo < EPS {
        return None;
    }
    let band = overlap(cross(a, axis), cross(b, axis))?;
    let blocked = all.iter().any(|c| {
        let (c0, c1) = span(*c, axis);
        c0 < hi - EPS && c1 > lo + EPS && overlap(cross(*c, axis), band).is_some()
    });
    (!blocked).then_some(Gap {
        lo,
        hi,
        cross: (band.0 + band.1) / 2.0,
        moved,
    })
}

/// Guides for every gap involving `moved` that equals another gap on `axis`.
pub(super) fn gap_guides(moved: Rect, others: &[Rect], axis: Axis, out: &mut Vec<Guide>) {
    if others.len() > MAX_OTHERS {
        return;
    }
    let mut all: Vec<Rect> = others.iter().map(|r| r.abs()).collect();
    all.push(moved);
    let last = all.len() - 1;
    let mut gaps = Vec::new();
    for i in 0..all.len() {
        for j in 0..all.len() {
            if i == j {
                continue;
            }
            let inv = i == last || j == last;
            let rest: Vec<Rect> = all
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != i && *k != j)
                .map(|(_, r)| *r)
                .collect();
            if let Some(g) = gap_between(all[i], all[j], axis, &rest, inv) {
                gaps.push(g);
            }
        }
    }
    for g in &gaps {
        let hit = gaps.iter().any(|h| {
            !std::ptr::eq(g, h) && (h.size() - g.size()).abs() < EPS && (g.moved || h.moved)
        });
        if !hit {
            continue;
        }
        let guide = Guide {
            axis,
            pos: g.cross,
            from: g.lo,
            to: g.hi,
            kind: GuideKind::Gap,
        };
        if !out.contains(&guide) {
            out.push(guide);
        }
    }
}

/// Smallest move along `axis` (within `threshold`) after which `moving` has a gap equal to
/// another gap, and a guide can be shown for it.
pub(super) fn best_spacing_delta(
    moving: Rect,
    others: &[Rect],
    axis: Axis,
    threshold: f64,
) -> Option<f64> {
    if others.len() < 2 || others.len() > MAX_OTHERS {
        return None;
    }
    let (m0, m1) = span(moving, axis);
    let w = m1 - m0;
    let near = |o: &Rect| overlap(cross(*o, axis), cross(moving, axis)).is_some();
    let os: Vec<Rect> = others.iter().map(|r| r.abs()).collect();
    let mut targets = Vec::new();
    for a in &os {
        for b in &os {
            let ((a0, a1), (b0, b1)) = (span(*a, axis), span(*b, axis));
            if a1 >= b0 {
                continue;
            }
            // Centred between a and b.
            if near(a) && near(b) && b0 - a1 >= w {
                targets.push((a1 + b0 - w) / 2.0);
            }
            // At the gap a..b, beyond b or before a.
            if overlap(cross(*a, axis), cross(*b, axis)).is_some() {
                let g = b0 - a1;
                if near(b) {
                    targets.push(b1 + g);
                }
                if near(a) {
                    targets.push(a0 - g - w);
                }
            }
        }
    }
    let mut ds: Vec<f64> = targets
        .into_iter()
        .map(|t| t - m0)
        .filter(|d| d.abs() <= threshold)
        .collect();
    ds.sort_by(|x, y| {
        x.abs()
            .partial_cmp(&y.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal))
    });
    ds.into_iter().find(|d| {
        let moved = match axis {
            Axis::Vertical => moving + kurbo::Vec2::new(*d, 0.0),
            Axis::Horizontal => moving + kurbo::Vec2::new(0.0, *d),
        };
        let mut g = Vec::new();
        gap_guides(moved, others, axis, &mut g);
        !g.is_empty()
    })
}

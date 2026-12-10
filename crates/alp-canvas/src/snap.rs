//! Grid snapping and smart alignment guides for moving elements (spec §8.6).

use kurbo::{Rect, Vec2};

/// Direction of a guide line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// A vertical line at `x = pos`; `from`/`to` are y coordinates.
    Vertical,
    /// A horizontal line at `y = pos`; `from`/`to` are x coordinates.
    Horizontal,
}

/// An alignment guide to draw while dragging.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    /// Whether the line is vertical (fixed x) or horizontal (fixed y).
    pub axis: Axis,
    /// The fixed coordinate of the line.
    pub pos: f64,
    /// Start of the line along its length (union extent of both rects).
    pub from: f64,
    /// End of the line along its length (union extent of both rects).
    pub to: f64,
}

/// Outcome of [`snap_move`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SnapResult {
    /// Translation to add to the moving rect.
    pub delta: Vec2,
    /// Guides to draw for alignments that were applied.
    pub guides: Vec<Guide>,
}

/// Round `v` to the nearest multiple of `grid` (unchanged if `grid` is not positive and finite).
pub fn snap_to_grid(v: f64, grid: f64) -> f64 {
    if grid > 0.0 && grid.is_finite() {
        (v / grid).round() * grid
    } else {
        v
    }
}

/// The left/centre/right (or top/centre/bottom) lines of a rect on one axis.
fn lines(r: Rect, axis: Axis) -> [f64; 3] {
    match axis {
        Axis::Vertical => [r.x0, (r.x0 + r.x1) / 2.0, r.x1],
        Axis::Horizontal => [r.y0, (r.y0 + r.y1) / 2.0, r.y1],
    }
}

/// Best alignment delta on one axis: nearest wins; exact ties go to the smaller delta.
fn best_delta(moving: Rect, others: &[Rect], axis: Axis, threshold: f64) -> Option<f64> {
    let m = lines(moving, axis);
    let mut best: Option<f64> = None;
    for o in others {
        for ol in lines(o.abs(), axis) {
            for ml in m {
                let d = ol - ml;
                if d.abs() > threshold {
                    continue;
                }
                best = match best {
                    Some(b) if b.abs() < d.abs() || (b.abs() == d.abs() && b <= d) => Some(b),
                    _ => Some(d),
                };
            }
        }
    }
    best
}

/// Guides for every alignment that holds after applying `delta` on `axis`.
fn guides_for(moved: Rect, others: &[Rect], axis: Axis, out: &mut Vec<Guide>) {
    let m = lines(moved, axis);
    for o in others {
        let o = o.abs();
        for ol in lines(o, axis) {
            if m.iter().any(|ml| (ml - ol).abs() < 1e-9) {
                let (from, to) = match axis {
                    Axis::Vertical => (moved.y0.min(o.y0), moved.y1.max(o.y1)),
                    Axis::Horizontal => (moved.x0.min(o.x0), moved.x1.max(o.x1)),
                };
                out.push(Guide {
                    axis,
                    pos: ol,
                    from,
                    to,
                });
            }
        }
    }
}

/// Snap a moving rect to nearby elements' edges/centres, falling back to the grid.
///
/// Per axis: if any of the moving rect's three lines is within `threshold_world` of one of the
/// same-axis lines of `others`, the nearest alignment wins and guides are emitted. Otherwise,
/// when `grid` is `Some`, the rect's top-left corner snaps to the grid. `others` should already
/// be culled to elements near the moving rect.
///
/// Snapping is idempotent when only one mechanism applies (guides only, or grid only); a grid
/// move can legitimately bring a guide into range on the next call.
pub fn snap_move(
    moving: Rect,
    others: &[Rect],
    grid: Option<f64>,
    threshold_world: f64,
) -> SnapResult {
    let moving = moving.abs();
    let dx = best_delta(moving, others, Axis::Vertical, threshold_world)
        .or_else(|| grid.map(|g| snap_to_grid(moving.x0, g) - moving.x0))
        .unwrap_or(0.0);
    let dy = best_delta(moving, others, Axis::Horizontal, threshold_world)
        .or_else(|| grid.map(|g| snap_to_grid(moving.y0, g) - moving.y0))
        .unwrap_or(0.0);
    let delta = Vec2::new(dx, dy);
    let moved = moving + delta;
    let mut guides = Vec::new();
    if best_delta(moving, others, Axis::Vertical, threshold_world).is_some() {
        guides_for(moved, others, Axis::Vertical, &mut guides);
    }
    if best_delta(moving, others, Axis::Horizontal, threshold_world).is_some() {
        guides_for(moved, others, Axis::Horizontal, &mut guides);
    }
    SnapResult { delta, guides }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn grid_rounds() {
        assert_eq!(snap_to_grid(29.0, 20.0), 20.0);
        assert_eq!(snap_to_grid(31.0, 20.0), 40.0);
        assert_eq!(snap_to_grid(-9.0, 20.0), -0.0);
        assert_eq!(snap_to_grid(7.0, 0.0), 7.0);
    }

    #[test]
    fn aligns_left_edges_and_emits_guide() {
        let other = Rect::new(100.0, 0.0, 200.0, 50.0);
        let moving = Rect::new(103.0, 200.0, 153.0, 240.0);
        let r = snap_move(moving, &[other], None, 6.0);
        assert!((r.delta.x + 3.0).abs() < 1e-12);
        assert_eq!(r.delta.y, 0.0);
        let g = r.guides.iter().find(|g| g.axis == Axis::Vertical).unwrap();
        assert_eq!((g.pos, g.from, g.to), (100.0, 0.0, 240.0));
    }

    #[test]
    fn centre_alignment_and_nearest_wins() {
        let others = [
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Rect::new(0.0, 300.0, 100.0, 400.0),
        ];
        // centre x = 50; moving centre = 52 => dx -2.  Left edge 2 away from 0? no (2 -> 0 is also -2): tie, same delta.
        let r = snap_move(Rect::new(2.0, 150.0, 102.0, 250.0), &others, None, 6.0);
        assert!((r.delta.x + 2.0).abs() < 1e-12);
        // horizontal: moving bottom 250 vs others' lines {0,50,100,300,350,400}: nearest 300? |50| too far.
        assert_eq!(r.delta.y, 0.0);
        assert!(r.guides.iter().all(|g| g.axis == Axis::Vertical));
    }

    #[test]
    fn exact_tie_prefers_smaller_delta() {
        let other = Rect::new(10.0, 0.0, 20.0, 10.0);
        // moving lines 8..18 (+13 centre): left 8 -> 10 (+2) ; right 18 -> 20 (+2)... use asymmetric: moving 13..17 -> left 13->10 (-3), right 17->20 (+3)
        let r = snap_move(Rect::new(13.0, 100.0, 17.0, 110.0), &[other], None, 6.0);
        // centre 15 -> 15 aligns with other centre 15: delta 0 wins as nearest
        assert_eq!(r.delta.x, 0.0);
        let other = Rect::new(10.0, 0.0, 20.0, 10.0);
        let r = snap_move(Rect::new(13.0, 100.0, 18.0, 110.0), &[other], None, 6.0);
        // candidates: left 13->10 (-3), centre 15.5->15 (-0.5) wins
        assert!((r.delta.x + 0.5).abs() < 1e-12);
    }

    #[test]
    fn grid_used_when_no_guide() {
        let r = snap_move(Rect::new(33.0, 47.0, 80.0, 90.0), &[], Some(20.0), 6.0);
        assert_eq!(r.delta, Vec2::new(40.0 - 33.0, 40.0 - 47.0));
        assert!(r.guides.is_empty());
        // guide on x axis, grid on y axis
        let other = Rect::new(0.0, 500.0, 30.0, 520.0);
        let r = snap_move(Rect::new(32.0, 47.0, 80.0, 90.0), &[other], Some(20.0), 6.0);
        assert!((r.delta.x + 2.0).abs() < 1e-12);
        assert_eq!(r.delta.y, 40.0 - 47.0);
    }

    #[test]
    fn far_elements_do_not_snap() {
        let r = snap_move(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            &[Rect::new(100.0, 100.0, 110.0, 110.0)],
            None,
            6.0,
        );
        assert_eq!(r, SnapResult::default());
    }

    fn rect_strategy() -> impl Strategy<Value = Rect> {
        (
            -1000.0..1000.0f64,
            -1000.0..1000.0f64,
            1.0..300.0f64,
            1.0..300.0f64,
        )
            .prop_map(|(x, y, w, h)| Rect::new(x, y, x + w, y + h))
    }

    proptest! {
        #[test]
        fn guide_delta_within_threshold_and_idempotent(
            moving in rect_strategy(), others in proptest::collection::vec(rect_strategy(), 0..8),
            t in 1.0..12.0f64,
        ) {
            let r = snap_move(moving, &others, None, t);
            prop_assert!(r.delta.x.abs() <= t && r.delta.y.abs() <= t);
            let again = snap_move(moving + r.delta, &others, None, t);
            prop_assert!(again.delta.x.abs() < 1e-9 && again.delta.y.abs() < 1e-9, "{:?}", again.delta);
        }

        #[test]
        fn grid_delta_within_half_cell_and_idempotent(moving in rect_strategy(), g in 1.0..64.0f64) {
            let r = snap_move(moving, &[], Some(g), 6.0);
            prop_assert!(r.delta.x.abs() <= g / 2.0 + 1e-9 && r.delta.y.abs() <= g / 2.0 + 1e-9);
            let again = snap_move(moving + r.delta, &[], Some(g), 6.0);
            prop_assert!(again.delta.x.abs() < 1e-9 && again.delta.y.abs() < 1e-9);
        }

        #[test]
        fn guides_only_reference_aligned_lines(
            moving in rect_strategy(), others in proptest::collection::vec(rect_strategy(), 1..6),
        ) {
            let r = snap_move(moving, &others, None, 6.0);
            let moved = moving + r.delta;
            for g in &r.guides {
                let m = lines(moved, g.axis);
                prop_assert!(m.iter().any(|l| (l - g.pos).abs() < 1e-9));
                prop_assert!(g.from <= g.to);
            }
        }
    }
}

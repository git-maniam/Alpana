//! Eight-handle resize logic (spec §8.4).

use crate::source::{CanvasElement, ElementClass};
use alp_core::layout::ResizeEdges;
use alp_core::ElementId;
use kurbo::{Point, Rect, Size};

/// One of the eight resize handles around a rect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handle {
    /// Top-left corner.
    NW,
    /// Top edge.
    N,
    /// Top-right corner.
    NE,
    /// Right edge.
    E,
    /// Bottom-right corner.
    SE,
    /// Bottom edge.
    S,
    /// Bottom-left corner.
    SW,
    /// Left edge.
    W,
}

impl Handle {
    /// All handles, clockwise from the top-left.
    pub const ALL: [Handle; 8] = [
        Handle::NW,
        Handle::N,
        Handle::NE,
        Handle::E,
        Handle::SE,
        Handle::S,
        Handle::SW,
        Handle::W,
    ];

    /// (moves left edge, moves right edge, moves top edge, moves bottom edge)
    fn edges(self) -> (bool, bool, bool, bool) {
        match self {
            Handle::NW => (true, false, true, false),
            Handle::N => (false, false, true, false),
            Handle::NE => (false, true, true, false),
            Handle::E => (false, true, false, false),
            Handle::SE => (false, true, false, true),
            Handle::S => (false, false, false, true),
            Handle::SW => (true, false, false, true),
            Handle::W => (true, false, false, false),
        }
    }

    /// True for the four corner handles.
    pub fn is_corner(self) -> bool {
        matches!(self, Handle::NW | Handle::NE | Handle::SE | Handle::SW)
    }

    /// Position of this handle on `r`.
    pub fn position(&self, r: Rect) -> Point {
        let r = r.abs();
        let (l, rt, t, b) = self.edges();
        let c = r.center();
        let x = if l {
            r.x0
        } else if rt {
            r.x1
        } else {
            c.x
        };
        let y = if t {
            r.y0
        } else if b {
            r.y1
        } else {
            c.y
        };
        Point::new(x, y)
    }
}

/// New extent along one axis. `lo`/`hi` are the original edges, `moves_lo`/`moves_hi` say which
/// edge the handle drags, `p` is the pointer coordinate.
fn axis(
    lo: f64,
    hi: f64,
    moves_lo: bool,
    moves_hi: bool,
    p: f64,
    min: f64,
    centre: bool,
) -> (f64, f64) {
    if !moves_lo && !moves_hi {
        return (lo, hi);
    }
    if centre {
        let c = (lo + hi) / 2.0;
        let half = if moves_hi { p - c } else { c - p }.max(min / 2.0);
        return (c - half, c + half);
    }
    if moves_hi {
        (lo, p.max(lo + min))
    } else {
        (p.min(hi - min), hi)
    }
}

/// Resize `orig` by dragging `handle` to `pointer`.
///
/// - The dragged edges follow the pointer; the result is never smaller than `min_size` on a
///   resized axis and never flips (the opposite edge stays fixed instead).
/// - `keep_aspect` (Shift) preserves the original aspect ratio on corner handles; edge handles
///   ignore it.
/// - `from_center` (Alt) resizes symmetrically around the original centre.
///
/// An axis the handle does not affect is left untouched.
pub fn resize_rect(
    orig: Rect,
    handle: Handle,
    pointer: Point,
    keep_aspect: bool,
    from_center: bool,
    min_size: Size,
) -> Rect {
    let o = orig.abs();
    let (l, r, t, b) = handle.edges();
    let (x0, x1) = axis(o.x0, o.x1, l, r, pointer.x, min_size.width, from_center);
    let (y0, y1) = axis(o.y0, o.y1, t, b, pointer.y, min_size.height, from_center);
    let mut out = Rect::new(x0, y0, x1, y1);
    if keep_aspect && handle.is_corner() && o.width() > 0.0 && o.height() > 0.0 {
        let s = (out.width() / o.width())
            .max(out.height() / o.height())
            .max(min_size.width / o.width())
            .max(min_size.height / o.height());
        let (w, h) = (o.width() * s, o.height() * s);
        out = if from_center {
            let c = o.center();
            Rect::new(c.x - w / 2.0, c.y - h / 2.0, c.x + w / 2.0, c.y + h / 2.0)
        } else {
            // Opposite corner stays fixed.
            let fx0 = if l { o.x1 - w } else { o.x0 };
            let fy0 = if t { o.y1 - h } else { o.y0 };
            Rect::new(fx0, fy0, fx0 + w, fy0 + h)
        };
    }
    out
}

/// Map `rect` affinely from `orig_bounds` into `new_bounds` (the group resize of a multi-selection).
///
/// Positions and sizes scale with the bounds. A rect never ends smaller than `min` on an axis
/// unless it already was smaller (it then keeps its size); a clamped rect keeps its scaled centre.
/// A zero-extent axis of `orig_bounds` translates instead of scaling.
pub fn scale_into(orig_bounds: Rect, new_bounds: Rect, rect: Rect, min: Size) -> Rect {
    let (ob, nb, r) = (orig_bounds.abs(), new_bounds.abs(), rect.abs());
    let ax = |o0: f64, o1: f64, n0: f64, n1: f64, a: f64, b: f64, min: f64| {
        let s = if o1 - o0 > 0.0 {
            (n1 - n0) / (o1 - o0)
        } else {
            1.0
        };
        let (lo, hi) = (n0 + (a - o0) * s, n0 + (b - o0) * s);
        let want = (hi - lo).max(min.min(b - a));
        let c = (lo + hi) / 2.0;
        (c - want / 2.0, c + want / 2.0)
    };
    let (x0, x1) = ax(ob.x0, ob.x1, nb.x0, nb.x1, r.x0, r.x1, min.width);
    let (y0, y1) = ax(ob.y0, ob.y1, nb.y0, nb.y1, r.y0, r.y1, min.height);
    Rect::new(x0, y0, x1, y1)
}

/// Every `(id, rect)` of `orig` mapped from `orig_bounds` into `new_bounds` with [`scale_into`].
pub fn scale_all(
    orig_bounds: Rect,
    new_bounds: Rect,
    orig: &[(ElementId, Rect)],
    min: Size,
) -> Vec<(ElementId, Rect)> {
    orig.iter()
        .map(|(id, r)| (*id, scale_into(orig_bounds, new_bounds, *r, min)))
        .collect()
}

/// The union bounds and original rects of a multi-selection that can be resized as a group: two
/// or more plain, unlocked nodes that all allow every resize side. Anything else (an edge, a
/// container, a structured element, an unknown id) returns `None`.
pub fn group_selection<'a>(
    ids: &[ElementId],
    el: impl Fn(ElementId) -> Option<&'a CanvasElement>,
) -> Option<(Rect, Vec<(ElementId, Rect)>)> {
    if ids.len() < 2 {
        return None;
    }
    let mut bounds: Option<Rect> = None;
    let mut orig = Vec::with_capacity(ids.len());
    for id in ids {
        let e = el(*id)?;
        if e.kind != ElementClass::Node || e.locked || e.behaviour.resize != ResizeEdges::ALL {
            return None;
        }
        let r = e.rect.abs();
        bounds = Some(bounds.map_or(r, |b| b.union(r)));
        orig.push((*id, r));
    }
    bounds.map(|b| (b, orig))
}

/// The handle of `r` nearest to `p` within `handle_radius_world` (Euclidean), if any.
pub fn hit_handle(r: Rect, p: Point, handle_radius_world: f64) -> Option<Handle> {
    let mut best: Option<(Handle, f64)> = None;
    for h in Handle::ALL {
        let d = h.position(r).distance(p);
        if d <= handle_radius_world && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((h, d));
        }
    }
    best.map(|(h, _)| h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const MIN: Size = Size::new(20.0, 10.0);

    #[test]
    fn east_handle_moves_right_edge_only() {
        let o = Rect::new(0.0, 0.0, 100.0, 50.0);
        let r = resize_rect(o, Handle::E, Point::new(150.0, 999.0), false, false, MIN);
        assert_eq!(r, Rect::new(0.0, 0.0, 150.0, 50.0));
    }

    #[test]
    fn dragging_past_opposite_edge_clamps_to_min() {
        let o = Rect::new(0.0, 0.0, 100.0, 50.0);
        let r = resize_rect(o, Handle::W, Point::new(500.0, 0.0), false, false, MIN);
        assert_eq!(r, Rect::new(80.0, 0.0, 100.0, 50.0));
        let r = resize_rect(o, Handle::NW, Point::new(500.0, 500.0), false, false, MIN);
        assert_eq!(r, Rect::new(80.0, 40.0, 100.0, 50.0));
    }

    #[test]
    fn from_center_is_symmetric() {
        let o = Rect::new(0.0, 0.0, 100.0, 50.0);
        let r = resize_rect(o, Handle::SE, Point::new(120.0, 40.0), false, true, MIN);
        assert_eq!(r, Rect::new(-20.0, 10.0, 120.0, 40.0));
    }

    #[test]
    fn aspect_on_corner_and_ignored_on_edge() {
        let o = Rect::new(0.0, 0.0, 100.0, 50.0);
        let r = resize_rect(o, Handle::SE, Point::new(200.0, 60.0), true, false, MIN);
        assert_eq!(r, Rect::new(0.0, 0.0, 200.0, 100.0));
        let r = resize_rect(o, Handle::NW, Point::new(-100.0, 0.0), true, false, MIN);
        assert_eq!(r, Rect::new(-100.0, -50.0, 100.0, 50.0));
        let r = resize_rect(o, Handle::E, Point::new(200.0, 60.0), true, false, MIN);
        assert_eq!(r, Rect::new(0.0, 0.0, 200.0, 50.0));
    }

    #[test]
    fn handle_positions_and_hit() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(Handle::NE.position(r), Point::new(100.0, 0.0));
        assert_eq!(Handle::S.position(r), Point::new(50.0, 50.0));
        assert_eq!(Handle::W.position(r), Point::new(0.0, 25.0));
        assert_eq!(hit_handle(r, Point::new(3.0, 2.0), 5.0), Some(Handle::NW));
        assert_eq!(hit_handle(r, Point::new(50.0, 25.0), 5.0), None);
        // tiny rect: nearest handle wins even when several are in range
        let tiny = Rect::new(0.0, 0.0, 4.0, 4.0);
        assert_eq!(
            hit_handle(tiny, Point::new(3.9, 3.9), 10.0),
            Some(Handle::SE)
        );
    }

    fn setup() -> impl Strategy<Value = (Rect, usize, Point, bool)> {
        (
            (
                -500.0..500.0f64,
                -500.0..500.0f64,
                20.0..400.0f64,
                10.0..400.0f64,
            ),
            0usize..8,
            (-1500.0..1500.0f64, -1500.0..1500.0f64),
            any::<bool>(),
        )
            .prop_map(|((x, y, w, h), i, (px, py), k)| {
                (Rect::new(x, y, x + w, y + h), i, Point::new(px, py), k)
            })
    }

    proptest! {
        #[test]
        fn never_below_min_and_normalised((o, i, p, aspect) in setup(), centre in any::<bool>()) {
            let h = Handle::ALL[i];
            let r = resize_rect(o, h, p, aspect, centre, MIN);
            prop_assert!(r.x1 >= r.x0 && r.y1 >= r.y0);
            let (l, rt, t, b) = h.edges();
            if l || rt || (aspect && h.is_corner()) {
                prop_assert!(r.width() >= MIN.width - 1e-9, "w {}", r.width());
            }
            if t || b || (aspect && h.is_corner()) {
                prop_assert!(r.height() >= MIN.height - 1e-9, "h {}", r.height());
            }
        }

        #[test]
        fn opposite_edges_fixed((o, i, p, aspect) in setup()) {
            let h = Handle::ALL[i];
            let r = resize_rect(o, h, p, aspect, false, MIN);
            let (l, rt, t, b) = h.edges();
            if l { prop_assert!((r.x1 - o.x1).abs() < 1e-9); }
            if rt { prop_assert!((r.x0 - o.x0).abs() < 1e-9); }
            if t { prop_assert!((r.y1 - o.y1).abs() < 1e-9); }
            if b { prop_assert!((r.y0 - o.y0).abs() < 1e-9); }
            if !(l || rt) { prop_assert!((r.x0 - o.x0).abs() < 1e-9 && (r.x1 - o.x1).abs() < 1e-9); }
            if !(t || b) { prop_assert!((r.y0 - o.y0).abs() < 1e-9 && (r.y1 - o.y1).abs() < 1e-9); }
        }

        #[test]
        fn centre_fixed_from_center((o, i, p, aspect) in setup()) {
            let h = Handle::ALL[i];
            let r = resize_rect(o, h, p, aspect, true, MIN);
            let (c0, c1) = (o.center(), r.center());
            prop_assert!((c0.x - c1.x).abs() < 1e-9 && (c0.y - c1.y).abs() < 1e-9);
        }

        #[test]
        fn aspect_preserved_on_corners((o, i, p, _a) in setup(), centre in any::<bool>()) {
            let h = Handle::ALL[i];
            prop_assume!(h.is_corner());
            let r = resize_rect(o, h, p, true, centre, MIN);
            prop_assert!((r.width() / r.height() - o.width() / o.height()).abs() < 1e-9);
            if !centre {
                let (l, _, t, _) = h.edges();
                let fx = if l { o.x1 } else { o.x0 };
                let fy = if t { o.y1 } else { o.y0 };
                let (gx, gy) = (if l { r.x1 } else { r.x0 }, if t { r.y1 } else { r.y0 });
                prop_assert!((fx - gx).abs() < 1e-9 && (fy - gy).abs() < 1e-9);
            }
        }
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;
    use kurbo::Vec2;

    const MIN: Size = Size::new(24.0, 16.0);

    #[test]
    fn scale_is_affine() {
        let ob = Rect::new(0.0, 0.0, 200.0, 100.0);
        let nb = Rect::new(0.0, 0.0, 400.0, 150.0);
        let r = scale_into(ob, nb, Rect::new(100.0, 50.0, 200.0, 100.0), MIN);
        assert_eq!(r, Rect::new(200.0, 75.0, 400.0, 150.0));
        // Identity and pure translation.
        let a = Rect::new(10.0, 10.0, 60.0, 40.0);
        assert_eq!(scale_into(ob, ob, a, MIN), a);
        let moved = ob + Vec2::new(30.0, -5.0);
        assert_eq!(scale_into(ob, moved, a, MIN), a + Vec2::new(30.0, -5.0));
    }

    #[test]
    fn min_size_is_kept_per_rect_around_the_centre() {
        let ob = Rect::new(0.0, 0.0, 200.0, 100.0);
        let nb = Rect::new(0.0, 0.0, 20.0, 10.0);
        let r = scale_into(ob, nb, Rect::new(100.0, 50.0, 200.0, 100.0), MIN);
        assert_eq!((r.width(), r.height()), (24.0, 16.0));
        assert_eq!(r.center(), Point::new(15.0, 7.5));
        // A rect already below the minimum keeps its size when unscaled.
        let tiny = Rect::new(0.0, 0.0, 10.0, 5.0);
        assert_eq!(scale_into(ob, ob, tiny, MIN), tiny);
    }

    #[test]
    fn degenerate_axis_translates() {
        let ob = Rect::new(0.0, 0.0, 100.0, 0.0);
        let nb = Rect::new(10.0, 0.0, 300.0, 0.0);
        let r = scale_into(ob, nb, Rect::new(0.0, 0.0, 50.0, 0.0), MIN);
        assert_eq!((r.y0, r.y1), (0.0, 0.0));
        assert_eq!((r.x0, r.x1), (10.0, 155.0));
    }

    #[test]
    fn shift_and_alt_drive_the_bounds() {
        let ob = Rect::new(0.0, 0.0, 200.0, 100.0);
        let rect = Rect::new(0.0, 0.0, 100.0, 50.0);
        // Shift keeps the bounds' aspect, so every member scales by the same factor.
        let nb = resize_rect(ob, Handle::SE, Point::new(400.0, 120.0), true, false, MIN);
        assert_eq!(nb, Rect::new(0.0, 0.0, 400.0, 200.0));
        assert_eq!(
            scale_into(ob, nb, rect, MIN),
            Rect::new(0.0, 0.0, 200.0, 100.0)
        );
        // Alt grows around the centre: members move outward symmetrically.
        let nb = resize_rect(ob, Handle::E, Point::new(300.0, 0.0), false, true, MIN);
        assert_eq!(nb, Rect::new(-100.0, 0.0, 300.0, 100.0));
        assert_eq!(
            scale_into(ob, nb, rect, MIN),
            Rect::new(-100.0, 0.0, 100.0, 50.0)
        );
    }
}

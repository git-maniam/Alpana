//! Small shapes shared by several diagram kinds: the State start and end marks, Use Case actors
//! and ellipses, notes, package tabs, decision diamonds and fork bars.
//!
//! Outline-only shapes return a [`BezPath`] so the caller chooses fill and stroke; shapes made of
//! several parts return ready-made [`Prim`]s. Every function is total: a non-finite rectangle or
//! radius gives an empty result, and a negative size is clamped to zero.

use crate::{Color, Prim, Stroke};
use kurbo::{BezPath, Circle, Ellipse, Point, Rect, RoundedRect, Shape, Size};

fn rect_ok(r: Rect) -> bool {
    [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())
}

/// `r` with its corners in order, so width and height are never negative.
fn norm(r: Rect) -> Rect {
    r.abs()
}

fn path_prim(path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) -> Prim {
    Prim::Path { path, fill, stroke }
}

/// A circle outline.
pub fn circle(center: Point, radius: f64) -> BezPath {
    if !(center.x.is_finite() && center.y.is_finite() && radius.is_finite()) {
        return BezPath::new();
    }
    Circle::new(center, radius.max(0.0)).to_path(0.1)
}

/// An ellipse inscribed in `rect` (Use Case ellipses).
pub fn ellipse(rect: Rect) -> BezPath {
    if !rect_ok(rect) {
        return BezPath::new();
    }
    let r = norm(rect);
    Ellipse::new(r.center(), (r.width() / 2.0, r.height() / 2.0), 0.0).to_path(0.1)
}

/// A diamond whose corners touch the middle of each side of `rect` (decisions, choices).
pub fn diamond(rect: Rect) -> BezPath {
    let mut p = BezPath::new();
    if !rect_ok(rect) {
        return p;
    }
    let r = norm(rect);
    let c = r.center();
    p.move_to((c.x, r.y0));
    p.line_to((r.x1, c.y));
    p.line_to((c.x, r.y1));
    p.line_to((r.x0, c.y));
    p.close_path();
    p
}

/// A rectangle with corners rounded to at most `radius` (clamped to half the shorter side).
pub fn rounded_rect(rect: Rect, radius: f64) -> BezPath {
    if !rect_ok(rect) || !radius.is_finite() {
        return BezPath::new();
    }
    let r = norm(rect);
    let rad = radius.max(0.0).min(r.width() / 2.0).min(r.height() / 2.0);
    RoundedRect::from_rect(r, rad).to_path(0.1)
}

/// A solid bar, the fork and join of State diagrams (a plain rectangle; draw it filled).
pub fn bar(rect: Rect) -> BezPath {
    if !rect_ok(rect) {
        return BezPath::new();
    }
    norm(rect).to_path(0.1)
}

/// The State end mark: a ring with a dot inside. `outer_fill` fills the ring, `dot` colours the
/// inner dot and `stroke` draws the ring.
pub fn bullseye(
    center: Point,
    radius: f64,
    stroke: Stroke,
    outer_fill: Color,
    dot: Color,
) -> Vec<Prim> {
    if !radius.is_finite() || radius <= 0.0 {
        return Vec::new();
    }
    let outer = circle(center, radius);
    if outer.elements().is_empty() {
        return Vec::new();
    }
    vec![
        path_prim(outer, Some(outer_fill), Some(stroke)),
        path_prim(circle(center, radius * 0.55), Some(dot), None),
    ]
}

/// A note: a rectangle with the top-right corner folded over by `fold` px (clamped to half the
/// shorter side).
pub fn note(rect: Rect, fold: f64, fill: Color, stroke: Stroke) -> Vec<Prim> {
    if !rect_ok(rect) || !fold.is_finite() {
        return Vec::new();
    }
    let r = norm(rect);
    let f = fold.max(0.0).min(r.width() / 2.0).min(r.height() / 2.0);
    let mut body = BezPath::new();
    body.move_to((r.x0, r.y0));
    body.line_to((r.x1 - f, r.y0));
    body.line_to((r.x1, r.y0 + f));
    body.line_to((r.x1, r.y1));
    body.line_to((r.x0, r.y1));
    body.close_path();
    let mut flap = BezPath::new();
    flap.move_to((r.x1 - f, r.y0));
    flap.line_to((r.x1 - f, r.y0 + f));
    flap.line_to((r.x1, r.y0 + f));
    vec![
        path_prim(body, Some(fill), Some(stroke)),
        path_prim(flap, None, Some(stroke)),
    ]
}

/// A package: a body with a small tab on its top-left (`tab` is the tab's size, clamped to the
/// rectangle).
pub fn package(rect: Rect, tab: Size, fill: Color, stroke: Stroke) -> Vec<Prim> {
    if !rect_ok(rect) || !tab.width.is_finite() || !tab.height.is_finite() {
        return Vec::new();
    }
    let r = norm(rect);
    let tw = tab.width.max(0.0).min(r.width());
    let th = tab.height.max(0.0).min(r.height());
    let mut tab_path = BezPath::new();
    tab_path.move_to((r.x0, r.y0 + th));
    tab_path.line_to((r.x0, r.y0));
    tab_path.line_to((r.x0 + tw, r.y0));
    tab_path.line_to((r.x0 + tw, r.y0 + th));
    tab_path.close_path();
    let body = Rect::new(r.x0, r.y0 + th, r.x1, r.y1);
    vec![
        path_prim(tab_path, Some(fill), Some(stroke)),
        path_prim(body.to_path(0.1), Some(fill), Some(stroke)),
    ]
}

/// A stick figure fitted into `rect` and centred horizontally: head, body, arms and legs. The
/// head is filled with `head_fill`; the limbs are strokes.
pub fn stick_figure(rect: Rect, stroke: Stroke, head_fill: Color) -> Vec<Prim> {
    if !rect_ok(rect) {
        return Vec::new();
    }
    let r = norm(rect);
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return Vec::new();
    }
    let cx = r.center().x;
    let head_r = (r.height() * 0.15).min(r.width() / 2.0);
    let head_c = Point::new(cx, r.y0 + head_r);
    let neck = r.y0 + 2.0 * head_r;
    let hip = r.y0 + r.height() * 0.65;
    let arms = neck + (hip - neck) * 0.25;
    let reach = (r.width() / 2.0).min(r.height() * 0.3);
    let mut limbs = BezPath::new();
    limbs.move_to((cx, neck));
    limbs.line_to((cx, hip));
    limbs.move_to((cx - reach, arms + (hip - neck) * 0.2));
    limbs.line_to((cx, arms));
    limbs.line_to((cx + reach, arms + (hip - neck) * 0.2));
    limbs.move_to((cx - reach, r.y1));
    limbs.line_to((cx, hip));
    limbs.line_to((cx + reach, r.y1));
    vec![
        path_prim(circle(head_c, head_r), Some(head_fill), Some(stroke)),
        path_prim(limbs, None, Some(stroke)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Color = Color(0, 0, 0, 255);
    const WHITE: Color = Color(255, 255, 255, 255);
    const ST: Stroke = Stroke {
        color: BLACK,
        width: 1.0,
        dash: None,
    };

    fn bbox(p: &BezPath) -> Rect {
        p.bounding_box()
    }

    fn bounds(prims: &[Prim]) -> Rect {
        prims
            .iter()
            .filter_map(|p| match p {
                Prim::Path { path, .. } => Some(path.bounding_box()),
                _ => None,
            })
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::ZERO)
    }

    #[test]
    fn outlines_fit_their_rectangle() {
        let r = Rect::new(10.0, 20.0, 110.0, 70.0);
        for p in [ellipse(r), diamond(r), rounded_rect(r, 8.0), bar(r)] {
            let b = bbox(&p);
            assert!(
                b.x0 >= r.x0 - 1e-6
                    && b.x1 <= r.x1 + 1e-6
                    && b.y0 >= r.y0 - 1e-6
                    && b.y1 <= r.y1 + 1e-6
            );
            assert!(b.width() > 90.0);
        }
        let c = bbox(&circle(Point::new(5.0, 5.0), 3.0));
        assert!((c.width() - 6.0).abs() < 0.1);
    }

    #[test]
    fn composite_shapes_stay_inside() {
        let r = Rect::new(0.0, 0.0, 80.0, 60.0);
        for prims in [
            note(r, 12.0, WHITE, ST),
            package(r, Size::new(30.0, 10.0), WHITE, ST),
            stick_figure(r, ST, WHITE),
            bullseye(r.center(), 10.0, ST, WHITE, BLACK),
        ] {
            assert!(!prims.is_empty());
            let b = bounds(&prims);
            assert!(b.x0 >= -1e-6 && b.y0 >= -1e-6 && b.x1 <= 80.0 + 1e-6 && b.y1 <= 60.0 + 1e-6);
        }
        assert_eq!(note(r, 12.0, WHITE, ST).len(), 2);
        assert_eq!(bullseye(r.center(), 10.0, ST, WHITE, BLACK).len(), 2);
    }

    #[test]
    fn folds_and_tabs_are_clamped() {
        let r = Rect::new(0.0, 0.0, 20.0, 10.0);
        let b = bounds(&note(r, 1e6, WHITE, ST));
        assert!(b.x1 <= 20.0 + 1e-6 && b.y1 <= 10.0 + 1e-6);
        let b = bounds(&package(r, Size::new(1e6, -5.0), WHITE, ST));
        assert!(b.x1 <= 20.0 + 1e-6 && b.y0 >= -1e-6);
        assert!(bbox(&rounded_rect(r, 1e6)).width() <= 20.0 + 1e-6);
    }

    #[test]
    fn degenerate_input_is_empty_not_nan() {
        let nan = Rect::new(f64::NAN, 0.0, 1.0, 1.0);
        assert!(ellipse(nan).elements().is_empty());
        assert!(diamond(nan).elements().is_empty());
        assert!(rounded_rect(nan, 2.0).elements().is_empty());
        assert!(rounded_rect(Rect::ZERO, f64::NAN).elements().is_empty());
        assert!(bar(nan).elements().is_empty());
        assert!(circle(Point::new(f64::INFINITY, 0.0), 1.0)
            .elements()
            .is_empty());
        assert!(note(nan, 3.0, WHITE, ST).is_empty());
        assert!(package(nan, Size::ZERO, WHITE, ST).is_empty());
        assert!(stick_figure(nan, ST, WHITE).is_empty());
        assert!(stick_figure(Rect::ZERO, ST, WHITE).is_empty());
        assert!(bullseye(Point::ORIGIN, -1.0, ST, WHITE, BLACK).is_empty());
        // Reversed corners are normalised.
        let b = bbox(&ellipse(Rect::new(50.0, 50.0, 0.0, 0.0)));
        assert!(b.x0 >= -1e-6 && b.x1 <= 50.0 + 1e-6);
    }
}

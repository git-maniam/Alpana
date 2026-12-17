//! Drawing of edges for every diagram kind: rounded polylines, end markers (flowchart arrows,
//! UML relationship ends, ER crow's feet) and end-label positions for cardinalities.
//!
//! All functions are pure and total: degenerate input (fewer than two points, zero-length
//! segments, NaN) yields empty output, never a panic or a non-finite coordinate.

use crate::{Color, Prim, Stroke};
use kurbo::{BezPath, Circle, Point, Shape, Vec2};

/// Length of an arrow head in px.
const ARROW: f64 = 10.0;
/// Length of a hollow triangle (UML inheritance, realization).
const TRIANGLE: f64 = 14.0;
/// Length of a UML diamond (composition, aggregation).
const DIAMOND: f64 = 20.0;
/// Radius of a lollipop circle.
const LOLLIPOP: f64 = 6.0;
/// Radius of a circle-plus marker.
const CIRCLE_PLUS: f64 = 8.0;
/// Length of the crow's foot and half its spread.
const CROW: f64 = 12.0;
const CROW_SPREAD: f64 = 7.0;
/// Radius of the "zero" circle in an ER marker.
const ZERO: f64 = 4.5;

/// The decoration at the end of an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marker {
    /// Nothing.
    None,
    /// Filled arrow head (flowchart `-->`, state transitions).
    Arrow,
    /// Open "V" arrow head (UML association, dependency).
    OpenArrow,
    /// Filled dot (flowchart `--o`).
    Circle,
    /// Cross (flowchart `--x`).
    Cross,
    /// Hollow triangle (UML inheritance, realization).
    TriangleHollow,
    /// Filled diamond (UML composition).
    DiamondFilled,
    /// Hollow diamond (UML aggregation).
    DiamondHollow,
    /// Hollow circle on a stick (UML lollipop interface).
    Lollipop,
    /// Circle with a plus (containment).
    CirclePlus,
    /// ER: exactly one (`||`).
    CrowExactlyOne,
    /// ER: zero or one (`o|`).
    CrowZeroOrOne,
    /// ER: one or more (`}|`).
    CrowOneOrMore,
    /// ER: zero or more (`}o`).
    CrowZeroOrMore,
    /// Sequence half arrow, filled, on the left of the direction of travel (Mermaid's "top"
    /// half: `-|\`). Full arrows are [`Marker::Arrow`] (filled), [`Marker::OpenArrow`] (open,
    /// `-)`) and [`Marker::Cross`] (`-x`).
    HalfTop,
    /// Sequence half arrow, filled, on the right of the direction of travel (`-|/`).
    HalfBottom,
    /// Sequence stick half arrow: one stroke, on the left of the direction of travel (`-\\`).
    StickTop,
    /// Sequence stick half arrow on the right of the direction of travel (`-//`).
    StickBottom,
}

fn unit(v: Vec2) -> Option<Vec2> {
    let l = v.hypot();
    (l.is_finite() && l > 1e-9).then(|| v / l)
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// A polyline with rounded corners of at most `radius` (clamped to half of each adjacent
/// segment). Fewer than two points give an empty path.
pub fn rounded_polyline(points: &[Point], radius: f64) -> BezPath {
    let mut p = BezPath::new();
    if points.len() < 2 {
        return p;
    }
    p.move_to(points[0]);
    for i in 1..points.len() - 1 {
        let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
        let (Some(d1), Some(d2)) = (unit(b - a), unit(c - b)) else {
            p.line_to(b);
            continue;
        };
        let r = radius.min((b - a).hypot() / 2.0).min((c - b).hypot() / 2.0);
        // Straight continuation: nothing to round.
        if r <= 0.0 || (d1.cross(d2)).abs() < 1e-6 {
            p.line_to(b);
            continue;
        }
        p.line_to(b - d1 * r);
        p.quad_to(b, b + d2 * r);
    }
    p.line_to(points[points.len() - 1]);
    p
}

/// A smooth cubic Bezier from `a` to `b`, flattened to a polyline of `steps` segments (at least
/// 2). The tangents leave `a` and enter `b` along the longer axis of the span, so the curve is an
/// S between side-by-side or stacked shapes. Non-finite input gives the two end points.
pub fn curved_route(a: Point, b: Point, steps: usize) -> Vec<Point> {
    if !finite(a) || !finite(b) {
        return vec![a, b];
    }
    let steps = steps.max(2);
    let d = b - a;
    let (c1, c2) = if d.x.abs() >= d.y.abs() {
        (
            Point::new(a.x + d.x / 2.0, a.y),
            Point::new(b.x - d.x / 2.0, b.y),
        )
    } else {
        (
            Point::new(a.x, a.y + d.y / 2.0),
            Point::new(b.x, b.y - d.y / 2.0),
        )
    };
    (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            Point::new(
                w[0] * a.x + w[1] * c1.x + w[2] * c2.x + w[3] * b.x,
                w[0] * a.y + w[1] * c1.y + w[2] * c2.y + w[3] * b.y,
            )
        })
        .collect()
}

/// How far a marker of this kind pushes the line end back so the line does not poke through
/// the marker. Markers drawn over the line (bars, crow's feet) need no retraction.
pub fn retract(m: Marker) -> f64 {
    match m {
        Marker::Arrow => ARROW - 1.0,
        Marker::OpenArrow => 0.0,
        Marker::Circle | Marker::Cross => 9.0,
        Marker::TriangleHollow => TRIANGLE,
        Marker::DiamondFilled | Marker::DiamondHollow => DIAMOND,
        Marker::Lollipop => 2.0 * LOLLIPOP,
        Marker::CirclePlus => 2.0 * CIRCLE_PLUS,
        Marker::HalfTop | Marker::HalfBottom => ARROW - 1.0,
        Marker::None
        | Marker::StickTop
        | Marker::StickBottom
        | Marker::CrowExactlyOne
        | Marker::CrowZeroOrOne
        | Marker::CrowOneOrMore
        | Marker::CrowZeroOrMore => 0.0,
    }
}

fn path_prim(path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) -> Prim {
    Prim::Path { path, fill, stroke }
}

fn polygon(pts: &[Point]) -> BezPath {
    let mut path = BezPath::new();
    if let Some((first, rest)) = pts.split_first() {
        path.move_to(*first);
        for p in rest {
            path.line_to(*p);
        }
        path.close_path();
    }
    path
}

/// A bar across the line at `at`, `half` long on each side.
fn bar(path: &mut BezPath, at: Point, n: Vec2, half: f64) {
    path.move_to(at + n * half);
    path.line_to(at - n * half);
}

/// A circle outline, filled with `fill` so it hides the line behind it.
fn ring(center: Point, r: f64, stroke: Stroke, fill: Color) -> Prim {
    path_prim(
        Circle::new(center, r).to_path(0.1),
        Some(fill),
        Some(stroke),
    )
}

/// The marker at `tip`, pointing along `dir` (from the line toward the tip).
///
/// `stroke` colours outlines and filled shapes, `fill` is what hollow shapes are filled with
/// (normally the page or node background) and `width` is the outline width. A zero or
/// non-finite `dir` or `tip` yields nothing.
pub fn marker_prims(
    m: Marker,
    tip: Point,
    dir: Vec2,
    stroke: Color,
    fill: Color,
    width: f64,
) -> Vec<Prim> {
    let Some(d) = unit(dir) else {
        return Vec::new();
    };
    if !finite(tip) {
        return Vec::new();
    }
    let n = Vec2::new(-d.y, d.x);
    let st = Stroke {
        color: stroke,
        width,
        dash: None,
    };
    match m {
        Marker::None => Vec::new(),
        Marker::Arrow => {
            let base = tip - d * ARROW;
            let path = polygon(&[tip, base + n * (ARROW * 0.4), base - n * (ARROW * 0.4)]);
            vec![path_prim(path, Some(stroke), Some(st))]
        }
        Marker::OpenArrow => {
            let base = tip - d * ARROW;
            let mut path = BezPath::new();
            path.move_to(base + n * (ARROW * 0.4));
            path.line_to(tip);
            path.line_to(base - n * (ARROW * 0.4));
            vec![path_prim(path, None, Some(st))]
        }
        Marker::HalfTop | Marker::HalfBottom | Marker::StickTop | Marker::StickBottom => {
            // `n` points to the right of travel on screen (y down); top is the left side.
            let side = if matches!(m, Marker::HalfTop | Marker::StickTop) {
                -n
            } else {
                n
            };
            let base = tip - d * ARROW;
            let wing = base + side * (ARROW * 0.4);
            if matches!(m, Marker::HalfTop | Marker::HalfBottom) {
                vec![path_prim(
                    polygon(&[tip, wing, base]),
                    Some(stroke),
                    Some(st),
                )]
            } else {
                let mut path = BezPath::new();
                path.move_to(wing);
                path.line_to(tip);
                vec![path_prim(path, None, Some(st))]
            }
        }
        Marker::Circle => {
            let c = Circle::new(tip - d * 5.0, 4.5);
            vec![path_prim(c.to_path(0.1), Some(stroke), None)]
        }
        Marker::Cross => {
            let c = tip - d * 5.0;
            let mut path = BezPath::new();
            for s in [1.0, -1.0] {
                path.move_to(c + (d + n * s) * 4.0);
                path.line_to(c - (d + n * s) * 4.0);
            }
            vec![path_prim(path, None, Some(st))]
        }
        Marker::TriangleHollow => {
            let base = tip - d * TRIANGLE;
            let path = polygon(&[
                tip,
                base + n * (TRIANGLE * 0.5),
                base - n * (TRIANGLE * 0.5),
            ]);
            vec![path_prim(path, Some(fill), Some(st))]
        }
        Marker::DiamondFilled | Marker::DiamondHollow => {
            let mid = tip - d * (DIAMOND / 2.0);
            let path = polygon(&[
                tip,
                mid + n * (DIAMOND * 0.3),
                tip - d * DIAMOND,
                mid - n * (DIAMOND * 0.3),
            ]);
            let inside = if m == Marker::DiamondFilled {
                stroke
            } else {
                fill
            };
            vec![path_prim(path, Some(inside), Some(st))]
        }
        Marker::Lollipop => vec![ring(tip - d * LOLLIPOP, LOLLIPOP, st, fill)],
        Marker::CirclePlus => {
            let c = tip - d * CIRCLE_PLUS;
            let mut cross = BezPath::new();
            cross.move_to(c - d * CIRCLE_PLUS);
            cross.line_to(c + d * CIRCLE_PLUS);
            cross.move_to(c - n * CIRCLE_PLUS);
            cross.line_to(c + n * CIRCLE_PLUS);
            vec![
                ring(c, CIRCLE_PLUS, st, fill),
                path_prim(cross, None, Some(st)),
            ]
        }
        Marker::CrowExactlyOne => {
            let mut path = BezPath::new();
            bar(&mut path, tip - d * 6.0, n, CROW_SPREAD);
            bar(&mut path, tip - d * 11.0, n, CROW_SPREAD);
            vec![path_prim(path, None, Some(st))]
        }
        Marker::CrowZeroOrOne => {
            let mut path = BezPath::new();
            bar(&mut path, tip - d * 6.0, n, CROW_SPREAD);
            vec![
                path_prim(path, None, Some(st)),
                ring(tip - d * (12.0 + ZERO), ZERO, st, fill),
            ]
        }
        Marker::CrowOneOrMore | Marker::CrowZeroOrMore => {
            let mut path = BezPath::new();
            let root = tip - d * CROW;
            path.move_to(root);
            path.line_to(tip + n * CROW_SPREAD);
            path.move_to(root);
            path.line_to(tip - n * CROW_SPREAD);
            path.move_to(root);
            path.line_to(tip);
            let mut out = vec![path_prim(path, None, Some(st))];
            if m == Marker::CrowOneOrMore {
                let mut b = BezPath::new();
                bar(&mut b, tip - d * (CROW + 5.0), n, CROW_SPREAD);
                out.push(path_prim(b, None, Some(st)));
            } else {
                out.push(ring(tip - d * (CROW + 3.0 + ZERO), ZERO, st, fill));
            }
            out
        }
    }
}

/// Primitives for one edge: the line, then the end marker and the start marker.
///
/// The line is retracted at each end by [`retract`] (never more than 90 % of the end segment),
/// drawn with `stroke` and rounded corners of `radius`; `fill` is the background hollow
/// markers are filled with. Fewer than two points give nothing.
pub fn edge_prims(
    route: &[Point],
    stroke: Stroke,
    start: Marker,
    end: Marker,
    radius: f64,
    fill: Color,
) -> Vec<Prim> {
    if route.len() < 2 || !route.iter().copied().all(finite) {
        return Vec::new();
    }
    let mut pts = route.to_vec();
    let last = pts.len() - 1;
    let end_dir = pts[last] - pts[last - 1];
    let start_dir = pts[0] - pts[1];
    if let Some(d) = unit(end_dir) {
        let r = retract(end).min(end_dir.hypot() * 0.9);
        pts[last] -= d * r;
    }
    if let Some(d) = unit(start_dir) {
        let room = start_dir.hypot() * 0.9;
        pts[0] -= d * retract(start).min(room);
    }
    let mut out = vec![path_prim(
        rounded_polyline(&pts, radius),
        None,
        Some(stroke),
    )];
    out.extend(marker_prims(
        end,
        route[last],
        route[last] - route[last - 1],
        stroke.color,
        fill,
        stroke.width,
    ));
    out.extend(marker_prims(
        start,
        route[0],
        route[0] - route[1],
        stroke.color,
        fill,
        stroke.width,
    ));
    out
}

/// Where to put a label near one end of an edge, for example a cardinality.
///
/// The point lies `offset` px along the route from its start (`at_start`) or its end, clamped
/// to the route, and is moved `offset / 2` to the left of the direction of travel away from that
/// end, so the label clears the line. An empty route gives the origin and a one-point route
/// that point.
pub fn end_label_pos(route: &[Point], at_start: bool, offset: f64) -> Point {
    let pts: Vec<Point> = if at_start {
        route.to_vec()
    } else {
        route.iter().rev().copied().collect()
    };
    let Some(&first) = pts.first() else {
        return Point::ORIGIN;
    };
    let offset = if offset.is_finite() {
        offset.max(0.0)
    } else {
        0.0
    };
    let mut remaining = offset;
    let mut dir = Vec2::ZERO;
    let mut at = first;
    for w in pts.windows(2) {
        let seg = w[1] - w[0];
        let len = seg.hypot();
        let Some(d) = unit(seg) else { continue };
        dir = d;
        if remaining <= len {
            at = w[0] + d * remaining;
            break;
        }
        remaining -= len;
        at = w[1];
    }
    // Left of the direction of travel in screen coordinates (y down) is (dir.y, -dir.x).
    at + Vec2::new(dir.y, -dir.x) * (offset / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Marker; 18] = [
        Marker::HalfTop,
        Marker::HalfBottom,
        Marker::StickTop,
        Marker::StickBottom,
        Marker::None,
        Marker::Arrow,
        Marker::OpenArrow,
        Marker::Circle,
        Marker::Cross,
        Marker::TriangleHollow,
        Marker::DiamondFilled,
        Marker::DiamondHollow,
        Marker::Lollipop,
        Marker::CirclePlus,
        Marker::CrowExactlyOne,
        Marker::CrowZeroOrOne,
        Marker::CrowOneOrMore,
        Marker::CrowZeroOrMore,
    ];
    const BLACK: Color = Color(0, 0, 0, 255);
    const WHITE: Color = Color(255, 255, 255, 255);

    fn finite_prim(p: &Prim) -> bool {
        match p {
            Prim::Path { path, .. } => {
                let b = path.bounding_box();
                [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())
            }
            _ => true,
        }
    }

    #[test]
    fn rounds_corners_without_nans() {
        let pts = [
            Point::new(0.0, 0.0),
            Point::new(100.0, 0.0),
            Point::new(100.0, 100.0),
        ];
        let p = rounded_polyline(&pts, 5.0);
        let b = p.bounding_box();
        assert!(b.x1 <= 100.0 + 1e-9 && b.y1 <= 100.0 + 1e-9);
        assert!(rounded_polyline(&pts[..1], 5.0).elements().is_empty());
        // Zero-length segments and collinear points do not panic or produce NaN.
        let degenerate = [
            Point::ORIGIN,
            Point::ORIGIN,
            Point::new(1.0, 0.0),
            Point::new(2.0, 0.0),
        ];
        let b = rounded_polyline(&degenerate, 5.0).bounding_box();
        assert!(b.x1.is_finite());
    }

    #[test]
    fn every_marker_is_finite_and_non_empty_except_none() {
        for m in ALL {
            for dir in [
                Vec2::new(1.0, 0.0),
                Vec2::new(-0.3, 2.0),
                Vec2::new(0.0, -1.0),
            ] {
                let prims = marker_prims(m, Point::new(10.0, 20.0), dir, BLACK, WHITE, 1.5);
                assert_eq!(prims.is_empty(), m == Marker::None, "{m:?}");
                assert!(prims.iter().all(finite_prim), "{m:?}");
            }
            assert!(marker_prims(m, Point::ORIGIN, Vec2::ZERO, BLACK, WHITE, 1.0).is_empty());
            let nan = Point::new(f64::NAN, 0.0);
            assert!(marker_prims(m, nan, Vec2::new(1.0, 0.0), BLACK, WHITE, 1.0).is_empty());
            assert!(retract(m).is_finite() && retract(m) >= 0.0);
        }
    }

    #[test]
    fn half_arrows_sit_on_their_side_of_the_travel_direction() {
        let bounds = |m, dir| {
            let prims = marker_prims(m, Point::ORIGIN, dir, BLACK, WHITE, 1.0);
            let Prim::Path { path, .. } = &prims[0] else {
                panic!("path")
            };
            path.bounding_box()
        };
        // Travelling right on screen (y down): top is up (negative y), bottom is down.
        let right = Vec2::new(1.0, 0.0);
        for m in [Marker::HalfTop, Marker::StickTop] {
            let b = bounds(m, right);
            assert!(b.y0 < -1.0 && b.y1.abs() < 1e-9, "{m:?} {b:?}");
        }
        for m in [Marker::HalfBottom, Marker::StickBottom] {
            let b = bounds(m, right);
            assert!(b.y1 > 1.0 && b.y0.abs() < 1e-9, "{m:?} {b:?}");
        }
        // Travelling left, the marker turns with the line: top is down on screen.
        assert!(bounds(Marker::HalfTop, Vec2::new(-1.0, 0.0)).y1 > 1.0);
        // The half head is filled, the stick is not, and only the head retracts the line.
        let head = marker_prims(Marker::HalfTop, Point::ORIGIN, right, BLACK, WHITE, 1.0);
        assert!(matches!(&head[0], Prim::Path { fill: Some(_), .. }));
        let stick = marker_prims(Marker::StickTop, Point::ORIGIN, right, BLACK, WHITE, 1.0);
        assert!(matches!(&stick[0], Prim::Path { fill: None, .. }));
        assert!(retract(Marker::HalfBottom) > 0.0 && retract(Marker::StickBottom) == 0.0);
    }

    #[test]
    fn hollow_markers_use_the_background_fill() {
        let right = Vec2::new(1.0, 0.0);
        let tri = marker_prims(
            Marker::TriangleHollow,
            Point::ORIGIN,
            right,
            BLACK,
            WHITE,
            1.0,
        );
        assert!(matches!(&tri[0], Prim::Path { fill: Some(f), .. } if *f == WHITE));
        let dia = marker_prims(
            Marker::DiamondFilled,
            Point::ORIGIN,
            right,
            BLACK,
            WHITE,
            1.0,
        );
        assert!(matches!(&dia[0], Prim::Path { fill: Some(f), .. } if *f == BLACK));
    }

    #[test]
    fn edge_is_line_then_markers() {
        let st = Stroke {
            color: BLACK,
            width: 2.0,
            dash: None,
        };
        let route = [Point::new(0.0, 0.0), Point::new(100.0, 0.0)];
        let prims = edge_prims(&route, st, Marker::DiamondFilled, Marker::Arrow, 4.0, WHITE);
        assert_eq!(prims.len(), 3);
        let Prim::Path { path, .. } = &prims[0] else {
            panic!("line first")
        };
        let b = path.bounding_box();
        assert!((b.x0 - DIAMOND).abs() < 1e-9 && (b.x1 - (100.0 - (ARROW - 1.0))).abs() < 1e-9);
        assert!(edge_prims(&route[..1], st, Marker::None, Marker::None, 4.0, WHITE).is_empty());
        let short = [Point::ORIGIN, Point::new(3.0, 0.0)];
        let prims = edge_prims(
            &short,
            st,
            Marker::DiamondHollow,
            Marker::DiamondHollow,
            4.0,
            WHITE,
        );
        assert!(prims.iter().all(finite_prim));
    }

    #[test]
    fn end_labels_sit_near_their_end() {
        let route = [
            Point::new(0.0, 0.0),
            Point::new(100.0, 0.0),
            Point::new(100.0, 100.0),
        ];
        let s = end_label_pos(&route, true, 20.0);
        assert!((s.x - 20.0).abs() < 1e-9 && s.y < 0.0);
        let e = end_label_pos(&route, false, 20.0);
        assert!((e.y - 80.0).abs() < 1e-9);
        assert!((e.x - 100.0).abs() > 1.0);
        let far = end_label_pos(&route, true, 1e9);
        assert!(far.x.is_finite() && far.y.is_finite());
        assert_eq!(end_label_pos(&[], true, 5.0), Point::ORIGIN);
        assert_eq!(end_label_pos(&route[..1], false, 5.0), route[0]);
        assert!(end_label_pos(&route, true, f64::NAN).x.is_finite());
    }
}

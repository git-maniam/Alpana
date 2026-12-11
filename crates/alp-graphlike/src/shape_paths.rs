//! Geometry of the flowchart shapes: node sizes, outlines and label rectangles for every
//! [`ShapeGeom`]. Pure functions over `kurbo`; the scene builder turns the paths into draw
//! commands. The complex shapes live in `shape_paths_extra`.

use std::f64::consts::FRAC_1_SQRT_2;

use kurbo::{Arc, BezPath, Ellipse, Rect, RoundedRect, Shape, Size};

use super::shape_paths_extra as extra;
use super::shapes::ShapeGeom;

/// Paths of one shape. Every path is closed unless it is a `details` line.
#[derive(Debug, Clone, Default)]
pub struct ShapeOutline {
    /// Closed main outline (fill and stroke).
    pub outline: BezPath,
    /// Extra stroked-only lines (inner bars, folds, tab lines, bolt, window panes); may be open.
    pub details: Vec<BezPath>,
    /// Extra closed sub-shapes filled with the stroke colour or a light tint.
    pub accents: Vec<BezPath>,
}

impl ShapeOutline {
    pub(super) fn plain(outline: BezPath) -> Self {
        Self {
            outline,
            details: Vec::new(),
            accents: Vec::new(),
        }
    }
    pub(super) fn with_details(outline: BezPath, details: Vec<BezPath>) -> Self {
        Self {
            outline,
            details,
            accents: Vec::new(),
        }
    }
}

// ---- helpers shared with `shape_paths_extra` ------------------------------------------------

pub(super) fn fin(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0e6)
    } else {
        0.0
    }
}

/// Closed polygon through `pts`.
pub(super) fn poly(pts: &[(f64, f64)]) -> BezPath {
    let mut p = open(pts);
    p.close_path();
    p
}

/// Open polyline through `pts`.
pub(super) fn open(pts: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, &pt) in pts.iter().enumerate() {
        if i == 0 {
            p.move_to(pt);
        } else {
            p.line_to(pt);
        }
    }
    p
}

/// Append an elliptical arc (screen angles, y down) joined to the current point by a line.
pub(super) fn arc(p: &mut BezPath, c: (f64, f64), r: (f64, f64), start: f64, sweep: f64) {
    let a = Arc::new(c, r, start, sweep, 0.0);
    let s = (c.0 + r.0 * start.cos(), c.1 + r.1 * start.sin());
    if p.elements().is_empty() {
        p.move_to(s);
    } else {
        p.line_to(s);
    }
    p.extend(a.append_iter(0.1));
}

/// Open arc as its own path.
pub(super) fn arc_path(c: (f64, f64), r: (f64, f64), start: f64, sweep: f64) -> BezPath {
    let mut p = BezPath::new();
    arc(&mut p, c, r, start, sweep);
    p
}

pub(super) fn ellipse_path(r: Rect) -> BezPath {
    Ellipse::from_rect(r).to_path(0.1)
}

pub(super) fn rrect_path(r: Rect, rad: f64) -> BezPath {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    RoundedRect::from_rect(r, rad).to_path(0.1)
}

/// Append an S-shaped wave from `(x0, y)` to `(x1, y)`; a positive `amp` dips down first.
/// The curve stays within `0.75 * amp` of `y`, its control points within `amp`.
pub(super) fn wave_to(p: &mut BezPath, x0: f64, x1: f64, y: f64, amp: f64) {
    let (xm, k) = ((x0 + x1) / 2.0, (x1 - x0) / 6.0);
    p.line_to((x0, y));
    p.curve_to((x0 + k, y + amp), (xm - k, y + amp), (xm, y));
    p.curve_to((xm + k, y - amp), (x1 - k, y - amp), (x1, y));
}

pub(super) fn cyl_ry(r: Rect) -> f64 {
    (r.height() * 0.15).min(r.width() * 0.15).min(10.0)
}
pub(super) fn hcyl_rx(r: Rect) -> f64 {
    (r.width() * 0.15).min(r.height() * 0.15).min(10.0)
}
pub(super) fn wave_amp(r: Rect) -> f64 {
    (r.height() * 0.1).min(8.0)
}
pub(super) fn brace_w(r: Rect) -> f64 {
    (r.width() * 0.15).min(12.0)
}
pub(super) fn bar_h(r: Rect) -> f64 {
    (r.height() * 0.25).min(20.0)
}
pub(super) fn tab_h(r: Rect) -> f64 {
    (r.height() * 0.2).min(12.0)
}
pub(super) fn stack_off(r: Rect) -> f64 {
    (r.width().min(r.height()) / 12.0).min(5.0)
}
fn skew(r: Rect) -> f64 {
    (r.height() * 0.3).min(r.width() / 4.0)
}
fn side_bar(r: Rect) -> f64 {
    (r.width() * 0.1).min(8.0)
}

fn sanitize(r: Rect) -> Rect {
    let r = r.abs();
    if !(r.x0.is_finite() && r.y0.is_finite() && r.x1.is_finite() && r.y1.is_finite()) {
        return Rect::new(0.0, 0.0, 1.0, 1.0);
    }
    Rect::new(
        r.x0,
        r.y0,
        r.x0 + r.width().max(1.0),
        r.y0 + r.height().max(1.0),
    )
}

// ---- public API -----------------------------------------------------------------------------

/// Smallest node size for a label whose laid-out text is `text`.
pub fn node_size(geom: ShapeGeom, text: Size) -> Size {
    use ShapeGeom as G;
    let (tw, th) = (fin(text.width), fin(text.height));
    let (bw, bh) = ((tw + 30.0).max(40.0), (th + 20.0).max(30.0));
    let circle = |extra: f64| {
        let d = (tw.max(th) + 30.0).max(30.0) + extra;
        (d, d)
    };
    let (w, h) = match geom {
        G::Rect | G::RoundedRect | G::NotchedRect | G::NotchedPentagon | G::DataStore => (bw, bh),
        G::Stadium => (bw + bh * 0.5, bh),
        G::FramedRect => (bw + 16.0, bh),
        G::LinedRect => (bw + 8.0, bh),
        G::Cylinder => (bw, th + 50.0),
        G::LinedCylinder => (bw, th + 60.0),
        G::HorizontalCylinder => (bw + 30.0, bh),
        G::Circle => circle(0.0),
        G::DoubleCircle => circle(10.0),
        G::Odd => (bw + 15.0, bh),
        G::Diamond => {
            let w = tw + th + 30.0;
            (w, (w * 0.6).max(th + 30.0))
        }
        G::Hexagon => (bw + bh * 0.5, bh),
        G::LeanRight | G::LeanLeft | G::TrapezoidBase | G::TrapezoidTop => (bw + bh * 0.6, bh),
        G::Text => (tw + 20.0, th + 10.0),
        G::SmallCircle | G::FramedCircle | G::FilledCircle => (14.0, 14.0),
        G::CrossedCircle => (30.0, 30.0),
        G::Fork => (70.0, 10.0),
        G::Hourglass => (bw, (th * 2.0 + 20.0).max(40.0)),
        G::BraceLeft | G::BraceRight => (bw + 12.0, bh),
        G::BracesBoth => (bw + 24.0, bh),
        G::Bolt => (((tw + 10.0) / 0.6).max(40.0), ((th + 10.0) / 0.4).max(40.0)),
        G::Document | G::TaggedDocument => (bw, th + 36.0),
        G::LinedDocument => (bw + 8.0, th + 36.0),
        G::Delay => (bw + bh * 0.25, bh),
        G::CurvedTrapezoid => (bw + 15.0 + bh * 0.3, bh),
        G::DividedRect => (bw, bh / 0.8),
        G::Triangle | G::FlippedTriangle => (
            ((tw + 10.0) * 2.0).max(50.0),
            ((th + 10.0) / 0.55).max(40.0),
        ),
        G::WindowPane => (bw + 10.0, bh + 10.0),
        G::SlopedRect => (bw, bh + 15.0),
        G::StackedDocument => (bw + 10.0, th + 46.0),
        G::StackedRect => (bw + 10.0, bh + 10.0),
        G::Flag => (bw, th + 36.0),
        G::BowRect => (bw + 20.0, bh),
        G::TaggedRect => (bw, bh),
        // Mermaid: core box (tw + 10 * pad/2) x (th + 8 * pad/2); the cusps add 25 %.
        G::Bang => (
            (tw + 75.0) * extra::BANG_GROW,
            (th + 60.0) * extra::BANG_GROW,
        ),
        G::Cloud => (((tw + 20.0) / 0.6).max(60.0), ((th + 16.0) / 0.6).max(45.0)),
        G::Browser | G::Console => (bw, bh + 20.0),
        G::Bucket => (bw + 20.0, bh + 30.0),
        G::Folder => (bw, bh + 12.0),
        G::Person => (bw, bh + 30.0),
        G::Icon => (48.0, 48.0),
        G::Image => (64.0, 64.0),
    };
    Size::new(w.clamp(1.0, 4.0e6), h.clamp(1.0, 4.0e6))
}

/// Outline of `geom` fitted into `rect`. The outline and the accents are always closed paths.
pub fn outline(geom: ShapeGeom, rect: Rect) -> ShapeOutline {
    let mut o = outline_raw(geom, rect);
    for p in std::iter::once(&mut o.outline).chain(o.accents.iter_mut()) {
        if !matches!(p.elements().last(), Some(kurbo::PathEl::ClosePath)) {
            p.close_path();
        }
    }
    o
}

fn outline_raw(geom: ShapeGeom, rect: Rect) -> ShapeOutline {
    use ShapeGeom as G;
    let r = sanitize(rect);
    let (l, t, rt, b) = (r.x0, r.y0, r.x1, r.y1);
    let (w, h, cx, cy) = (r.width(), r.height(), r.center().x, r.center().y);
    let ring = |k: f64| {
        let (dx, dy) = (w * k / 2.0, h * k / 2.0);
        ellipse_path(Rect::new(cx - dx, cy - dy, cx + dx, cy + dy))
    };
    match geom {
        G::Rect | G::Text | G::Fork | G::DataStore => ShapeOutline::plain(r.to_path(0.1)),
        G::RoundedRect => ShapeOutline::plain(rrect_path(r, 5.0)),
        G::Icon => ShapeOutline::plain(rrect_path(r, 5.0)),
        G::Image => ShapeOutline::plain(r.to_path(0.1)),
        G::Stadium => ShapeOutline::plain(rrect_path(r, h / 2.0)),
        G::FramedRect => {
            let s = side_bar(r);
            let bars = vec![
                open(&[(l + s, t), (l + s, b)]),
                open(&[(rt - s, t), (rt - s, b)]),
            ];
            ShapeOutline::with_details(r.to_path(0.1), bars)
        }
        G::LinedRect => {
            let s = side_bar(r);
            ShapeOutline::with_details(r.to_path(0.1), vec![open(&[(l + s, t), (l + s, b)])])
        }
        G::Circle => ShapeOutline::plain(ellipse_path(r)),
        G::DoubleCircle => {
            let inset = 5.0_f64.min(w.min(h) * 0.2);
            let inner = Rect::new(l + inset, t + inset, rt - inset, b - inset);
            ShapeOutline::with_details(ellipse_path(r), vec![ellipse_path(inner)])
        }
        G::SmallCircle | G::FilledCircle => {
            let mut o = ShapeOutline::plain(ellipse_path(r));
            o.accents.push(ellipse_path(r));
            o
        }
        G::FramedCircle => {
            let mut o = ShapeOutline::plain(ellipse_path(r));
            o.accents.push(ring(0.55));
            o
        }
        G::CrossedCircle => {
            let (dx, dy) = (w / 2.0 * FRAC_1_SQRT_2, h / 2.0 * FRAC_1_SQRT_2);
            let lines = vec![
                open(&[(cx - dx, cy - dy), (cx + dx, cy + dy)]),
                open(&[(cx - dx, cy + dy), (cx + dx, cy - dy)]),
            ];
            ShapeOutline::with_details(ellipse_path(r), lines)
        }
        G::Odd => {
            let n = (h / 2.0).min(w * 0.25);
            ShapeOutline::plain(poly(&[(l, t), (rt, t), (rt, b), (l, b), (l + n, cy)]))
        }
        G::Diamond => ShapeOutline::plain(poly(&[(cx, t), (rt, cy), (cx, b), (l, cy)])),
        G::Hexagon => {
            let i = (h / 4.0).min(w / 4.0);
            ShapeOutline::plain(poly(&[
                (l + i, t),
                (rt - i, t),
                (rt, cy),
                (rt - i, b),
                (l + i, b),
                (l, cy),
            ]))
        }
        G::LeanRight => {
            let s = skew(r);
            ShapeOutline::plain(poly(&[(l + s, t), (rt, t), (rt - s, b), (l, b)]))
        }
        G::LeanLeft => {
            let s = skew(r);
            ShapeOutline::plain(poly(&[(l, t), (rt - s, t), (rt, b), (l + s, b)]))
        }
        G::TrapezoidBase => {
            let s = skew(r);
            ShapeOutline::plain(poly(&[(l + s, t), (rt - s, t), (rt, b), (l, b)]))
        }
        G::TrapezoidTop => {
            let s = skew(r);
            ShapeOutline::plain(poly(&[(l, t), (rt, t), (rt - s, b), (l + s, b)]))
        }
        G::NotchedRect => {
            let c = 12.0_f64.min(w / 4.0).min(h / 2.0);
            ShapeOutline::plain(poly(&[(l + c, t), (rt, t), (rt, b), (l, b), (l, t + c)]))
        }
        G::NotchedPentagon => {
            let c = 12.0_f64.min(w / 4.0).min(h / 2.0);
            ShapeOutline::plain(poly(&[
                (l + c, t),
                (rt - c, t),
                (rt, t + c),
                (rt, b),
                (l, b),
                (l, t + c),
            ]))
        }
        G::Hourglass => ShapeOutline::plain(poly(&[(l, t), (rt, t), (l, b), (rt, b)])),
        G::Delay => {
            let rad = (h / 2.0).min(w / 2.0);
            let mut p = BezPath::new();
            p.move_to((l, t));
            arc(
                &mut p,
                (rt - rad, cy),
                (rad, h / 2.0),
                -std::f64::consts::FRAC_PI_2,
                std::f64::consts::PI,
            );
            p.line_to((l, b));
            p.close_path();
            ShapeOutline::plain(p)
        }
        G::DividedRect => {
            let y = t + h * 0.2;
            ShapeOutline::with_details(r.to_path(0.1), vec![open(&[(l, y), (rt, y)])])
        }
        G::Triangle => ShapeOutline::plain(poly(&[(cx, t), (rt, b), (l, b)])),
        G::FlippedTriangle => ShapeOutline::plain(poly(&[(l, t), (rt, t), (cx, b)])),
        G::WindowPane => {
            let (x, y) = ((w * 0.15).min(10.0), (h * 0.2).min(10.0));
            let lines = vec![
                open(&[(l + x, t), (l + x, b)]),
                open(&[(l, t + y), (rt, t + y)]),
            ];
            ShapeOutline::with_details(r.to_path(0.1), lines)
        }
        G::SlopedRect => {
            let s = (h * 0.25).min(15.0);
            ShapeOutline::plain(poly(&[(l, t + s), (rt, t), (rt, b), (l, b)]))
        }
        G::TaggedRect => {
            let g = (w.min(h) * 0.25).min(12.0);
            let mut o = ShapeOutline::plain(r.to_path(0.1));
            o.accents.push(poly(&[(rt - g, b), (rt, b - g), (rt, b)]));
            o
        }
        _ => extra::outline_extra(geom, r),
    }
}

/// Rectangle inside the outline where the label is centred.
pub fn label_rect(geom: ShapeGeom, rect: Rect) -> Rect {
    use ShapeGeom as G;
    let r = sanitize(rect);
    let (l, t, rt, b) = (r.x0, r.y0, r.x1, r.y1);
    let (w, h) = (r.width(), r.height());
    let frac = |kx: f64, ky: f64| {
        let c = r.center();
        Rect::new(
            c.x - w * kx / 2.0,
            c.y - h * ky / 2.0,
            c.x + w * kx / 2.0,
            c.y + h * ky / 2.0,
        )
    };
    match geom {
        G::Cylinder => Rect::new(l, t + 2.0 * cyl_ry(r), rt, b - cyl_ry(r)),
        G::LinedCylinder => Rect::new(l, t + 3.0 * cyl_ry(r), rt, b - cyl_ry(r)),
        G::HorizontalCylinder => Rect::new(l + 2.0 * hcyl_rx(r), t, rt - hcyl_rx(r), b),
        G::Circle | G::DoubleCircle | G::CrossedCircle => frac(FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        G::SmallCircle | G::FramedCircle | G::FilledCircle | G::Fork => frac(0.5, 0.5),
        G::Diamond => frac(0.5, 0.5),
        G::Hourglass => frac(0.5, 0.5),
        G::Hexagon | G::Stadium | G::Odd => frac(0.8, 1.0),
        G::Triangle => Rect::new(l + w * 0.25, t + h * 0.45, rt - w * 0.25, b),
        G::FlippedTriangle => Rect::new(l + w * 0.25, t, rt - w * 0.25, t + h * 0.55),
        G::Bolt => frac(0.6, 0.4),
        G::Bang => {
            // The label is centred in the core box, with Mermaid's padding (37.5 x 30) around it.
            let core = extra::bang_core(r);
            let (dx, dy) = (
                (core.width() * 0.3).min(37.5),
                (core.height() * 0.3).min(30.0),
            );
            Rect::new(core.x0 + dx, core.y0 + dy, core.x1 - dx, core.y1 - dy)
        }
        G::Cloud => frac(0.6, 0.6),
        G::BraceLeft => Rect::new(l + brace_w(r), t, rt, b),
        G::BraceRight => Rect::new(l, t, rt - brace_w(r), b),
        G::BracesBoth => Rect::new(l + brace_w(r), t, rt - brace_w(r), b),
        G::Document | G::LinedDocument | G::TaggedDocument => {
            Rect::new(l, t, rt, b - 2.0 * wave_amp(r))
        }
        G::StackedDocument => {
            let o = stack_off(r);
            Rect::new(l, t + 2.0 * o, rt - 2.0 * o, b - 2.0 * wave_amp(r))
        }
        G::StackedRect => {
            let o = stack_off(r);
            Rect::new(l, t + 2.0 * o, rt - 2.0 * o, b)
        }
        G::Flag => Rect::new(l, t + 2.0 * wave_amp(r), rt, b - 2.0 * wave_amp(r)),
        G::Delay => Rect::new(l, t, rt - (h / 2.0).min(w / 2.0) * 0.6, b),
        G::CurvedTrapezoid => {
            let rad = (h / 2.0).min(w * 0.25);
            Rect::new(l + (w * 0.12).min(15.0), t, rt - rad * 0.6, b)
        }
        G::DividedRect => Rect::new(l, t + h * 0.2, rt, b),
        G::WindowPane => Rect::new(l + (w * 0.15).min(10.0), t + (h * 0.2).min(10.0), rt, b),
        G::SlopedRect => Rect::new(l, t + (h * 0.25).min(15.0), rt, b),
        G::BowRect => frac(0.8, 1.0),
        G::Browser | G::Console => Rect::new(l, t + bar_h(r), rt, b),
        G::Bucket => Rect::new(
            l + (w * 0.08).min(10.0),
            t + 2.0 * cyl_ry(r),
            rt - (w * 0.08).min(10.0),
            b - cyl_ry(r),
        ),
        G::Folder => Rect::new(l, t + tab_h(r), rt, b),
        G::Person => Rect::new(l, extra::person_body_top(r), rt, b),
        G::Icon | G::Image => Rect::new(l, t + h * 0.7, rt, b),
        G::LeanRight | G::LeanLeft | G::TrapezoidBase | G::TrapezoidTop => {
            let s = skew(r);
            Rect::new(l + s, t, rt - s, b)
        }
        G::FramedRect | G::LinedRect => Rect::new(l + side_bar(r), t, rt - side_bar(r), b),
        _ => r,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use kurbo::{PathEl, Point};

    use super::super::shapes::SHAPES;
    use super::*;

    fn all_geoms() -> Vec<ShapeGeom> {
        let mut seen = HashSet::new();
        SHAPES
            .iter()
            .map(|s| s.geom)
            .filter(|g| seen.insert(*g))
            .collect()
    }

    fn rects() -> Vec<Rect> {
        vec![
            Rect::new(20.0, 30.0, 80.0, 70.0),
            Rect::new(-100.0, 5.0, 60.0, 85.0),
            Rect::new(0.0, 0.0, 10.0, 10.0),
        ]
    }

    fn finite(p: &BezPath) -> bool {
        p.elements().iter().all(|e| match *e {
            PathEl::MoveTo(a) | PathEl::LineTo(a) => a.x.is_finite() && a.y.is_finite(),
            PathEl::QuadTo(a, b) => [a, b].iter().all(|q| q.x.is_finite() && q.y.is_finite()),
            PathEl::CurveTo(a, b, c) => {
                [a, b, c].iter().all(|q| q.x.is_finite() && q.y.is_finite())
            }
            PathEl::ClosePath => true,
        })
    }

    #[test]
    fn covers_all_55_geoms() {
        assert_eq!(all_geoms().len(), 55);
    }

    #[test]
    fn outlines_fit_and_are_finite() {
        for g in all_geoms() {
            for r in rects() {
                let o = outline(g, r);
                assert!(!o.outline.elements().is_empty(), "{g:?} empty");
                assert!(
                    matches!(o.outline.elements().last(), Some(PathEl::ClosePath)),
                    "{g:?} not closed"
                );
                let slack = if matches!(g, ShapeGeom::Cloud) {
                    6.0
                } else {
                    1.0
                };
                let limit = r.inflate(slack, slack);
                let paths = std::iter::once(&o.outline)
                    .chain(&o.details)
                    .chain(&o.accents);
                for p in paths {
                    assert!(finite(p), "{g:?} {r:?} has non-finite coordinates");
                    if p.elements().is_empty() {
                        continue;
                    }
                    let bb = p.bounding_box();
                    assert!(limit.contains_rect(bb), "{g:?} {r:?}: bbox {bb:?} escapes");
                }
                for a in &o.accents {
                    assert!(
                        matches!(a.elements().last(), Some(PathEl::ClosePath)),
                        "{g:?} accent open"
                    );
                }
                let lr = label_rect(g, r);
                assert!(
                    r.inflate(1e-6, 1e-6).contains_rect(lr),
                    "{g:?} {r:?}: label {lr:?}"
                );
                assert!(
                    lr.width() >= 0.0 && lr.height() >= 0.0,
                    "{g:?} negative label"
                );
            }
        }
    }

    #[test]
    fn node_size_is_sane() {
        for g in all_geoms() {
            for t in [
                Size::ZERO,
                Size::new(40.0, 16.0),
                Size::new(500.0, 300.0),
                Size::new(f64::NAN, -3.0),
                Size::new(f64::INFINITY, 1e300),
            ] {
                let s = node_size(g, t);
                assert!(s.width.is_finite() && s.height.is_finite(), "{g:?} {t:?}");
                assert!(s.width >= 1.0 && s.height >= 1.0, "{g:?} {t:?}");
            }
        }
        assert_eq!(
            node_size(ShapeGeom::Rect, Size::ZERO),
            Size::new(40.0, 30.0)
        );
        assert_eq!(
            node_size(ShapeGeom::Rect, Size::new(100.0, 20.0)),
            Size::new(130.0, 40.0)
        );
        assert_eq!(
            node_size(ShapeGeom::Fork, Size::new(9.0, 9.0)),
            Size::new(70.0, 10.0)
        );
        assert_eq!(
            node_size(ShapeGeom::SmallCircle, Size::ZERO),
            Size::new(14.0, 14.0)
        );
        assert_eq!(
            node_size(ShapeGeom::CrossedCircle, Size::ZERO),
            Size::new(30.0, 30.0)
        );
        assert_eq!(
            node_size(ShapeGeom::Icon, Size::ZERO),
            Size::new(48.0, 48.0)
        );
        assert_eq!(
            node_size(ShapeGeom::Image, Size::ZERO),
            Size::new(64.0, 64.0)
        );
        let c = node_size(ShapeGeom::Circle, Size::new(60.0, 20.0));
        assert_eq!((c.width, c.height), (90.0, 90.0));
        let d = node_size(ShapeGeom::DoubleCircle, Size::new(60.0, 20.0));
        assert_eq!(d.width, 100.0);
    }

    #[test]
    fn rect_outline_is_the_rect() {
        let r = Rect::new(10.0, 20.0, 110.0, 70.0);
        assert_eq!(outline(ShapeGeom::Rect, r).outline.bounding_box(), r);
    }

    #[test]
    fn diamond_touches_mid_edges() {
        let r = Rect::new(0.0, 0.0, 100.0, 60.0);
        let o = outline(ShapeGeom::Diamond, r).outline;
        let pts: Vec<Point> = o
            .elements()
            .iter()
            .filter_map(|e| match *e {
                PathEl::MoveTo(p) | PathEl::LineTo(p) => Some(p),
                _ => None,
            })
            .collect();
        assert_eq!(
            pts,
            vec![
                Point::new(50.0, 0.0),
                Point::new(100.0, 30.0),
                Point::new(50.0, 60.0),
                Point::new(0.0, 30.0)
            ]
        );
    }

    #[test]
    fn bang_fits_for_all_text_sizes() {
        for tw in (0..400).step_by(3) {
            for th in (0..120).step_by(3) {
                let s = node_size(ShapeGeom::Bang, Size::new(f64::from(tw), f64::from(th)));
                let r = Rect::new(10.0, 20.0, 10.0 + s.width, 20.0 + s.height);
                let bb = outline(ShapeGeom::Bang, r).outline.bounding_box();
                assert!(
                    r.inflate(0.5, 0.5).contains_rect(bb),
                    "tw {tw} th {th}: {bb:?} escapes {r:?}"
                );
            }
        }
    }

    #[test]
    fn bang_matches_mermaid_geometry() {
        // Mermaid 12.3 for a 120 x 21 label: core 195 x 81, cusps out to 243.75 x 101.25.
        let s = node_size(ShapeGeom::Bang, Size::new(120.0, 21.0));
        assert!((s.width - 243.75).abs() < 1e-9 && (s.height - 101.25).abs() < 1e-9);
        let r = Rect::new(0.0, 0.0, s.width, s.height);
        let o = outline(ShapeGeom::Bang, r).outline;
        let bb = o.bounding_box();
        // Cusps touch the node rectangle on all four sides.
        assert!(
            (bb.x0 - r.x0).abs() < 0.5 && (bb.x1 - r.x1).abs() < 0.5,
            "{bb:?}"
        );
        assert!(
            (bb.y0 - r.y0).abs() < 0.5 && (bb.y1 - r.y1).abs() < 0.5,
            "{bb:?}"
        );
        assert!(matches!(o.elements().last(), Some(PathEl::ClosePath)));
        assert!(finite(&o));
        // The label fits inside the outline's core.
        let lr = label_rect(ShapeGeom::Bang, r);
        assert!(
            lr.width() >= 120.0 - 1e-6 && lr.height() >= 21.0 - 1e-6,
            "{lr:?}"
        );
        assert!(r.contains_rect(lr));
        assert!((lr.center().x - r.x0 - 0.1 * 195.0 - 97.5).abs() < 1e-6);
        // Every corner of the label rectangle lies inside the filled outline.
        for p in [
            Point::new(lr.x0, lr.y0),
            Point::new(lr.x1, lr.y0),
            Point::new(lr.x0, lr.y1),
            Point::new(lr.x1, lr.y1),
        ] {
            assert!(o.contains(p), "label corner {p:?} outside bang");
        }
    }

    #[test]
    fn degenerate_rects_do_not_panic() {
        for g in all_geoms() {
            for r in [
                Rect::new(0.0, 0.0, 0.0, 0.0),
                Rect::new(5.0, 5.0, 1.0, 2.0),
                Rect::new(f64::NAN, 0.0, 1.0, 1.0),
            ] {
                let _ = outline(g, r);
                let _ = label_rect(g, r);
            }
        }
    }
}

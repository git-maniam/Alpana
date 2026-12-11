//! The complex shape outlines of `shape_paths`: cylinders, documents, stacks, braces, bolt,
//! bang, cloud and the window-like shapes. Every function takes the final node rectangle.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use kurbo::{Affine, Arc, BezPath, Ellipse, ParamCurve, Point, Rect, Shape, SvgArc, Vec2};

use super::shape_paths::{
    arc, arc_path, bar_h, brace_w, cyl_ry, hcyl_rx, open, poly, rrect_path, stack_off, tab_h,
    wave_amp, wave_to, ShapeOutline,
};
use super::shapes::ShapeGeom;

fn person_head(r: Rect) -> f64 {
    (r.width() * 0.18).min(r.height() * 0.18).min(14.0)
}

/// Top edge of the person's body (below the head).
pub(super) fn person_body_top(r: Rect) -> f64 {
    (r.y0 + 2.0 * person_head(r) + 2.0).min(r.y0 + r.height() * 0.6)
}

pub(super) fn outline_extra(geom: ShapeGeom, r: Rect) -> ShapeOutline {
    use ShapeGeom as G;
    let (l, t, rt, b) = (r.x0, r.y0, r.x1, r.y1);
    let (w, h, cx, cy) = (r.width(), r.height(), r.center().x, r.center().y);
    match geom {
        G::Cylinder | G::LinedCylinder => {
            let ry = cyl_ry(r);
            let mut p = BezPath::new();
            arc(&mut p, (cx, t + ry), (w / 2.0, ry), PI, PI);
            arc(&mut p, (cx, b - ry), (w / 2.0, ry), 0.0, PI);
            p.close_path();
            let mut d = vec![arc_path((cx, t + ry), (w / 2.0, ry), 0.0, PI)];
            if geom == G::LinedCylinder {
                d.push(arc_path((cx, t + 2.0 * ry), (w / 2.0, ry), 0.0, PI));
            }
            ShapeOutline::with_details(p, d)
        }
        G::HorizontalCylinder => {
            let rx = hcyl_rx(r);
            let mut p = BezPath::new();
            arc(&mut p, (rt - rx, cy), (rx, h / 2.0), -FRAC_PI_2, PI);
            arc(&mut p, (l + rx, cy), (rx, h / 2.0), FRAC_PI_2, PI);
            p.close_path();
            ShapeOutline::with_details(
                p,
                vec![arc_path((l + rx, cy), (rx, h / 2.0), -FRAC_PI_2, PI)],
            )
        }
        G::Bucket => {
            let (ry, s) = (cyl_ry(r), (w * 0.08).min(10.0));
            let mut p = BezPath::new();
            arc(&mut p, (cx, t + ry), (w / 2.0, ry), PI, PI);
            arc(&mut p, (cx, b - ry), (w / 2.0 - s, ry), 0.0, PI);
            p.close_path();
            ShapeOutline::with_details(p, vec![arc_path((cx, t + ry), (w / 2.0, ry), 0.0, PI)])
        }
        G::Document | G::LinedDocument | G::TaggedDocument => {
            let a = wave_amp(r);
            let mut o = ShapeOutline::plain(doc_path(l, t, rt, b - a, a));
            if geom == G::LinedDocument {
                let x = (w * 0.1).min(8.0);
                o.details.push(open(&[(l + x, t), (l + x, b - a)]));
            }
            if geom == G::TaggedDocument {
                let g = (w.min(h) * 0.25).min(12.0);
                o.accents
                    .push(poly(&[(rt - g, b - a), (rt, b - a - g), (rt, b - a)]));
            }
            o
        }
        G::StackedDocument | G::StackedRect => {
            let (o, a) = (stack_off(r), wave_amp(r));
            let doc = geom == G::StackedDocument;
            let bot = if doc { b - a } else { b };
            let front = if doc {
                doc_path(l, t + 2.0 * o, rt - 2.0 * o, bot, a)
            } else {
                poly_rect(l, t + 2.0 * o, rt - 2.0 * o, b)
            };
            let layer = |k: f64| {
                open(&[
                    (l + k * o, t + (3.0 - k) * o),
                    (l + k * o, t + (2.0 - k) * o),
                    (rt - (2.0 - k) * o, t + (2.0 - k) * o),
                    (rt - (2.0 - k) * o, bot - k * o),
                ])
            };
            ShapeOutline::with_details(front, vec![layer(1.0), layer(2.0)])
        }
        G::Flag => {
            let a = wave_amp(r);
            let mut p = BezPath::new();
            p.move_to((l, t + a));
            wave_to(&mut p, l, rt, t + a, a);
            wave_to(&mut p, rt, l, b - a, -a);
            p.close_path();
            ShapeOutline::plain(p)
        }
        G::BraceLeft | G::BraceRight | G::BracesBoth => {
            let bw = brace_w(r);
            let left = brace(l, t, l + bw, b);
            let mirror = Affine::new([-1.0, 0.0, 0.0, 1.0, l + rt, 0.0]);
            let mut right = left.clone();
            right.apply_affine(mirror);
            let mut p = BezPath::new();
            if geom != G::BraceRight {
                p.extend(retrace(&left));
            }
            if geom != G::BraceLeft {
                p.extend(retrace(&right));
            }
            ShapeOutline::plain(p)
        }
        G::Bolt => {
            const U: [(f64, f64); 6] = [
                (0.65, 0.0),
                (0.15, 0.55),
                (0.45, 0.55),
                (0.35, 1.0),
                (0.85, 0.4),
                (0.55, 0.4),
            ];
            let pts: Vec<(f64, f64)> = U.iter().map(|&(x, y)| (l + x * w, t + y * h)).collect();
            ShapeOutline::plain(poly(&pts))
        }
        G::BowRect => {
            let c = (w * 0.1).min(10.0);
            let mut p = BezPath::new();
            p.move_to((l, t));
            p.line_to((rt, t));
            p.quad_to((rt - 2.0 * c, cy), (rt, b));
            p.line_to((l, b));
            p.quad_to((l + 2.0 * c, cy), (l, t));
            p.close_path();
            ShapeOutline::plain(p)
        }
        G::CurvedTrapezoid => {
            let (c, rad) = ((w * 0.12).min(15.0), (h / 2.0).min(w * 0.25));
            let mut p = BezPath::new();
            p.move_to((l + c, t));
            arc(&mut p, (rt - rad, cy), (rad, h / 2.0), -FRAC_PI_2, PI);
            p.line_to((l + c, b));
            p.curve_to((l + c * 0.4, b - h * 0.05), (l, cy + h * 0.25), (l, cy));
            p.curve_to((l, cy - h * 0.25), (l + c * 0.4, t + h * 0.05), (l + c, t));
            p.close_path();
            ShapeOutline::plain(p)
        }
        G::Bang => ShapeOutline::plain(bang_path(r)),
        G::Cloud => ShapeOutline::plain(cloud_path(r)),
        G::Browser | G::Console => window(geom == G::Console, r),
        G::Folder => {
            let (tw, th) = ((w * 0.4).min(40.0), tab_h(r));
            let pts = [
                (l, t),
                (l + tw, t),
                (l + tw + th * 0.6, t + th),
                (rt, t + th),
                (rt, b),
                (l, b),
            ];
            ShapeOutline::plain(poly(&pts))
        }
        G::Person => {
            let (hr, by) = (person_head(r), person_body_top(r));
            let rr = (w / 2.0).min(b - by);
            let mut p = BezPath::new();
            p.move_to((l, b));
            arc(&mut p, (l + rr, by + rr), (rr, rr), PI, FRAC_PI_2);
            arc(
                &mut p,
                (rt - rr, by + rr),
                (rr, rr),
                3.0 * FRAC_PI_2,
                FRAC_PI_2,
            );
            p.line_to((rt, b));
            p.close_path();
            let mut o = ShapeOutline::plain(p);
            o.accents
                .push(Ellipse::new((cx, t + hr), (hr, hr), 0.0).to_path(0.1));
            o
        }
        _ => ShapeOutline::plain(r.to_path(0.1)),
    }
}

fn poly_rect(l: f64, t: f64, rt: f64, b: f64) -> BezPath {
    poly(&[(l, t), (rt, t), (rt, b), (l, b)])
}

/// Rectangle whose bottom edge is a wave around `yb`.
fn doc_path(l: f64, t: f64, rt: f64, yb: f64, amp: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((l, t));
    p.line_to((rt, t));
    p.line_to((rt, yb));
    wave_to(&mut p, rt, l, yb, amp);
    p.close_path();
    p
}

/// A curly brace "{" in the box, tip on the left.
fn brace(l: f64, t: f64, rt: f64, b: f64) -> BezPath {
    let (xm, cy) = ((l + rt) / 2.0, (t + b) / 2.0);
    let q = ((rt - l) / 2.0).min((b - t) / 4.0);
    let mut p = BezPath::new();
    p.move_to((rt, t));
    p.quad_to((xm, t), (xm, t + q));
    p.line_to((xm, cy - q));
    p.quad_to((xm, cy), (l, cy));
    p.quad_to((xm, cy), (xm, cy + q));
    p.line_to((xm, b - q));
    p.quad_to((xm, b), (rt, b));
    p
}

/// An open path drawn forward and back as a closed zero-area path (fill-free but closed).
fn retrace(open_path: &BezPath) -> BezPath {
    let segs: Vec<_> = open_path.segments().collect();
    let mut p = BezPath::new();
    if let Some(first) = segs.first() {
        p.move_to(first.start());
        p.extend(segs.iter().map(|s| s.as_path_el()));
        p.extend(segs.iter().rev().map(|s| s.reverse().as_path_el()));
        p.close_path();
    }
    p
}

/// Ratio of the bang's full extent to the core box Mermaid pads the label to.
pub(super) const BANG_GROW: f64 = 1.25;

/// Core box of the Mermaid 12.3 `bang` (`bang.ts`) inside the node rectangle `r`. The cusps
/// stick out of it by 0.1 (left, top) and 0.15 (right, bottom) of its size.
pub(super) fn bang_core(r: Rect) -> Rect {
    let (w0, h0) = (r.width() / BANG_GROW, r.height() / BANG_GROW);
    Rect::new(
        r.x0 + 0.1 * w0,
        r.y0 + 0.1 * h0,
        r.x0 + 1.1 * w0,
        r.y0 + 1.1 * h0,
    )
}

/// Scalloped burst of circular arcs bulging inward, the path of Mermaid's `bang.ts`.
fn bang_path(r: Rect) -> BezPath {
    let core = bang_core(r);
    let (w, h) = (core.width(), core.height());
    let rad = 0.15 * w;
    // (dx, dy, radius), walked clockwise from the core's top-left corner.
    let steps: [(f64, f64, f64); 14] = [
        (0.25 * w, -0.1 * h, rad),
        (0.25 * w, 0.0, rad),
        (0.25 * w, 0.0, rad),
        (0.25 * w, 0.1 * h, rad),
        (0.15 * w, 0.33 * h, rad),
        (0.0, 0.34 * h, rad * 0.8),
        (-0.15 * w, 0.33 * h, rad),
        (-0.25 * w, 0.15 * h, rad),
        (-0.25 * w, 0.0, rad),
        (-0.25 * w, 0.0, rad),
        (-0.25 * w, -0.15 * h, rad),
        (-0.1 * w, -0.33 * h, rad),
        (0.0, -0.34 * h, rad * 0.8),
        (0.1 * w, -0.33 * h, rad),
    ];
    let mut p = BezPath::new();
    let mut at = Point::new(core.x0, core.y0);
    p.move_to(at);
    for (dx, dy, rad) in steps {
        let to = Point::new(at.x + dx, at.y + dy);
        let svg = SvgArc {
            from: at,
            to,
            radii: Vec2::new(rad, rad),
            x_rotation: 0.0,
            large_arc: false,
            sweep: false,
        };
        match Arc::from_svg_arc(&svg) {
            Some(a) => p.extend(a.append_iter(0.1)),
            None => p.line_to(to),
        }
        at = to;
    }
    p.close_path();
    p
}

fn cloud_path(r: Rect) -> BezPath {
    const N: u32 = 8;
    let (c, rx, ry) = (r.center(), r.width() / 2.0, r.height() / 2.0);
    let at = |ang: f64, k: f64| (c.x + k * rx * ang.cos(), c.y + k * ry * ang.sin());
    let step = TAU / f64::from(N);
    let mut p = BezPath::new();
    p.move_to(at(0.0, 0.88));
    for i in 0..N {
        let a = f64::from(i) * step;
        p.quad_to(at(a + step / 2.0, 1.12), at(a + step, 0.88));
    }
    p.close_path();
    p
}

/// Browser (three dots) or console (prompt) window: title bar plus body.
fn window(console: bool, r: Rect) -> ShapeOutline {
    let (l, t, rt) = (r.x0, r.y0, r.x1);
    let bar = bar_h(r);
    let outline = if console {
        rrect_path(r, 3.0)
    } else {
        r.to_path(0.1)
    };
    let mut o = ShapeOutline::with_details(outline, vec![open(&[(l, t + bar), (rt, t + bar)])]);
    if console {
        let d = (r.width() * 0.1).min(8.0);
        let k = (bar * 0.2).min(5.0);
        o.details.push(open(&[
            (l + d, t + bar * 0.3),
            (l + d + k, t + bar * 0.5),
            (l + d, t + bar * 0.7),
        ]));
        let u = l + d + k + 3.0_f64.min(d);
        o.details
            .push(open(&[(u, t + bar * 0.7), (u + d, t + bar * 0.7)]));
    } else {
        let step = (r.width() * 0.12).min(10.0);
        let rad = (bar * 0.2).min(3.0).min(step * 0.35);
        for i in 1..=3 {
            let c = (l + step * f64::from(i), t + bar / 2.0);
            o.accents
                .push(Ellipse::new(c, (rad, rad), 0.0).to_path(0.1));
        }
    }
    o
}

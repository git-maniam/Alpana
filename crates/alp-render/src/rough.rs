//! The `handDrawn` look: [`roughen`] gives every outline a pencil wobble and a second pass, in
//! the manner of rough.js, without touching text or icons.
//!
//! The result is deterministic. Each path's jitter comes from a hash of its own geometry and the
//! diagram's `handDrawnSeed`, so the same scene always roughens the same way and panning or
//! zooming (which move the camera, not the scene) never shimmers. Jitter stays under 1.2 px, so
//! bounds grow by less than 2 px.

use kurbo::{BezPath, PathEl, Point, Shape};

use crate::{Prim, Scene};

/// Largest jitter per axis, in world units (scaled down for small shapes).
const AMPLITUDE: f64 = 0.8;
/// Preferred distance between wobble points along a long line.
const SPACING: f64 = 16.0;
/// Paths shorter than this get jitter only, no second stroke.
const MIN_DOUBLE: f64 = 12.0;

/// Roughens every outline in `scene`. A `seed` of 0 means 1 (Mermaid's `handDrawnSeed` rule).
pub fn roughen(scene: &mut Scene, seed: u64) {
    let seed = seed.max(1);
    let prims = std::mem::take(&mut scene.prims);
    scene.prims = rough_prims(prims, seed);
}

fn rough_prims(prims: Vec<Prim>, seed: u64) -> Vec<Prim> {
    let mut out = Vec::with_capacity(prims.len() * 2);
    for p in prims {
        match p {
            Prim::Path {
                path,
                fill,
                stroke: Some(stroke),
            } => {
                let h = hash_path(&path, seed);
                let first = wobble(&path, h);
                let perimeter: f64 = first.perimeter(0.5);
                out.push(Prim::Path {
                    path: first,
                    fill,
                    stroke: Some(stroke),
                });
                if perimeter >= MIN_DOUBLE {
                    out.push(Prim::Path {
                        path: wobble(&path, h ^ 0x9e37_79b9_7f4a_7c15),
                        fill: None,
                        stroke: Some(stroke),
                    });
                }
            }
            Prim::Group { clip, children } => out.push(Prim::Group {
                clip,
                children: rough_prims(children, seed),
            }),
            other => out.push(other),
        }
    }
    out
}

/// A jittered copy of `path`: straight segments between wobble points.
fn wobble(path: &BezPath, h: u64) -> BezPath {
    let mut rng = Rng(h);
    let mut out = BezPath::new();
    let mut sub: Vec<Point> = Vec::new();
    let mut closed = false;
    kurbo::flatten(path.elements().iter().copied(), 0.4, |el| match el {
        PathEl::MoveTo(p) => {
            emit(&sub, closed, &mut out, &mut rng);
            sub.clear();
            closed = false;
            sub.push(p);
        }
        PathEl::LineTo(p) => sub.push(p),
        PathEl::ClosePath => {
            closed = true;
            emit(&sub, closed, &mut out, &mut rng);
            sub.clear();
            closed = false;
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
    emit(&sub, closed, &mut out, &mut rng);
    out
}

/// Resamples one subpath (corners kept, long runs split) and writes it jittered.
fn emit(pts: &[Point], closed: bool, out: &mut BezPath, rng: &mut Rng) {
    if pts.len() < 2 {
        return;
    }
    let mut ring: Vec<Point> = pts.to_vec();
    if closed && ring.first() != ring.last() {
        ring.push(ring[0]);
    }
    let length: f64 = ring.windows(2).map(|w| w[0].distance(w[1])).sum();
    let spacing = SPACING.min(length / 8.0).max(2.0);
    // Small shapes (arrowheads, dots) wobble less so they stay recognisable.
    let amp = AMPLITUDE * (length / 60.0).clamp(0.3, 1.0);
    let mut samples = vec![ring[0]];
    for i in 1..ring.len() {
        let (a, b) = (ring[i - 1], ring[i]);
        let d = a.distance(b);
        let n = (d / spacing).floor() as usize;
        for k in 1..=n {
            let t = k as f64 / (n + 1) as f64;
            samples.push(a.lerp(b, t));
        }
        samples.push(b);
    }
    // A closed outline ends where it began so the pencil returns to the same point.
    let last = samples.len() - 1;
    let mut first_j = Point::ORIGIN;
    for (i, p) in samples.iter().enumerate() {
        let j = if closed && i == last {
            first_j
        } else {
            Point::new(p.x + rng.signed() * amp, p.y + rng.signed() * amp)
        };
        if i == 0 {
            first_j = j;
            out.move_to(j);
        } else {
            out.line_to(j);
        }
    }
    if closed {
        out.close_path();
    }
}

/// Deterministic per-path seed: FNV-1a over the quantised geometry, mixed with `seed`.
fn hash_path(path: &BezPath, seed: u64) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut feed = |v: i64| {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let q = |p: Point| {
        (
            ((p.x * 100.0).round() as i64),
            ((p.y * 100.0).round() as i64),
        )
    };
    for el in path.elements() {
        let pts: &[Point] = match el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => &[*p],
            PathEl::QuadTo(a, b) => &[*a, *b],
            PathEl::CurveTo(a, b, c) => &[*a, *b, *c],
            PathEl::ClosePath => {
                feed(-1);
                continue;
            }
        };
        for p in pts {
            let (x, y) = q(*p);
            feed(x);
            feed(y);
        }
    }
    h
}

/// splitmix64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `[-1, 1]`.
    fn signed(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Stroke};
    use kurbo::Rect;

    fn stroke() -> Stroke {
        Stroke {
            color: Color(0, 0, 0, 255),
            width: 1.0,
            dash: None,
        }
    }

    fn sample() -> Scene {
        let mut s = Scene::new();
        s.push(Prim::Path {
            path: Rect::new(10.0, 20.0, 150.0, 90.0).to_path(0.1),
            fill: Some(Color(200, 200, 255, 255)),
            stroke: Some(stroke()),
        });
        s.push(Prim::Path {
            path: kurbo::Circle::new((80.0, 50.0), 20.0).to_path(0.1),
            fill: None,
            stroke: Some(stroke()),
        });
        s.push(Prim::Text {
            center: Point::new(80.0, 50.0),
            text: "label".into(),
            size: 14.0,
            color: Color(0, 0, 0, 255),
            bold: false,
        });
        s
    }

    fn bounds(s: &Scene) -> Rect {
        s.prims
            .iter()
            .filter_map(|p| match p {
                Prim::Path { path, .. } => Some(path.bounding_box()),
                _ => None,
            })
            .reduce(|a, b| a.union(b))
            .expect("a path")
    }

    #[test]
    fn deterministic_and_seed_dependent() {
        let (mut a, mut b, mut c) = (sample(), sample(), sample());
        roughen(&mut a, 7);
        roughen(&mut b, 7);
        roughen(&mut c, 8);
        assert_eq!(a, b);
        assert_ne!(a, c);
        // A seed of 0 means 1.
        let (mut z, mut one) = (sample(), sample());
        roughen(&mut z, 0);
        roughen(&mut one, 1);
        assert_eq!(z, one);
    }

    #[test]
    fn the_same_shape_wobbles_the_same_way_everywhere() {
        // Geometry is hashed, so a path's wobble does not depend on what else is in the scene.
        let mut a = sample();
        let mut only = Scene::new();
        only.push(a.prims[0].clone());
        roughen(&mut a, 3);
        roughen(&mut only, 3);
        assert_eq!(a.prims[..2], only.prims[..2]);
    }

    #[test]
    fn bounds_stay_within_two_pixels() {
        let before = bounds(&sample());
        let mut s = sample();
        roughen(&mut s, 42);
        let after = bounds(&s);
        for (a, b) in [
            (before.x0, after.x0),
            (before.y0, after.y0),
            (before.x1, after.x1),
            (before.y1, after.y1),
        ] {
            assert!((a - b).abs() <= 2.0, "{before:?} vs {after:?}");
        }
    }

    #[test]
    fn outlines_get_a_second_stroke_and_text_is_untouched() {
        let original = sample();
        let mut s = sample();
        roughen(&mut s, 5);
        // Two paths became four (fill + outline, then the second pass of each).
        let paths = s
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Path { .. }))
            .count();
        assert_eq!(paths, 4);
        assert!(matches!(&s.prims[1], Prim::Path { fill: None, .. }));
        assert_eq!(s.prims.last(), original.prims.last());
        assert_ne!(s.prims[0], original.prims[0]);
    }

    #[test]
    fn fill_only_shapes_and_groups_are_handled() {
        let mut s = Scene::new();
        let tri = Prim::Path {
            path: Rect::new(0.0, 0.0, 8.0, 8.0).to_path(0.1),
            fill: Some(Color(0, 0, 0, 255)),
            stroke: None,
        };
        s.push(tri.clone());
        s.push(Prim::Group {
            clip: Some(Rect::new(0.0, 0.0, 50.0, 50.0)),
            children: sample().prims,
        });
        roughen(&mut s, 1);
        assert_eq!(s.prims[0], tri);
        let Prim::Group { children, clip } = &s.prims[1] else {
            panic!("group")
        };
        assert_eq!(*clip, Some(Rect::new(0.0, 0.0, 50.0, 50.0)));
        assert_eq!(children.len(), 5);
    }
}

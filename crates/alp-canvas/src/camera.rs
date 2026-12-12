//! Camera for the unbounded `f64` world plane.
//!
//! All world/screen conversions subtract the camera origin in `f64` and only then cast to `f32`
//! (camera-relative rendering, spec §8.1), so precision survives coordinates around 1e9.

use kurbo::{Point, Rect};
use serde::{Deserialize, Serialize};

/// Smallest allowed zoom factor (2 %).
pub const MIN_ZOOM: f64 = 0.02;
/// Largest allowed zoom factor (6,400 %).
pub const MAX_ZOOM: f64 = 64.0;
/// Discrete zoom steps for ⌘+ / ⌘− (spec §8.1).
pub const ZOOM_STEPS: [f64; 16] = [
    0.10, 0.25, 0.33, 0.50, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 8.0, 16.0, 32.0, 64.0,
];

/// A pan/zoom camera.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// World point shown at the viewport's top-left corner.
    pub origin: Point,
    /// Screen points per world point.
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            origin: Point::ZERO,
            zoom: 1.0,
        }
    }
}

fn clamp_zoom(z: f64) -> f64 {
    if z.is_nan() {
        1.0
    } else {
        z.clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

impl Camera {
    /// Convert a world point to viewport-relative screen coordinates.
    ///
    /// The subtraction and scaling happen in `f64`; only the small result is cast to `f32`.
    pub fn world_to_screen(&self, p: Point) -> (f32, f32) {
        (
            ((p.x - self.origin.x) * self.zoom) as f32,
            ((p.y - self.origin.y) * self.zoom) as f32,
        )
    }

    /// Convert viewport-relative screen coordinates to a world point (all in `f64`).
    pub fn screen_to_world(&self, x: f32, y: f32) -> Point {
        Point::new(
            self.origin.x + f64::from(x) / self.zoom,
            self.origin.y + f64::from(y) / self.zoom,
        )
    }

    /// Multiply the zoom by `factor`, keeping the world point under `screen` fixed.
    pub fn zoom_about(&mut self, screen: (f32, f32), factor: f64) {
        self.set_zoom_about(screen, self.zoom * factor);
    }

    /// Set the zoom (clamped), keeping the world point under `screen` fixed.
    pub fn set_zoom_about(&mut self, screen: (f32, f32), zoom: f64) {
        let new = clamp_zoom(zoom);
        // A non-finite anchor (a pointer position that is NaN or infinite) must not poison the origin.
        let screen = (
            if screen.0.is_finite() { screen.0 } else { 0.0 },
            if screen.1.is_finite() { screen.1 } else { 0.0 },
        );
        // origin' = origin + s * (1/z - 1/z'): avoids a large-magnitude intermediate.
        let k = 1.0 / self.zoom - 1.0 / new;
        self.origin.x += f64::from(screen.0) * k;
        self.origin.y += f64::from(screen.1) * k;
        self.zoom = new;
    }

    /// Pan by a screen-space delta: content follows the pointer.
    pub fn pan_by_screen(&mut self, dx: f32, dy: f32) {
        self.origin.x -= f64::from(dx) / self.zoom;
        self.origin.y -= f64::from(dy) / self.zoom;
    }

    /// Jump to the next (`up`) or previous entry of [`ZOOM_STEPS`] strictly above/below the
    /// current zoom, falling back to [`MAX_ZOOM`]/[`MIN_ZOOM`] beyond the table.
    pub fn step_zoom(&mut self, screen: (f32, f32), up: bool) {
        let z = self.zoom;
        let target = if up {
            ZOOM_STEPS
                .iter()
                .copied()
                .find(|s| *s > z * (1.0 + 1e-9))
                .unwrap_or(MAX_ZOOM)
        } else {
            ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|s| *s < z * (1.0 - 1e-9))
                .unwrap_or(MIN_ZOOM)
        };
        self.set_zoom_about(screen, target);
    }

    /// Frame `world` in a viewport of `viewport` pixels with `padding_px` on every side.
    ///
    /// The zoom is clamped to the allowed range; a degenerate (zero-size) rect keeps zoom 1.
    pub fn fit(&mut self, world: Rect, viewport: (f32, f32), padding_px: f32) {
        let world = world.abs();
        let avail_w = (f64::from(viewport.0) - 2.0 * f64::from(padding_px)).max(1.0);
        let avail_h = (f64::from(viewport.1) - 2.0 * f64::from(padding_px)).max(1.0);
        let sw = if world.width() > 0.0 {
            avail_w / world.width()
        } else {
            f64::INFINITY
        };
        let sh = if world.height() > 0.0 {
            avail_h / world.height()
        } else {
            f64::INFINITY
        };
        let s = sw.min(sh);
        self.zoom = if s.is_finite() { clamp_zoom(s) } else { 1.0 };
        let c = world.center();
        self.origin = Point::new(
            c.x - f64::from(viewport.0) / 2.0 / self.zoom,
            c.y - f64::from(viewport.1) / 2.0 / self.zoom,
        );
    }

    /// World rectangle visible in `viewport`, grown by `margin_frac` of its size on each side
    /// (0.10 for the spec's 10 % culling margin).
    pub fn visible_world(&self, viewport: (f32, f32), margin_frac: f64) -> Rect {
        let w = f64::from(viewport.0) / self.zoom;
        let h = f64::from(viewport.1) / self.zoom;
        let r = Rect::new(
            self.origin.x,
            self.origin.y,
            self.origin.x + w,
            self.origin.y + h,
        );
        r.inflate(w * margin_frac, h * margin_frac)
    }

    /// Zoom as a percentage (100.0 = actual size).
    pub fn zoom_percent(&self) -> f64 {
        self.zoom * 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn cam(ox: f64, oy: f64, z: f64) -> Camera {
        Camera {
            origin: Point::new(ox, oy),
            zoom: z,
        }
    }

    #[test]
    fn steps_up_and_down() {
        let mut c = Camera::default();
        c.step_zoom((0.0, 0.0), true);
        assert_eq!(c.zoom, 1.25);
        c.step_zoom((0.0, 0.0), false);
        c.step_zoom((0.0, 0.0), false);
        assert_eq!(c.zoom, 0.75);
        c.zoom = 0.10;
        c.step_zoom((0.0, 0.0), false);
        assert_eq!(c.zoom, MIN_ZOOM);
        c.step_zoom((0.0, 0.0), false);
        assert_eq!(c.zoom, MIN_ZOOM);
        c.zoom = 64.0;
        c.step_zoom((0.0, 0.0), true);
        assert_eq!(c.zoom, MAX_ZOOM);
    }

    #[test]
    fn fit_frames_content_with_padding() {
        let mut c = Camera::default();
        c.fit(Rect::new(0.0, 0.0, 100.0, 50.0), (296.0, 196.0), 48.0);
        assert!((c.zoom - 2.0).abs() < 1e-12);
        let (x, y) = c.world_to_screen(Point::new(0.0, 0.0));
        assert!((x - 48.0).abs() < 1e-3 && (y - 48.0).abs() < 1e-3);
        c.fit(Rect::new(5.0, 5.0, 5.0, 5.0), (100.0, 100.0), 10.0);
        assert_eq!(c.zoom, 1.0);
        c.fit(Rect::new(0.0, 0.0, 1e9, 1e9), (100.0, 100.0), 10.0);
        assert_eq!(c.zoom, MIN_ZOOM);
    }

    #[test]
    fn visible_world_margin() {
        let v = cam(10.0, 20.0, 2.0).visible_world((200.0, 100.0), 0.1);
        assert!((v.x0 - (10.0 - 10.0)).abs() < 1e-9 && (v.x1 - (110.0 + 10.0)).abs() < 1e-9);
        assert!((v.y0 - (20.0 - 5.0)).abs() < 1e-9 && (v.y1 - (70.0 + 5.0)).abs() < 1e-9);
    }

    #[test]
    fn pan_moves_content_with_pointer() {
        let mut c = Camera::default();
        let p = Point::new(30.0, 40.0);
        let before = c.world_to_screen(p);
        c.pan_by_screen(15.0, -5.0);
        let after = c.world_to_screen(p);
        assert!(
            (after.0 - before.0 - 15.0).abs() < 1e-4 && (after.1 - before.1 + 5.0).abs() < 1e-4
        );
    }

    #[test]
    fn camera_relative_precision_at_1e9() {
        let c = cam(1.0e9 - 100.0, -1.0e9 - 100.0, 1.0);
        let a = c.world_to_screen(Point::new(1.0e9, -1.0e9));
        let b = c.world_to_screen(Point::new(1.0e9 + 1.0, -1.0e9 + 1.0));
        assert!((b.0 - a.0 - 1.0).abs() < 1e-4, "{a:?} {b:?}");
        assert!((b.1 - a.1 - 1.0).abs() < 1e-4);
    }

    proptest! {
        #[test]
        fn screen_world_round_trip(
            ox in -1.0e9..1.0e9f64, oy in -1.0e9..1.0e9f64,
            z in MIN_ZOOM..MAX_ZOOM, sx in 0.0..4000.0f32, sy in 0.0..4000.0f32,
        ) {
            let c = cam(ox, oy, z);
            let w = c.screen_to_world(sx, sy);
            let (rx, ry) = c.world_to_screen(w);
            prop_assert!((rx - sx).abs() < 1e-3, "{rx} vs {sx}");
            prop_assert!((ry - sy).abs() < 1e-3, "{ry} vs {sy}");
        }

        #[test]
        fn zoom_about_keeps_anchor(
            ox in -1.0e9..1.0e9f64, oy in -1.0e9..1.0e9f64,
            z in MIN_ZOOM..MAX_ZOOM, f in 0.01..100.0f64,
            sx in 0.0..4000.0f32, sy in 0.0..4000.0f32,
        ) {
            let mut c = cam(ox, oy, z);
            let before = c.screen_to_world(sx, sy);
            c.zoom_about((sx, sy), f);
            let after = c.screen_to_world(sx, sy);
            let tol = 1e-6 * before.x.abs().max(before.y.abs()).max(1.0);
            prop_assert!((after.x - before.x).abs() <= tol, "{} {}", after.x, before.x);
            prop_assert!((after.y - before.y).abs() <= tol);
            prop_assert!((MIN_ZOOM..=MAX_ZOOM).contains(&c.zoom));
        }

        #[test]
        fn zoom_always_in_range(z in 0.0..1.0e6f64, f in 0.0..1.0e6f64, up in any::<bool>()) {
            let mut c = cam(0.0, 0.0, clamp_zoom(z));
            c.zoom_about((10.0, 10.0), f);
            prop_assert!((MIN_ZOOM..=MAX_ZOOM).contains(&c.zoom));
            c.step_zoom((10.0, 10.0), up);
            prop_assert!((MIN_ZOOM..=MAX_ZOOM).contains(&c.zoom));
            c.set_zoom_about((0.0, 0.0), z);
            prop_assert!((MIN_ZOOM..=MAX_ZOOM).contains(&c.zoom));
        }

        #[test]
        fn one_point_apart_stays_distinguishable(
            ox in -1.0e9..1.0e9f64, oy in -1.0e9..1.0e9f64, dx in 0.0..1500.0f64, dy in 0.0..1500.0f64,
        ) {
            let c = cam(ox, oy, 1.0);
            let a = c.world_to_screen(Point::new(ox + dx, oy + dy));
            let b = c.world_to_screen(Point::new(ox + dx + 1.0, oy + dy + 1.0));
            prop_assert!((b.0 - a.0 - 1.0).abs() < 1e-3);
            prop_assert!((b.1 - a.1 - 1.0).abs() < 1e-3);
        }

        #[test]
        fn fit_contains_world(
            x in -1.0e6..1.0e6f64, y in -1.0e6..1.0e6f64, w in 1.0..1.0e5f64, h in 1.0..1.0e5f64,
            vw in 200.0..3000.0f32, vh in 200.0..3000.0f32,
        ) {
            let r = Rect::new(x, y, x + w, y + h);
            let mut c = Camera::default();
            c.fit(r, (vw, vh), 48.0);
            prop_assert!((MIN_ZOOM..=MAX_ZOOM).contains(&c.zoom));
            if c.zoom > MIN_ZOOM && c.zoom < MAX_ZOOM {
                let (x0, y0) = c.world_to_screen(Point::new(r.x0, r.y0));
                let (x1, y1) = c.world_to_screen(Point::new(r.x1, r.y1));
                prop_assert!(x0 >= 47.0 && y0 >= 47.0 && x1 <= vw - 47.0 && y1 <= vh - 47.0);
            }
        }
    }
}

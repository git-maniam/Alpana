//! Minimap coordinate mapping: world ⇄ minimap box.

use kurbo::{Point, Rect};

/// Maps world coordinates into a minimap box of fixed pixel size.
///
/// The mapped world area is the union of the content and the viewport, grown so that it fills
/// the box at a uniform scale with `padding` pixels of margin, centred in the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinimapMap {
    world: Rect,
    scale: f64,
    viewport: Rect,
}

impl MinimapMap {
    /// Build the mapping for `content` (if any) and the currently visible `viewport_world`.
    pub fn new(
        content: Option<Rect>,
        viewport_world: Rect,
        box_size: (f32, f32),
        padding: f32,
    ) -> Self {
        let viewport = viewport_world.abs();
        let union = content.map_or(viewport, |c| c.abs().union(viewport));
        let (bw, bh) = (f64::from(box_size.0), f64::from(box_size.1));
        let pad = f64::from(padding);
        let aw = (bw - 2.0 * pad).max(1.0);
        let ah = (bh - 2.0 * pad).max(1.0);
        let scale = (aw / union.width().max(1e-9)).min(ah / union.height().max(1e-9));
        // World rect that maps onto the whole box [0,bw]x[0,bh].
        let c = union.center();
        let (hw, hh) = (bw / scale / 2.0, bh / scale / 2.0);
        let world = Rect::new(c.x - hw, c.y - hh, c.x + hw, c.y + hh);
        Self {
            world,
            scale,
            viewport,
        }
    }

    /// Minimap pixels per world point.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// World rectangle that maps onto the whole minimap box (union of content and viewport,
    /// padded and aspect-matched to the box).
    pub fn world_bounds(&self) -> Rect {
        self.world
    }

    /// Map a world point to minimap pixels (origin at the box's top-left).
    pub fn world_to_mini(&self, p: Point) -> (f32, f32) {
        (
            ((p.x - self.world.x0) * self.scale) as f32,
            ((p.y - self.world.y0) * self.scale) as f32,
        )
    }

    /// Map minimap pixels (origin at the box's top-left) back to a world point.
    pub fn mini_to_world(&self, x: f32, y: f32) -> Point {
        Point::new(
            self.world.x0 + f64::from(x) / self.scale,
            self.world.y0 + f64::from(y) / self.scale,
        )
    }

    /// The viewport as `(x, y, width, height)` in minimap pixels.
    pub fn viewport_rect_mini(&self) -> (f32, f32, f32, f32) {
        let (x, y) = self.world_to_mini(Point::new(self.viewport.x0, self.viewport.y0));
        (
            (x),
            (y),
            (self.viewport.width() * self.scale) as f32,
            (self.viewport.height() * self.scale) as f32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn empty_content_maps_viewport() {
        let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
        let m = MinimapMap::new(None, vp, (160.0, 110.0), 6.0);
        let (x, y, w, h) = m.viewport_rect_mini();
        assert!(
            x >= 6.0 - 1e-3 && y >= 6.0 - 1e-3 && x + w <= 154.0 + 1e-3 && y + h <= 104.0 + 1e-3
        );
        assert!((m.world_bounds().width() * m.scale() - 160.0).abs() < 1e-6);
    }

    #[test]
    fn round_trip() {
        let m = MinimapMap::new(
            Some(Rect::new(-500.0, -300.0, 4000.0, 2500.0)),
            Rect::new(0.0, 0.0, 1000.0, 700.0),
            (160.0, 110.0),
            6.0,
        );
        let p = Point::new(1234.5, -42.0);
        let (x, y) = m.world_to_mini(p);
        let q = m.mini_to_world(x, y);
        assert!((p.x - q.x).abs() < 1e-3 && (p.y - q.y).abs() < 1e-3);
        let tl = m.mini_to_world(0.0, 0.0);
        assert!((tl.x - m.world_bounds().x0).abs() < 1e-9);
    }

    #[test]
    fn degenerate_viewport_does_not_panic() {
        let m = MinimapMap::new(None, Rect::new(5.0, 5.0, 5.0, 5.0), (160.0, 110.0), 6.0);
        let (x, y) = m.world_to_mini(Point::new(5.0, 5.0));
        assert!(x.is_finite() && y.is_finite());
    }

    fn rect() -> impl Strategy<Value = Rect> {
        (
            -1.0e6..1.0e6f64,
            -1.0e6..1.0e6f64,
            1.0..1.0e5f64,
            1.0..1.0e5f64,
        )
            .prop_map(|(x, y, w, h)| Rect::new(x, y, x + w, y + h))
    }

    proptest! {
        #[test]
        fn content_and_viewport_inside_box(c in proptest::option::of(rect()), vp in rect(), pad in 0.0..20.0f32) {
            let m = MinimapMap::new(c, vp, (160.0, 110.0), pad);
            let mut rs = vec![vp];
            rs.extend(c);
            for r in rs {
                for p in [Point::new(r.x0, r.y0), Point::new(r.x1, r.y1)] {
                    let (x, y) = m.world_to_mini(p);
                    prop_assert!(x >= pad - 0.01 && x <= 160.0 - pad + 0.01, "x {x}");
                    prop_assert!(y >= pad - 0.01 && y <= 110.0 - pad + 0.01, "y {y}");
                }
            }
        }

        #[test]
        fn mini_world_round_trip(c in proptest::option::of(rect()), vp in rect(), x in 0.0..160.0f32, y in 0.0..110.0f32) {
            let m = MinimapMap::new(c, vp, (160.0, 110.0), 6.0);
            let w = m.mini_to_world(x, y);
            let (rx, ry) = m.world_to_mini(w);
            prop_assert!((rx - x).abs() < 1e-2 && (ry - y).abs() < 1e-2);
        }
    }
}

//! Connection handles (spec §8.5): four circles around a hovered element, from which a drag
//! starts a connector. Sizes are in screen points; positions are in world coordinates.

use kurbo::{Point, Rect};

/// Diameter of a connection handle, in screen points.
pub const HANDLE_DIAMETER_PX: f64 = 10.0;
/// Distance of a handle's centre from the element's outline, in screen points. Large enough that
/// the handle clears the 8-point resize handles drawn on the outline.
pub const HANDLE_OFFSET_PX: f64 = 12.0;
/// Radius around a handle's centre in which a press grabs it, in screen points.
pub const HANDLE_GRAB_PX: f64 = 8.0;

/// One of the four sides of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// Top.
    N,
    /// Right.
    E,
    /// Bottom.
    S,
    /// Left.
    W,
}

impl Side {
    /// All sides, clockwise from the top.
    pub const ALL: [Side; 4] = [Side::N, Side::E, Side::S, Side::W];
}

/// Where the connection handle of `side` is, in world coordinates, when the camera is at `zoom`.
/// The handle sits on the middle of the side, [`HANDLE_OFFSET_PX`] screen points outside it.
pub fn connection_handle(rect: Rect, side: Side, zoom: f64) -> Point {
    let r = rect.abs();
    let c = r.center();
    let off = HANDLE_OFFSET_PX / zoom.max(f64::MIN_POSITIVE);
    match side {
        Side::N => Point::new(c.x, r.y0 - off),
        Side::E => Point::new(r.x1 + off, c.y),
        Side::S => Point::new(c.x, r.y1 + off),
        Side::W => Point::new(r.x0 - off, c.y),
    }
}

/// The point of `side`'s middle on the outline (where the handle's stem touches the element).
pub fn outline_anchor(rect: Rect, side: Side) -> Point {
    let r = rect.abs();
    let c = r.center();
    match side {
        Side::N => Point::new(c.x, r.y0),
        Side::E => Point::new(r.x1, c.y),
        Side::S => Point::new(c.x, r.y1),
        Side::W => Point::new(r.x0, c.y),
    }
}

/// The side whose handle is within grabbing distance of `p`, if any.
pub fn hit_connection_handle(rect: Rect, p: Point, zoom: f64) -> Option<Side> {
    let reach = HANDLE_GRAB_PX / zoom.max(f64::MIN_POSITIVE);
    Side::ALL
        .into_iter()
        .map(|s| (s, connection_handle(rect, s, zoom).distance(p)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(s, _)| s)
}

/// True when `p` is inside the element or on the way from it to one of its handles (so the
/// handles do not vanish while the pointer crosses the gap between outline and handle).
pub fn in_handle_zone(rect: Rect, p: Point, zoom: f64) -> bool {
    let r = rect.abs();
    if r.contains(p) {
        return true;
    }
    let reach = HANDLE_GRAB_PX / zoom.max(f64::MIN_POSITIVE);
    Side::ALL.into_iter().any(|s| {
        let a = outline_anchor(r, s);
        let h = connection_handle(r, s, zoom);
        Rect::from_points(a, h).inflate(reach, reach).contains(p)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = Rect::new(0.0, 0.0, 160.0, 80.0);

    #[test]
    fn handles_sit_outside_the_middle_of_each_side() {
        assert_eq!(connection_handle(R, Side::N, 1.0), Point::new(80.0, -12.0));
        assert_eq!(connection_handle(R, Side::E, 1.0), Point::new(172.0, 40.0));
        assert_eq!(connection_handle(R, Side::S, 1.0), Point::new(80.0, 92.0));
        assert_eq!(connection_handle(R, Side::W, 1.0), Point::new(-12.0, 40.0));
        // Constant screen size: at 200 % the world offset halves.
        assert_eq!(connection_handle(R, Side::E, 2.0), Point::new(166.0, 40.0));
    }

    #[test]
    fn hit_picks_the_nearest_handle_within_reach() {
        assert_eq!(
            hit_connection_handle(R, Point::new(175.0, 42.0), 1.0),
            Some(Side::E)
        );
        assert_eq!(hit_connection_handle(R, Point::new(80.0, 40.0), 1.0), None);
        assert_eq!(hit_connection_handle(R, Point::new(190.0, 40.0), 1.0), None);
    }

    #[test]
    fn zone_covers_the_element_and_the_corridor_to_each_handle() {
        assert!(in_handle_zone(R, Point::new(80.0, 40.0), 1.0));
        assert!(in_handle_zone(R, Point::new(163.0, 40.0), 1.0), "gap");
        assert!(in_handle_zone(R, Point::new(172.0, 40.0), 1.0), "handle");
        assert!(!in_handle_zone(R, Point::new(163.0, 70.0), 1.0));
        assert!(!in_handle_zone(R, Point::new(400.0, 400.0), 1.0));
    }
}

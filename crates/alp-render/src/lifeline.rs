//! Sequence-style drawing shared by Sequence and ZenUML: participant headers, lifelines,
//! activation bars, messages (solid or dotted, self-loops, central connections), fragment frames
//! with a label tab and branch dividers, notes, `box` groups and number badges.
//!
//! Colours come from [`Theme::sequence`] and the note fields of the theme. Every function takes
//! positions the caller computed and is total: non-finite input gives an empty result, negative
//! sizes are clamped to zero.

use crate::basic_shapes;
use crate::edge::{edge_prims, Marker};
use crate::mermaid_theme::Theme;
use crate::text::TextMeasurer;
use crate::{Color, Prim, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Size};

/// The look of a participant header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParticipantShape {
    /// Plain box (`participant`).
    Box,
    /// Stick figure (`actor`).
    Actor,
    /// Bar and circle (`boundary`).
    Boundary,
    /// Circle with an arrow (`control`).
    Control,
    /// Circle with an underline (`entity`).
    Entity,
    /// Cylinder (`database`).
    Database,
    /// Two stacked boxes (`collections`).
    Collections,
    /// Horizontal cylinder (`queue`).
    Queue,
}

impl ParticipantShape {
    /// True when the name sits below an icon; false when it sits inside the shape.
    pub fn label_below(self) -> bool {
        matches!(
            self,
            Self::Actor | Self::Boundary | Self::Control | Self::Entity
        )
    }
}

/// Line width of messages.
const MESSAGE_WIDTH: f64 = 1.5;
/// Dash of a dotted message.
const DOTTED: (f64, f64) = (3.0, 3.0);
/// Radius of a central-connection circle.
const CENTRAL: f64 = 5.0;

fn rect_ok(r: Rect) -> bool {
    [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())
}

fn pt_ok(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn path_prim(path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) -> Prim {
    Prim::Path { path, fill, stroke }
}

fn text(center: Point, s: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: s.to_string(),
        size,
        color,
        bold,
    }
}

fn solid(color: Color, width: f64) -> Stroke {
    Stroke {
        color,
        width,
        dash: None,
    }
}

fn seg(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

/// The participant header of `shape` in `rect`, named `label` at `font` px. Shapes whose name sits
/// below the icon ([`ParticipantShape::label_below`]) keep the bottom `1.6 * font` px for it.
pub fn participant_prims(
    shape: ParticipantShape,
    rect: Rect,
    label: &str,
    theme: &Theme,
    font: f64,
) -> Vec<Prim> {
    if !rect_ok(rect) || !font.is_finite() {
        return Vec::new();
    }
    let r = rect.abs();
    let sq = &theme.sequence;
    let st = solid(sq.actor_border, 1.0);
    let fill = Some(sq.actor_bkg);
    let label_h = (font * 1.6).min(r.height() / 2.0);
    let (icon, label_at) = if shape.label_below() {
        (
            Rect::new(r.x0, r.y0, r.x1, r.y1 - label_h),
            Point::new(r.center().x, r.y1 - label_h / 2.0),
        )
    } else {
        (r, r.center())
    };
    let c = icon.center();
    // The icon circle for boundary, control and entity.
    let rad = (icon.height().min(icon.width()) * 0.32).max(0.0);
    let mut out = Vec::new();
    match shape {
        ParticipantShape::Box => {
            out.push(path_prim(
                basic_shapes::rounded_rect(r, 3.0),
                fill,
                Some(st),
            ));
        }
        ParticipantShape::Actor => {
            out.extend(basic_shapes::stick_figure(icon, st, sq.actor_bkg));
        }
        ParticipantShape::Boundary => {
            let bar_x = c.x - rad * 2.0;
            let mut lines = seg(Point::new(bar_x, c.y - rad), Point::new(bar_x, c.y + rad));
            lines.move_to((bar_x, c.y));
            lines.line_to((c.x - rad, c.y));
            out.push(path_prim(lines, None, Some(st)));
            out.push(path_prim(basic_shapes::circle(c, rad), fill, Some(st)));
        }
        ParticipantShape::Control => {
            out.push(path_prim(basic_shapes::circle(c, rad), fill, Some(st)));
            let top = Point::new(c.x, c.y - rad);
            let mut head = BezPath::new();
            head.move_to((top.x + rad * 0.45, top.y - rad * 0.4));
            head.line_to(top);
            head.line_to((top.x + rad * 0.45, top.y + rad * 0.4));
            out.push(path_prim(head, None, Some(st)));
        }
        ParticipantShape::Entity => {
            out.push(path_prim(basic_shapes::circle(c, rad), fill, Some(st)));
            let y = c.y + rad + 2.0;
            out.push(path_prim(
                seg(Point::new(c.x - rad, y), Point::new(c.x + rad, y)),
                None,
                Some(st),
            ));
        }
        ParticipantShape::Database => {
            let ry = (r.height() * 0.12).min(r.width() / 4.0);
            let k = ry * 4.0 / 3.0;
            let (x0, x1, top, bottom) = (r.x0, r.x1, r.y0 + ry, r.y1 - ry);
            let mut body = BezPath::new();
            body.move_to((x0, top));
            body.line_to((x0, bottom));
            body.curve_to((x0, bottom + k), (x1, bottom + k), (x1, bottom));
            body.line_to((x1, top));
            body.curve_to((x1, top - k), (x0, top - k), (x0, top));
            body.close_path();
            let mut rim = BezPath::new();
            rim.move_to((x0, top));
            rim.curve_to((x0, top + k), (x1, top + k), (x1, top));
            out.push(path_prim(body, fill, Some(st)));
            out.push(path_prim(rim, None, Some(st)));
        }
        ParticipantShape::Collections => {
            let off = (r.width().min(r.height()) * 0.12).min(5.0);
            let back = Rect::new(r.x0 + off, r.y0, r.x1, r.y1 - off);
            let front = Rect::new(r.x0, r.y0 + off, r.x1 - off, r.y1);
            out.push(path_prim(back.to_path(0.1), fill, Some(st)));
            out.push(path_prim(front.to_path(0.1), fill, Some(st)));
            return finish_label(out, front.center(), label, sq.actor_text, font);
        }
        ParticipantShape::Queue => {
            out.push(path_prim(
                basic_shapes::rounded_rect(r, r.height() / 2.0),
                fill,
                Some(st),
            ));
            let cap = (r.height() * 0.2).min(r.width() / 4.0);
            let x = r.x1 - r.height() / 2.0;
            let mut arc = BezPath::new();
            arc.move_to((x, r.y0));
            arc.curve_to((x - cap * 1.33, r.y0), (x - cap * 1.33, r.y1), (x, r.y1));
            out.push(path_prim(arc, None, Some(st)));
        }
    }
    finish_label(out, label_at, label, sq.actor_text, font)
}

fn finish_label(mut out: Vec<Prim>, at: Point, label: &str, color: Color, font: f64) -> Vec<Prim> {
    if !label.is_empty() {
        out.push(text(at, label, font, color, false));
    }
    out
}

/// Where a message meets the activation bars of a lifeline at `x`. With `depth` 0 (no bar) it is
/// `x` itself. Otherwise it is the edge of the bars facing the other end of the message
/// (`toward_right`: the other end lies to the right): nested bars are drawn `nest` further right
/// per level, so the right edge sits `(depth - 1) * nest` beyond the first bar's, while the left
/// edge is the first bar's. Non-finite input returns `x`.
pub fn activation_edge_x(x: f64, depth: usize, toward_right: bool, bar: f64, nest: f64) -> f64 {
    if depth == 0 || ![x, bar, nest].iter().all(|v| v.is_finite()) {
        return x;
    }
    let half = bar.max(0.0) / 2.0;
    if toward_right {
        x + (depth - 1) as f64 * nest + half
    } else {
        x - half
    }
}

/// A lifeline: a thin vertical line at `x` from `y0` to `y1`.
pub fn lifeline_prims(x: f64, y0: f64, y1: f64, theme: &Theme) -> Vec<Prim> {
    if ![x, y0, y1].iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    vec![path_prim(
        seg(Point::new(x, y0), Point::new(x, y1)),
        None,
        Some(solid(theme.sequence.actor_line, 0.5)),
    )]
}

/// An activation bar centred on `x`, `width` wide, from `y0` to `y1`. Nested activations are the
/// caller's job (shift `x` by a few px per level).
pub fn activation_prims(x: f64, y0: f64, y1: f64, width: f64, theme: &Theme) -> Vec<Prim> {
    if ![x, y0, y1, width].iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    let w = width.max(0.0) / 2.0;
    let r = Rect::new(x - w, y0.min(y1), x + w, y0.max(y1));
    vec![path_prim(
        r.to_path(0.1),
        Some(theme.sequence.activation_bkg),
        Some(solid(theme.sequence.activation_border, 1.0)),
    )]
}

/// The destruction cross at the end of a lifeline: an X of half-size `size` centred on `at`.
pub fn destroy_prims(at: Point, size: f64, theme: &Theme) -> Vec<Prim> {
    if !pt_ok(at) || !size.is_finite() || size <= 0.0 {
        return Vec::new();
    }
    let mut p = seg(
        Point::new(at.x - size, at.y - size),
        Point::new(at.x + size, at.y + size),
    );
    p.move_to((at.x - size, at.y + size));
    p.line_to((at.x + size, at.y - size));
    vec![path_prim(p, None, Some(solid(theme.sequence.signal, 2.0)))]
}

/// How one message is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageStyle {
    /// Dotted line (`--` arrows) instead of solid.
    pub dotted: bool,
    /// Marker at the sending end (`<<->>`); [`Marker::None`] for most arrows.
    pub start: Marker,
    /// Marker at the receiving end: [`Marker::Arrow`] (`->>`), [`Marker::OpenArrow`] (`-)`),
    /// [`Marker::Cross`] (`-x`), a half or stick arrow, or [`Marker::None`] (`->`).
    pub end: Marker,
    /// Central connection at the sending end (`()`): a ring on the lifeline.
    pub start_central: bool,
    /// Central connection at the receiving end.
    pub end_central: bool,
}

impl Default for MessageStyle {
    fn default() -> Self {
        Self {
            dotted: false,
            start: Marker::None,
            end: Marker::Arrow,
            start_central: false,
            end_central: false,
        }
    }
}

fn message_stroke(style: &MessageStyle, theme: &Theme) -> Stroke {
    Stroke {
        color: theme.sequence.signal,
        width: MESSAGE_WIDTH,
        dash: style.dotted.then_some(DOTTED),
    }
}

fn central_ring(at: Point, theme: &Theme) -> Prim {
    path_prim(
        basic_shapes::circle(at, CENTRAL),
        Some(theme.background),
        Some(solid(theme.sequence.signal, MESSAGE_WIDTH)),
    )
}

/// A message from `from` to `to` with `label` centred above the line. A zero-length message
/// (use [`self_message_prims`] for a message to the same participant) gives nothing.
pub fn message_prims(
    from: Point,
    to: Point,
    label: &str,
    style: &MessageStyle,
    theme: &Theme,
    font: f64,
    measure: &dyn TextMeasurer,
) -> Vec<Prim> {
    if !pt_ok(from) || !pt_ok(to) || !font.is_finite() {
        return Vec::new();
    }
    let d = to - from;
    let len = d.hypot();
    if len < 1e-6 {
        return Vec::new();
    }
    let u = d / len;
    // Central connections stop short so the line and its head end at the ring's edge.
    let a = if style.start_central {
        from + u * CENTRAL
    } else {
        from
    };
    let b = if style.end_central {
        to - u * CENTRAL
    } else {
        to
    };
    let mut out = edge_prims(
        &[a, b],
        message_stroke(style, theme),
        style.start,
        style.end,
        0.0,
        theme.background,
    );
    if style.start_central {
        out.push(central_ring(from, theme));
    }
    if style.end_central {
        out.push(central_ring(to, theme));
    }
    if !label.is_empty() {
        let size = measure.measure(label, font, false);
        let mid = from.midpoint(to);
        out.push(text(
            Point::new(mid.x, mid.y - size.height / 2.0 - 4.0),
            label,
            font,
            theme.sequence.signal_text,
            false,
        ));
    }
    out
}

/// A message from a participant to itself: a loop from `at` out `width` px to the right, down
/// `height` px and back. The label sits above the loop, left-aligned at the lifeline.
#[allow(clippy::too_many_arguments)]
pub fn self_message_prims(
    at: Point,
    width: f64,
    height: f64,
    label: &str,
    style: &MessageStyle,
    theme: &Theme,
    font: f64,
    measure: &dyn TextMeasurer,
) -> Vec<Prim> {
    if !pt_ok(at) || !width.is_finite() || !height.is_finite() || !font.is_finite() {
        return Vec::new();
    }
    let (w, h) = (width.max(1.0), height.max(1.0));
    let route = [
        at,
        Point::new(at.x + w, at.y),
        Point::new(at.x + w, at.y + h),
        Point::new(at.x, at.y + h),
    ];
    let mut out = edge_prims(
        &route,
        message_stroke(style, theme),
        style.start,
        style.end,
        0.0,
        theme.background,
    );
    if !label.is_empty() {
        let size = measure.measure(label, font, false);
        out.push(text(
            Point::new(
                at.x + 6.0 + size.width / 2.0,
                at.y - size.height / 2.0 - 2.0,
            ),
            label,
            font,
            theme.sequence.signal_text,
            false,
        ));
    }
    out
}

/// A branch divider inside a fragment (`else`, `and`, `option`).
#[derive(Debug, Clone, PartialEq)]
pub struct Divider {
    /// Vertical position, clamped into the frame.
    pub y: f64,
    /// Text drawn under the line, already formatted by the caller (for example `[else]`).
    pub label: String,
}

/// A fragment frame (`loop`, `alt`, `opt`, `par`, `critical`, `break`) in `rect`: an outline, a
/// label tab with `kind` at the top left, `condition` centred in the first row and a dashed
/// divider with its label for each entry of `dividers`.
pub fn fragment_prims(
    rect: Rect,
    kind: &str,
    condition: &str,
    dividers: &[Divider],
    theme: &Theme,
    font: f64,
    measure: &dyn TextMeasurer,
) -> Vec<Prim> {
    if !rect_ok(rect) || !font.is_finite() {
        return Vec::new();
    }
    let r = rect.abs();
    let sq = &theme.sequence;
    let outline = solid(sq.label_box_border, 2.0);
    let mut out = vec![path_prim(r.to_path(0.1), None, Some(outline))];
    let th = (font * 1.6).max(1.0);
    let kind_w = measure.measure(kind, font, false).width;
    let tw = (kind_w + 16.0).max(50.0).min(r.width());
    let cut = (th * 0.4).min(tw);
    let mut tab = BezPath::new();
    tab.move_to((r.x0, r.y0));
    tab.line_to((r.x0 + tw, r.y0));
    tab.line_to((r.x0 + tw, r.y0 + th - cut));
    tab.line_to((r.x0 + tw - cut, r.y0 + th));
    tab.line_to((r.x0, r.y0 + th));
    tab.close_path();
    out.push(path_prim(
        tab,
        Some(sq.label_box_bkg),
        Some(solid(sq.label_box_border, 1.0)),
    ));
    out.push(text(
        Point::new(r.x0 + tw / 2.0, r.y0 + th / 2.0),
        kind,
        font,
        sq.label_text,
        true,
    ));
    if !condition.is_empty() {
        out.push(text(
            Point::new(r.x0 + tw + (r.width() - tw) / 2.0, r.y0 + th / 2.0),
            condition,
            font,
            sq.loop_text,
            true,
        ));
    }
    for d in dividers.iter().filter(|d| d.y.is_finite()) {
        let y = d.y.clamp(r.y0, r.y1);
        out.push(path_prim(
            seg(Point::new(r.x0, y), Point::new(r.x1, y)),
            None,
            Some(Stroke {
                dash: Some(DOTTED),
                ..outline
            }),
        ));
        if !d.label.is_empty() {
            out.push(text(
                Point::new(r.center().x, y + th / 2.0),
                &d.label,
                font,
                sq.loop_text,
                true,
            ));
        }
    }
    out
}

/// A background highlight (`rect rgb(…)`): `fill` over `rect`, no outline.
pub fn highlight_prims(rect: Rect, fill: Color) -> Vec<Prim> {
    if !rect_ok(rect) {
        return Vec::new();
    }
    vec![path_prim(rect.abs().to_path(0.1), Some(fill), None)]
}

/// A note in `rect` with `label` centred. Sequence notes are plain rectangles.
pub fn note_prims(rect: Rect, label: &str, theme: &Theme, font: f64) -> Vec<Prim> {
    if !rect_ok(rect) || !font.is_finite() {
        return Vec::new();
    }
    let r = rect.abs();
    let mut out = vec![path_prim(
        r.to_path(0.1),
        Some(theme.note_fill),
        Some(solid(theme.note_stroke, 1.0)),
    )];
    if !label.is_empty() {
        out.push(text(r.center(), label, font, theme.note_text, false));
    }
    out
}

/// A `box` group behind several participants: an optional `fill`, a thin outline and `label`
/// centred at the top.
pub fn group_box_prims(
    rect: Rect,
    label: &str,
    fill: Option<Color>,
    theme: &Theme,
    font: f64,
) -> Vec<Prim> {
    if !rect_ok(rect) || !font.is_finite() {
        return Vec::new();
    }
    let r = rect.abs();
    let mut out = vec![path_prim(
        r.to_path(0.1),
        fill,
        Some(solid(theme.sequence.label_box_border, 1.0)),
    )];
    if !label.is_empty() {
        out.push(text(
            Point::new(r.center().x, r.y0 + font),
            label,
            font,
            theme.sequence.label_text,
            true,
        ));
    }
    out
}

/// The `autonumber` badge: a filled circle at `center` with `label` in it. The circle grows to fit
/// longer numbers.
pub fn number_badge_prims(
    center: Point,
    label: &str,
    theme: &Theme,
    font: f64,
    measure: &dyn TextMeasurer,
) -> Vec<Prim> {
    if !pt_ok(center) || !font.is_finite() {
        return Vec::new();
    }
    let size = font * 0.8;
    let w = measure.measure(label, size, false);
    let radius = (w.width / 2.0 + 3.0).max(6.0);
    let mut out = vec![path_prim(
        basic_shapes::circle(center, radius),
        Some(theme.sequence.signal),
        None,
    )];
    if !label.is_empty() {
        out.push(text(
            center,
            label,
            size,
            theme.sequence.sequence_number,
            false,
        ));
    }
    out
}

/// Width and height of a participant header that fits `label` at `font` px, at least
/// `min` (the room the shape needs): padding of 16 px across and `1.6 * font` of label height,
/// plus a `font * 3` icon above for shapes whose name sits below.
pub fn participant_size(
    shape: ParticipantShape,
    label: &str,
    font: f64,
    min: Size,
    measure: &dyn TextMeasurer,
) -> Size {
    let font = if font.is_finite() {
        font.max(1.0)
    } else {
        14.0
    };
    let t = measure.measure(label, font, false);
    let w = (t.width + 16.0).max(min.width);
    let h = if shape.label_below() {
        font * 3.0 + font * 1.6
    } else {
        t.height + 16.0
    };
    Size::new(w, h.max(min.height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid_theme::theme_for;
    use crate::text::ApproxMeasurer;

    const SHAPES: [ParticipantShape; 8] = [
        ParticipantShape::Box,
        ParticipantShape::Actor,
        ParticipantShape::Boundary,
        ParticipantShape::Control,
        ParticipantShape::Entity,
        ParticipantShape::Database,
        ParticipantShape::Collections,
        ParticipantShape::Queue,
    ];

    fn theme() -> Theme {
        theme_for("default", "classic")
    }

    #[test]
    fn activation_edge_follows_depth_and_direction() {
        assert_eq!(activation_edge_x(100.0, 0, true, 10.0, 4.0), 100.0);
        assert_eq!(activation_edge_x(100.0, 0, false, 10.0, 4.0), 100.0);
        assert_eq!(activation_edge_x(100.0, 1, false, 10.0, 4.0), 95.0);
        assert_eq!(activation_edge_x(100.0, 1, true, 10.0, 4.0), 105.0);
        assert_eq!(activation_edge_x(100.0, 2, true, 10.0, 4.0), 109.0);
        assert_eq!(activation_edge_x(100.0, 2, false, 10.0, 4.0), 95.0);
        assert!(activation_edge_x(f64::NAN, 1, true, 10.0, 4.0).is_nan());
        assert_eq!(activation_edge_x(100.0, 1, true, f64::NAN, 4.0), 100.0);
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

    fn finite(prims: &[Prim]) -> bool {
        prims.iter().all(|p| match p {
            Prim::Path { path, .. } => {
                let b = path.bounding_box();
                [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())
            }
            Prim::Text { center, .. } => pt_ok(*center),
            Prim::RotatedText { center, angle, .. } => pt_ok(*center) && angle.is_finite(),
            Prim::Group { children, .. } => finite(children),
            Prim::Icon { rect, .. } => pt_ok(rect.origin()) && pt_ok(Point::new(rect.x1, rect.y1)),
        })
    }

    fn label_of(prims: &[Prim]) -> Option<Point> {
        prims.iter().find_map(|p| match p {
            Prim::Text { center, .. } => Some(*center),
            _ => None,
        })
    }

    #[test]
    fn every_participant_shape_stays_inside_its_rect() {
        let rect = Rect::new(100.0, 50.0, 220.0, 130.0);
        let t = theme();
        for s in SHAPES {
            let prims = participant_prims(s, rect, "Alice", &t, 14.0);
            assert!(!prims.is_empty(), "{s:?}");
            assert!(finite(&prims), "{s:?}");
            let b = bounds(&prims);
            // Control arrowheads and boundary bars may poke a little beyond the icon circle,
            // never beyond the header.
            assert!(
                b.x0 >= rect.x0 - 1.0
                    && b.x1 <= rect.x1 + 1.0
                    && b.y0 >= rect.y0 - 1.0
                    && b.y1 <= rect.y1 + 1.0,
                "{s:?} {b:?}"
            );
            let at = label_of(&prims).expect("label");
            assert!(rect.contains(at), "{s:?}");
            if s.label_below() {
                assert!(at.y > rect.y1 - 28.0, "{s:?} label below icon");
            } else {
                assert!((at.x - rect.center().x).abs() < 6.0, "{s:?}");
            }
            // An empty label draws no text.
            assert!(label_of(&participant_prims(s, rect, "", &t, 14.0)).is_none());
        }
    }

    #[test]
    fn participant_shapes_are_total() {
        let t = theme();
        for s in SHAPES {
            assert!(
                participant_prims(s, Rect::new(f64::NAN, 0.0, 1.0, 1.0), "x", &t, 14.0).is_empty()
            );
            assert!(
                participant_prims(s, Rect::new(0.0, 0.0, 1.0, 1.0), "x", &t, f64::NAN).is_empty()
            );
            // Degenerate rectangles never produce non-finite coordinates.
            for r in [
                Rect::ZERO,
                Rect::new(0.0, 0.0, 0.0, 40.0),
                Rect::new(5.0, 5.0, 2.0, 1.0),
            ] {
                assert!(
                    finite(&participant_prims(s, r, "x", &t, 14.0)),
                    "{s:?} {r:?}"
                );
            }
        }
    }

    #[test]
    fn participant_size_grows_with_the_label() {
        let m = ApproxMeasurer;
        let min = Size::new(60.0, 30.0);
        let short = participant_size(ParticipantShape::Box, "A", 14.0, min, &m);
        let long = participant_size(
            ParticipantShape::Box,
            "A very long participant name",
            14.0,
            min,
            &m,
        );
        assert!(long.width > short.width && short.width >= 60.0);
        let actor = participant_size(ParticipantShape::Actor, "A", 14.0, min, &m);
        assert!(actor.height > short.height);
        assert!(
            participant_size(ParticipantShape::Box, "A", f64::NAN, min, &m)
                .width
                .is_finite()
        );
    }

    #[test]
    fn lifeline_activation_and_destroy() {
        let t = theme();
        let l = lifeline_prims(50.0, 80.0, 400.0, &t);
        let b = bounds(&l);
        assert_eq!((b.x0, b.x1, b.y0, b.y1), (50.0, 50.0, 80.0, 400.0));
        let a = activation_prims(50.0, 200.0, 120.0, 10.0, &t);
        assert_eq!(bounds(&a), Rect::new(45.0, 120.0, 55.0, 200.0));
        assert!(
            matches!(&a[0], Prim::Path { fill: Some(f), .. } if *f == t.sequence.activation_bkg)
        );
        let x = destroy_prims(Point::new(50.0, 300.0), 8.0, &t);
        assert_eq!(bounds(&x), Rect::new(42.0, 292.0, 58.0, 308.0));
        assert!(lifeline_prims(f64::NAN, 0.0, 1.0, &t).is_empty());
        assert!(activation_prims(0.0, 0.0, f64::INFINITY, 10.0, &t).is_empty());
        assert!(destroy_prims(Point::ORIGIN, 0.0, &t).is_empty());
    }

    #[test]
    fn solid_and_dotted_messages_with_label_above() {
        let t = theme();
        let m = ApproxMeasurer;
        let (a, b) = (Point::new(50.0, 100.0), Point::new(250.0, 100.0));
        let solid_prims = message_prims(a, b, "hello", &MessageStyle::default(), &t, 12.0, &m);
        // Line, arrow head, label.
        assert_eq!(solid_prims.len(), 3);
        let Prim::Path {
            stroke: Some(s), ..
        } = &solid_prims[0]
        else {
            panic!()
        };
        assert_eq!((s.color, s.dash), (t.sequence.signal, None));
        let at = label_of(&solid_prims).unwrap();
        assert_eq!(at.x, 150.0);
        assert!(at.y < 100.0);
        let dotted = MessageStyle {
            dotted: true,
            end: Marker::OpenArrow,
            ..MessageStyle::default()
        };
        let d = message_prims(b, a, "", &dotted, &t, 12.0, &m);
        let Prim::Path {
            stroke: Some(s), ..
        } = &d[0]
        else {
            panic!()
        };
        assert!(s.dash.is_some());
        assert!(label_of(&d).is_none());
        assert!(message_prims(a, a, "x", &MessageStyle::default(), &t, 12.0, &m).is_empty());
        assert!(message_prims(
            a,
            Point::new(f64::NAN, 0.0),
            "x",
            &MessageStyle::default(),
            &t,
            12.0,
            &m
        )
        .is_empty());
    }

    #[test]
    fn central_connections_draw_a_ring_and_stop_the_line_short() {
        let t = theme();
        let m = ApproxMeasurer;
        let style = MessageStyle {
            start_central: true,
            end_central: true,
            end: Marker::None,
            ..MessageStyle::default()
        };
        let prims = message_prims(
            Point::new(0.0, 0.0),
            Point::new(100.0, 0.0),
            "",
            &style,
            &t,
            12.0,
            &m,
        );
        // Line plus a ring at each end.
        assert_eq!(prims.len(), 3);
        let line = bounds(&prims[..1]);
        assert!((line.x0 - CENTRAL).abs() < 1e-9 && (line.x1 - (100.0 - CENTRAL)).abs() < 1e-9);
        assert!(matches!(&prims[1], Prim::Path { fill: Some(f), .. } if *f == t.background));
        assert!(finite(&prims));
    }

    #[test]
    fn self_messages_loop_to_the_right() {
        let t = theme();
        let m = ApproxMeasurer;
        let prims = self_message_prims(
            Point::new(100.0, 100.0),
            40.0,
            20.0,
            "again",
            &MessageStyle::default(),
            &t,
            12.0,
            &m,
        );
        let b = bounds(&prims);
        assert!(
            b.x0 >= 100.0 - 1e-9
                && b.x1 <= 140.0 + 1e-9
                // The arrow head is 8 px wide.
                && b.y0 >= 100.0 - 1e-9
                && b.y1 <= 124.0 + 1e-9
        );
        assert!(label_of(&prims).unwrap().y < 100.0);
        assert!(finite(&self_message_prims(
            Point::ORIGIN,
            0.0,
            -5.0,
            "",
            &MessageStyle::default(),
            &t,
            12.0,
            &m
        )));
        assert!(self_message_prims(
            Point::ORIGIN,
            f64::NAN,
            5.0,
            "",
            &MessageStyle::default(),
            &t,
            12.0,
            &m
        )
        .is_empty());
    }

    #[test]
    fn fragments_have_tab_condition_and_clamped_dividers() {
        let t = theme();
        let m = ApproxMeasurer;
        let rect = Rect::new(20.0, 100.0, 320.0, 300.0);
        let dividers = vec![
            Divider {
                y: 200.0,
                label: "[else]".into(),
            },
            Divider {
                y: 9999.0,
                label: String::new(),
            },
            Divider {
                y: f64::NAN,
                label: "x".into(),
            },
        ];
        let prims = fragment_prims(rect, "alt", "[ok]", &dividers, &t, 12.0, &m);
        let texts: Vec<&str> = prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, vec!["alt", "[ok]", "[else]"]);
        // Frame, tab and two divider lines (the NaN one is skipped).
        assert_eq!(
            prims
                .iter()
                .filter(|p| matches!(p, Prim::Path { .. }))
                .count(),
            4
        );
        let b = bounds(&prims);
        assert!(b.y1 <= rect.y1 + 1e-9 && b.x0 >= rect.x0 - 1e-9);
        let Prim::Path {
            stroke: Some(s), ..
        } = &prims[0]
        else {
            panic!()
        };
        assert_eq!(s.color, t.sequence.label_box_border);
        let dash = prims.iter().filter_map(|p| match p {
            Prim::Path {
                stroke: Some(s), ..
            } => s.dash,
            _ => None,
        });
        assert_eq!(dash.count(), 2);
        assert!(fragment_prims(
            Rect::new(0.0, f64::NAN, 1.0, 1.0),
            "x",
            "",
            &[],
            &t,
            12.0,
            &m
        )
        .is_empty());
    }

    #[test]
    fn notes_boxes_highlights_and_badges() {
        let t = theme();
        let m = ApproxMeasurer;
        let r = Rect::new(0.0, 0.0, 80.0, 30.0);
        let n = note_prims(r, "Note", &t, 12.0);
        assert!(matches!(&n[0], Prim::Path { fill: Some(f), .. } if *f == t.note_fill));
        assert_eq!(label_of(&n), Some(r.center()));
        let bx = group_box_prims(r, "Team", Some(t.cluster_fill), &t, 12.0);
        assert!(matches!(&bx[0], Prim::Path { fill: Some(f), .. } if *f == t.cluster_fill));
        assert!(label_of(&bx).unwrap().y < 15.0);
        let h = highlight_prims(r, t.tertiary);
        assert!(matches!(&h[0], Prim::Path { stroke: None, .. }));
        let small = number_badge_prims(Point::new(5.0, 5.0), "1", &t, 12.0, &m);
        let wide = number_badge_prims(Point::new(5.0, 5.0), "1234", &t, 12.0, &m);
        assert!(bounds(&wide).width() > bounds(&small).width());
        assert!(bounds(&small).width() >= 12.0 - 1e-6);
        assert!(note_prims(Rect::new(f64::NAN, 0.0, 1.0, 1.0), "x", &t, 12.0).is_empty());
        assert!(number_badge_prims(Point::new(f64::NAN, 0.0), "1", &t, 12.0, &m).is_empty());
    }

    #[test]
    fn sequence_scene_snapshot() {
        let t = theme();
        let m = ApproxMeasurer;
        let mut s = crate::Scene::new();
        let mut add = |prims: Vec<Prim>| prims.into_iter().for_each(|p| s.push(p));
        add(highlight_prims(
            Rect::new(10.0, 90.0, 290.0, 150.0),
            t.tertiary,
        ));
        for (i, shape) in [
            ParticipantShape::Box,
            ParticipantShape::Database,
            ParticipantShape::Actor,
        ]
        .into_iter()
        .enumerate()
        {
            let x = 40.0 + i as f64 * 120.0;
            add(participant_prims(
                shape,
                Rect::new(x - 30.0, 0.0, x + 30.0, 60.0),
                "P",
                &t,
                12.0,
            ));
            add(lifeline_prims(x, 60.0, 240.0, &t));
        }
        add(message_prims(
            Point::new(40.0, 100.0),
            Point::new(160.0, 100.0),
            "call",
            &MessageStyle {
                end: Marker::HalfTop,
                ..MessageStyle::default()
            },
            &t,
            12.0,
            &m,
        ));
        add(message_prims(
            Point::new(160.0, 130.0),
            Point::new(40.0, 130.0),
            "ok",
            &MessageStyle {
                dotted: true,
                ..MessageStyle::default()
            },
            &t,
            12.0,
            &m,
        ));
        add(activation_prims(160.0, 100.0, 130.0, 10.0, &t));
        add(number_badge_prims(
            Point::new(52.0, 100.0),
            "1",
            &t,
            12.0,
            &m,
        ));
        add(fragment_prims(
            Rect::new(20.0, 150.0, 280.0, 220.0),
            "alt",
            "[ready]",
            &[Divider {
                y: 190.0,
                label: "[else]".into(),
            }],
            &t,
            12.0,
            &m,
        ));
        add(note_prims(
            Rect::new(180.0, 160.0, 270.0, 182.0),
            "note",
            &t,
            12.0,
        ));
        insta::assert_snapshot!(crate::svg::to_svg(&s, Rect::new(0.0, 0.0, 300.0, 250.0)));
    }

    #[test]
    fn dark_theme_changes_colours_not_structure() {
        let m = ApproxMeasurer;
        let (a, b) = (Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        let light = message_prims(a, b, "x", &MessageStyle::default(), &theme(), 12.0, &m);
        let dark = message_prims(
            a,
            b,
            "x",
            &MessageStyle::default(),
            &theme_for("dark", "classic"),
            12.0,
            &m,
        );
        assert_eq!(light.len(), dark.len());
        assert_ne!(light, dark);
    }
}

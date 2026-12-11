//! Small drawing helpers of the Use Case scene: text, label bars, edge ends, `classDef` styling.

use super::doc::Usecase;
use super::model::Label;
use alp_mermaid_common::text::display_text;
use alp_render::mermaid_theme::{parse_css, Css};
use alp_render::{Color, Prim};
use kurbo::{Point, Rect, Shape};

/// Line height as a multiple of the text size (matches `ApproxMeasurer`).
const LINE: f64 = 1.3;

/// A label as drawn: entity codes resolved, `<br/>` as a line break, markdown markers removed.
pub fn label_text(l: &Label) -> String {
    if l.markdown {
        display_text(&format!("`{}`", l.text))
    } else {
        display_text(&l.text)
    }
}

/// Text lines centred on `center`, one primitive per line.
pub fn text_prims(text: &str, center: Point, size: f64, color: Color, bold: bool) -> Vec<Prim> {
    let lines: Vec<&str> = text.split('\n').collect();
    let h = size * LINE;
    let top = center.y - h * lines.len() as f64 / 2.0;
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .map(|(i, l)| Prim::Text {
            center: Point::new(center.x, top + h * (i as f64 + 0.5)),
            text: (*l).to_string(),
            size,
            color,
            bold,
        })
        .collect()
}

/// A grey bar standing in for text at low zoom.
pub fn label_bar(rect: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(
            rect.x0,
            rect.center().y - 2.0,
            rect.x1,
            rect.center().y + 2.0,
        )
        .to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

/// A bar for `text` at `size`, centred on `at`, at most `max` wide.
pub fn bar_for(text: &str, at: Point, size: f64, max: f64, color: Color) -> Prim {
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1);
    let w = (longest as f64 * size * 0.55).min(max).max(6.0);
    label_bar(Rect::from_center_size(at, (w, 4.0)), color)
}

/// Where the line from the centre of `r` towards `toward` leaves the rectangle.
pub fn boundary_point(r: Rect, toward: Point) -> Point {
    let c = r.center();
    let d = toward - c;
    if d.hypot() < 1e-9 {
        return c;
    }
    let sx = if d.x.abs() > 1e-9 {
        (r.width() / 2.0) / d.x.abs()
    } else {
        f64::INFINITY
    };
    let sy = if d.y.abs() > 1e-9 {
        (r.height() / 2.0) / d.y.abs()
    } else {
        f64::INFINITY
    };
    c + d * sx.min(sy).min(1.0)
}

/// The middle of a polyline by length.
pub fn midpoint(route: &[Point]) -> Point {
    let total: f64 = route.windows(2).map(|w| (w[1] - w[0]).hypot()).sum();
    let mut left = total / 2.0;
    for w in route.windows(2) {
        let l = (w[1] - w[0]).hypot();
        if l >= left && l > 0.0 {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    route.get(route.len() / 2).copied().unwrap_or(Point::ORIGIN)
}

/// The styling of `id`: the `default` class, its classes, then its `style` statements.
pub fn css_for(u: &Usecase, id: &str) -> Css {
    let mut css = Css::default();
    for cd in u.class_defs.iter().filter(|cd| cd.names.iter().any(|n| n == "default")) {
        css.merge(&parse_css(&cd.css));
    }
    for c in u.classes_of(id) {
        for cd in u.class_defs.iter().filter(|cd| cd.names.contains(&c)) {
            css.merge(&parse_css(&cd.css));
        }
    }
    for s in u.styles_of(id) {
        css.merge(&parse_css(&s.css.replace("\\,", ",")));
    }
    css
}

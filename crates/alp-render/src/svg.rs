//! Deterministic SVG writer for a [`Scene`].

use crate::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, PathEl, Point, Rect};
use std::fmt::Write;

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c => o.push(c),
        }
    }
    o
}

/// Trim trailing zeros so output is stable and compact.
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

/// Path data with coordinates rounded to 3 decimals, so float noise never reaches the output.
fn path_data(p: &BezPath) -> String {
    let pt = |q: Point| format!("{},{}", num(q.x), num(q.y));
    let mut parts: Vec<String> = Vec::new();
    for el in p.elements() {
        parts.push(match *el {
            PathEl::MoveTo(a) => format!("M{}", pt(a)),
            PathEl::LineTo(a) => format!("L{}", pt(a)),
            PathEl::QuadTo(a, b) => format!("Q{} {}", pt(a), pt(b)),
            PathEl::CurveTo(a, b, c) => format!("C{} {} {}", pt(a), pt(b), pt(c)),
            PathEl::ClosePath => "Z".into(),
        });
    }
    parts.join(" ")
}

fn rgb(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn paint(attr: &str, c: Color, out: &mut String) {
    let _ = write!(out, " {attr}=\"{}\"", rgb(c));
    if c.3 != 255 {
        let _ = write!(out, " {attr}-opacity=\"{}\"", num(c.3 as f64 / 255.0));
    }
}

fn stroke_attrs(s: &Stroke, out: &mut String) {
    paint("stroke", s.color, out);
    let _ = write!(out, " stroke-width=\"{}\"", num(s.width));
    if let Some((d, g)) = s.dash {
        let _ = write!(out, " stroke-dasharray=\"{} {}\"", num(d), num(g));
    }
}

fn write_prim(p: &Prim, out: &mut String, clip_id: &mut u32) {
    match p {
        Prim::Path { path, fill, stroke } => {
            let _ = write!(out, "<path d=\"{}\"", path_data(path));
            match fill {
                Some(c) => paint("fill", *c, out),
                None => out.push_str(" fill=\"none\""),
            }
            if let Some(s) = stroke {
                stroke_attrs(s, out);
            }
            out.push_str("/>\n");
        }
        Prim::Text {
            center,
            text,
            size,
            color,
            bold,
        } => {
            let _ = write!(
                out,
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\"",
                num(center.x),
                num(center.y),
                num(*size)
            );
            paint("fill", *color, out);
            if *bold {
                out.push_str(" font-weight=\"bold\"");
            }
            let _ = writeln!(out, ">{}</text>", esc(text));
        }
        Prim::RotatedText {
            center,
            text,
            size,
            color,
            bold,
            angle,
        } => {
            let deg = angle.to_degrees();
            let _ = write!(
                out,
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\" transform=\"rotate({} {} {})\"",
                num(center.x),
                num(center.y),
                num(*size),
                num(deg),
                num(center.x),
                num(center.y),
            );
            paint("fill", *color, out);
            if *bold {
                out.push_str(" font-weight=\"bold\"");
            }
            let _ = writeln!(out, ">{}</text>", esc(text));
        }
        Prim::Group { clip, children } => {
            if let Some(r) = clip {
                *clip_id += 1;
                let id = *clip_id;
                let _ = writeln!(
                    out,
                    "<clipPath id=\"clip{id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>",
                    num(r.x0),
                    num(r.y0),
                    num(r.width()),
                    num(r.height())
                );
                let _ = writeln!(out, "<g clip-path=\"url(#clip{id})\">");
            } else {
                out.push_str("<g>\n");
            }
            for c in children {
                write_prim(c, out, clip_id);
            }
            out.push_str("</g>\n");
        }
    }
}

/// Render `scene` to an SVG document whose viewBox is `bounds`.
pub fn to_svg(scene: &Scene, bounds: Rect) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\" font-family=\"Trebuchet MS, Verdana, sans-serif\">",
        num(bounds.x0),
        num(bounds.y0),
        num(bounds.width()),
        num(bounds.height()),
        num(bounds.width()),
        num(bounds.height())
    );
    let mut clip_id = 0;
    for p in &scene.prims {
        write_prim(p, &mut out, &mut clip_id);
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{BezPath, Point, Shape};

    fn rect_path(r: Rect) -> BezPath {
        r.to_path(0.1)
    }

    #[test]
    fn basic_scene() {
        let mut s = Scene::new();
        s.push(Prim::Path {
            path: rect_path(Rect::new(0.0, 0.0, 100.0, 50.0)),
            fill: Some(Color(236, 236, 255, 255)),
            stroke: Some(Stroke {
                color: Color(147, 112, 219, 255),
                width: 1.0,
                dash: None,
            }),
        });
        s.push(Prim::Text {
            center: Point::new(50.0, 25.0),
            text: "Hello".into(),
            size: 14.0,
            color: Color(0, 0, 0, 255),
            bold: true,
        });
        insta::assert_snapshot!(to_svg(&s, Rect::new(0.0, 0.0, 100.0, 50.0)));
    }

    #[test]
    fn escaping_and_dash_and_alpha() {
        let mut s = Scene::new();
        s.push(Prim::Path {
            path: rect_path(Rect::new(1.5, 2.25, 10.0, 20.0)),
            fill: None,
            stroke: Some(Stroke {
                color: Color(0, 0, 0, 128),
                width: 2.0,
                dash: Some((4.0, 2.0)),
            }),
        });
        s.push(Prim::Text {
            center: Point::new(5.0, 5.0),
            text: "a<b & \"c\" > 'd'".into(),
            size: 12.0,
            color: Color(10, 20, 30, 255),
            bold: false,
        });
        insta::assert_snapshot!(to_svg(&s, Rect::new(0.0, 0.0, 20.0, 20.0)));
    }

    #[test]
    fn clip_groups_nest_with_deterministic_ids() {
        let inner = Prim::Group {
            clip: Some(Rect::new(0.0, 0.0, 5.0, 5.0)),
            children: vec![Prim::Path {
                path: rect_path(Rect::new(0.0, 0.0, 10.0, 10.0)),
                fill: Some(Color(255, 0, 0, 255)),
                stroke: None,
            }],
        };
        let mut s = Scene::new();
        s.push(Prim::Group {
            clip: Some(Rect::new(-10.0, -10.0, 20.0, 20.0)),
            children: vec![inner],
        });
        s.push(Prim::Group {
            clip: None,
            children: vec![],
        });
        let a = to_svg(&s, Rect::new(-10.0, -10.0, 30.0, 30.0));
        assert_eq!(a, to_svg(&s, Rect::new(-10.0, -10.0, 30.0, 30.0)));
        insta::assert_snapshot!(a);
    }

    #[test]
    fn path_noise_is_rounded() {
        let mut p = BezPath::new();
        p.move_to(Point::new(0.0000000000000008, 1.0));
        p.curve_to(
            Point::new(-1e-15, 2.0),
            Point::new(3.123456, 4.0),
            Point::new(5.0, 6.0),
        );
        p.close_path();
        assert_eq!(path_data(&p), "M0,1 C0,2 3.123,4 5,6 Z");
    }

    #[test]
    fn negative_zero_and_trailing_zeros() {
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(12.0), "12");
        assert_eq!(num(1.2500), "1.25");
    }
}

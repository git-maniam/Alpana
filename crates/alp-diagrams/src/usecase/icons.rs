//! Small stroke-only drawings for the palette. The ink is the Mermaid theme's line colour.

use alp_render::basic_shapes::{ellipse, note, package, stick_figure};
use alp_render::edge::{edge_prims, Marker};
use alp_render::mermaid_theme::{theme_for, Theme};
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

const W: f64 = 56.0;
const H: f64 = 36.0;

fn theme() -> Theme {
    theme_for("default", "classic")
}

fn outline(t: &Theme, p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke {
            color: t.line,
            width: 1.5,
            dash,
        }),
    }
}

fn line(scene: &mut Scene, t: &Theme, start: Marker, end: Marker, dash: Option<(f64, f64)>) {
    let stroke = Stroke {
        color: t.line,
        width: 1.5,
        dash,
    };
    let route = [Point::new(2.0, H / 2.0), Point::new(W - 2.0, H / 2.0)];
    for p in edge_prims(&route, stroke, start, end, 0.0, t.composite_bg) {
        scene.push(p);
    }
}

fn figure(scene: &mut Scene, t: &Theme, hollow: bool, business: bool) {
    let stroke = Stroke {
        color: t.line,
        width: 1.5,
        dash: None,
    };
    let head = if hollow { t.composite_bg } else { t.line };
    for p in stick_figure(Rect::new(W / 2.0 - 12.0, 1.0, W / 2.0 + 12.0, H - 1.0), stroke, head) {
        scene.push(p);
    }
    if business {
        let mut slash = BezPath::new();
        slash.move_to(Point::new(W / 2.0 - 7.0, 9.0));
        slash.line_to(Point::new(W / 2.0 + 7.0, 3.0));
        scene.push(outline(t, slash, None));
    }
}

/// The icon for a palette `icon_shape`, or `None` for an unknown key.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let t = theme();
    let mut scene = Scene::new();
    let full = Rect::new(1.0, 1.0, W - 1.0, H - 1.0);
    match key {
        "actor:normal" | "actor:awesome" | "actor:icon" => figure(&mut scene, &t, false, false),
        "actor:hollow" => figure(&mut scene, &t, true, false),
        "actor:business" => figure(&mut scene, &t, true, true),
        "usecase:ellipse" => scene.push(outline(&t, ellipse(full), None)),
        "usecase:rect" => scene.push(outline(&t, full.to_path(0.1), None)),
        "usecase:business" => {
            scene.push(outline(&t, ellipse(full), None));
            let mut slash = BezPath::new();
            slash.move_to(Point::new(W * 0.28, 8.0));
            slash.line_to(Point::new(W * 0.40, 3.0));
            scene.push(outline(&t, slash, None));
        }
        "boundary:rect" => {
            scene.push(outline(&t, full.to_path(0.1), Some((4.0, 3.0))));
            let mut title = BezPath::new();
            title.move_to(Point::new(8.0, 9.0));
            title.line_to(Point::new(28.0, 9.0));
            scene.push(outline(&t, title, None));
        }
        "boundary:package" => {
            let stroke = Stroke {
                color: t.line,
                width: 1.5,
                dash: None,
            };
            package(full, kurbo::Size::new(20.0, 8.0), t.composite_bg, stroke)
                .into_iter()
                .for_each(|p| scene.push(p));
        }
        "note:note" => {
            let stroke = Stroke {
                color: t.line,
                width: 1.5,
                dash: None,
            };
            note(full, 8.0, t.composite_bg, stroke).into_iter().for_each(|p| scene.push(p));
        }
        "json:table" => {
            scene.push(outline(&t, full.to_path(0.1), None));
            for y in [12.0, 22.0] {
                let mut row = BezPath::new();
                row.move_to(Point::new(1.0, y));
                row.line_to(Point::new(W - 1.0, y));
                scene.push(outline(&t, row, None));
            }
            let mut col = BezPath::new();
            col.move_to(Point::new(W / 2.0, 12.0));
            col.line_to(Point::new(W / 2.0, H - 1.0));
            scene.push(outline(&t, col, None));
        }
        "rel:association" => line(&mut scene, &t, Marker::None, Marker::Arrow, None),
        "rel:line" => line(&mut scene, &t, Marker::None, Marker::None, None),
        "rel:circle" => line(&mut scene, &t, Marker::None, Marker::Circle, None),
        "rel:cross" => line(&mut scene, &t, Marker::None, Marker::Cross, None),
        "rel:include" | "rel:extend" => line(&mut scene, &t, Marker::None, Marker::OpenArrow, Some((5.0, 3.0))),
        "rel:generalization" => line(&mut scene, &t, Marker::None, Marker::TriangleHollow, None),
        _ => return None,
    }
    Some(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_icon_has_a_drawing() {
        let pal = super::super::palette::palette();
        for item in pal.sections.iter().flat_map(|s| &s.items) {
            let sc = icon_scene(&item.icon_shape);
            assert!(sc.is_some_and(|s| !s.is_empty()), "no icon for {}", item.icon_shape);
        }
    }
}

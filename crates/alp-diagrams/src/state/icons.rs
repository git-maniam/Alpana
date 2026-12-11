//! Small drawings for the state palette. The colour comes from the Mermaid theme table.

use alp_render::basic_shapes as shapes;
use alp_render::edge::{edge_prims, Marker};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect};

const W: f64 = 56.0;
const H: f64 = 36.0;

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn stroke(width: f64, dash: Option<(f64, f64)>) -> Stroke {
    Stroke { color: ink(), width, dash }
}

fn outline(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path { path: p, fill: None, stroke: Some(stroke(1.5, dash)) }
}

fn solid(p: BezPath) -> Prim {
    Prim::Path { path: p, fill: Some(ink()), stroke: None }
}

fn line(a: Point, b: Point, dash: Option<(f64, f64)>) -> Prim {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    outline(p, dash)
}

/// The icon for a palette `icon_shape` (`state:state`, `note:note`, `edge:transition`, ...).
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    let frame = Rect::new(0.0, 0.0, W, H);
    let mid = Point::new(W / 2.0, H / 2.0);
    match key {
        "state:state" => scene.push(outline(shapes::rounded_rect(frame, 8.0), None)),
        "state:start" => scene.push(solid(shapes::circle(mid, 7.0))),
        "state:end" => {
            for p in shapes::bullseye(mid, 8.0, stroke(1.5, None), ink(), theme_for("default", "classic").inner_end) {
                scene.push(p);
            }
        }
        "state:choice" => scene.push(outline(shapes::diamond(Rect::from_center_size(mid, (28.0, 28.0))), None)),
        "state:fork" => scene.push(solid(shapes::bar(Rect::from_center_size(mid, (44.0, 6.0))))),
        "state:join" => scene.push(solid(shapes::bar(Rect::from_center_size(mid, (6.0, 28.0))))),
        "state:composite" => {
            scene.push(outline(shapes::rounded_rect(frame, 4.0), None));
            scene.push(line(Point::new(0.0, 10.0), Point::new(W, 10.0), None));
            scene.push(outline(shapes::rounded_rect(Rect::new(10.0, 17.0, 32.0, 29.0), 3.0), None));
        }
        "region:divider" => {
            scene.push(outline(shapes::rounded_rect(frame, 4.0), None));
            scene.push(line(Point::new(4.0, H / 2.0), Point::new(W - 4.0, H / 2.0), Some((4.0, 3.0))));
        }
        "note:note" => {
            for p in shapes::note(Rect::new(4.0, 2.0, W - 4.0, H - 2.0), 8.0, theme_for("default", "classic").note_fill, stroke(1.5, None)) {
                scene.push(p);
            }
        }
        "edge:transition" => {
            let route = [Point::new(0.0, H / 2.0), Point::new(W, H / 2.0)];
            for p in edge_prims(&route, stroke(1.5, None), Marker::None, Marker::Arrow, 0.0, ink()) {
                scene.push(p);
            }
        }
        _ => return None,
    }
    Some(scene)
}

//! Small stroke-only drawings for the Block palette (56 x 36 px, like the other kinds' icons).

use super::scene::arrow_paths;
use super::syntax::ArrowDir;
use alp_graphlike::icon_scene as shape_icon;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Rect, Shape};

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn path(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke {
            color: ink(),
            width: 1.5,
            dash,
        }),
    }
}

/// The icon for a palette `icon_shape`: a shape key, `composite`, `space`, `arrow:<direction>`
/// or `edge:<id>`.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    if let Some(d) = key.strip_prefix("arrow:").and_then(ArrowDir::parse) {
        for p in arrow_paths(Rect::new(4.0, 4.0, 52.0, 32.0), &[d]) {
            scene.push(path(p, None));
        }
        return Some(scene);
    }
    match key {
        "composite" => {
            scene.push(path(Rect::new(1.0, 1.0, 55.0, 35.0).to_path(0.1), Some((4.0, 3.0))));
            scene.push(path(Rect::new(7.0, 9.0, 26.0, 27.0).to_path(0.1), None));
            scene.push(path(Rect::new(30.0, 9.0, 49.0, 27.0).to_path(0.1), None));
        }
        "space" => scene.push(path(Rect::new(6.0, 6.0, 50.0, 30.0).to_path(0.1), Some((3.0, 3.0)))),
        _ => return shape_icon(key),
    }
    Some(scene)
}

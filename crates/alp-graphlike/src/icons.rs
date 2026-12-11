//! Small stroke-only drawings for the palette and the shape picker.

use super::shape_paths;
use super::shapes;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

const INK: Color = Color(0, 0, 0, 255);

fn stroke(width: f64, dash: Option<(f64, f64)>) -> Option<Stroke> {
    Some(Stroke {
        color: INK,
        width,
        dash,
    })
}

fn path(p: BezPath, width: f64, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path {
        path: p,
        fill: None,
        stroke: stroke(width, dash),
    }
}

/// The icon for a palette `icon_shape`: a shape key, `subgraph` or `edge:<id>`.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    if let Some(id) = key.strip_prefix("edge:") {
        edge_icon(&mut scene, id);
    } else if key == "subgraph" {
        let r = Rect::new(0.0, 0.0, 56.0, 36.0);
        scene.push(path(r.to_path(0.1), 1.5, Some((4.0, 3.0))));
        let mut title = BezPath::new();
        title.move_to(Point::new(8.0, 9.0));
        title.line_to(Point::new(28.0, 9.0));
        scene.push(path(title, 1.5, None));
    } else {
        let def = shapes::by_key(key)?;
        let o = shape_paths::outline(def.geom, Rect::new(0.0, 0.0, 56.0, 36.0));
        scene.push(path(o.outline, 1.5, None));
        for d in o.details {
            scene.push(path(d, 1.5, None));
        }
        for a in o.accents {
            scene.push(path(a, 1.5, None));
        }
    }
    Some(scene)
}

fn head(p: &mut BezPath, tip: Point, dir: f64) {
    p.move_to(Point::new(tip.x - dir * 8.0, tip.y - 5.0));
    p.line_to(tip);
    p.line_to(Point::new(tip.x - dir * 8.0, tip.y + 5.0));
}

fn marker(scene: &mut Scene, at: Point, dir: f64, kind: &str) {
    match kind {
        "arrow" => {
            let mut h = BezPath::new();
            head(&mut h, at, dir);
            scene.push(path(h, 1.5, None));
        }
        "circle" => {
            let c = kurbo::Circle::new(Point::new(at.x - dir * 4.0, at.y), 4.0);
            scene.push(path(c.to_path(0.1), 1.5, None));
        }
        "cross" => {
            let (cx, cy) = (at.x - dir * 4.0, at.y);
            let mut x = BezPath::new();
            x.move_to(Point::new(cx - 4.0, cy - 4.0));
            x.line_to(Point::new(cx + 4.0, cy + 4.0));
            x.move_to(Point::new(cx - 4.0, cy + 4.0));
            x.line_to(Point::new(cx + 4.0, cy - 4.0));
            scene.push(path(x, 1.5, None));
        }
        _ => {}
    }
}

fn edge_icon(scene: &mut Scene, id: &str) {
    let (line, start, end) = match id {
        "arrow" => ("solid", "none", "arrow"),
        "open" => ("solid", "none", "none"),
        "dotted-arrow" => ("dotted", "none", "arrow"),
        "dotted" => ("dotted", "none", "none"),
        "thick-arrow" => ("thick", "none", "arrow"),
        "thick" => ("thick", "none", "none"),
        "invisible" => ("invisible", "none", "none"),
        "circle-end" => ("solid", "none", "circle"),
        "cross-end" => ("solid", "none", "cross"),
        "bidirectional" => ("solid", "arrow", "arrow"),
        "bi-circle" => ("solid", "circle", "circle"),
        "bi-cross" => ("solid", "cross", "cross"),
        _ => ("solid", "none", "arrow"),
    };
    let (x0, x1, y) = (0.0, 56.0, 18.0);
    let (width, dash) = match line {
        "dotted" => (1.5, Some((2.0, 3.0))),
        "thick" => (3.0, None),
        "invisible" => (1.5, Some((1.0, 5.0))),
        _ => (1.5, None),
    };
    let mut l = BezPath::new();
    l.move_to(Point::new(x0, y));
    l.line_to(Point::new(x1, y));
    scene.push(path(l, width, dash));
    marker(scene, Point::new(x0, y), -1.0, start);
    marker(scene, Point::new(x1, y), 1.0, end);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_icon_has_a_drawing() {
        let mut items: Vec<_> = crate::palette::shape_sections(&[])
            .into_iter()
            .flat_map(|s| s.items)
            .collect();
        items.extend(crate::palette::edge_items(&[]));
        items.push(crate::palette::container_item(
            "subgraph",
            "Subgraph",
            &[],
            "subgraph … end",
            "subgraph",
            Vec::new(),
        ));
        for item in &items {
            let sc = icon_scene(&item.icon_shape);
            assert!(
                sc.is_some_and(|s| !s.is_empty()),
                "no icon for {}",
                item.icon_shape
            );
        }
    }
}

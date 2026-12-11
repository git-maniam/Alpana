//! Small stroke-only drawings for the ER palette (56 x 36 px, like the other kinds' icons).

use super::syntax::Card;
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Vec2};

/// The ink of the icons: Mermaid's default line colour (the UI tints icons itself).
fn ink() -> Color {
    theme_for("default", "classic").line
}

/// What hollow markers are filled with.
fn paper() -> Color {
    theme_for("default", "classic").node_fill
}

fn stroke(dash: Option<(f64, f64)>) -> Stroke {
    Stroke { color: ink(), width: 1.5, dash }
}

fn path(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path { path: p, fill: None, stroke: Some(stroke(dash)) }
}

fn line(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

fn marker(c: Card) -> Marker {
    match c {
        Card::ExactlyOne => Marker::CrowExactlyOne,
        Card::ZeroOrOne => Marker::CrowZeroOrOne,
        Card::OneOrMore => Marker::CrowOneOrMore,
        Card::ZeroOrMore => Marker::CrowZeroOrMore,
    }
}

/// The icon for a palette `icon_shape`: `entity`, `entity-attrs`, `entity-alias`, `subgraph` or
/// `rel:<left>:<right>:<identifying>` with cardinality keys.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    match key {
        "entity" | "entity-attrs" | "entity-alias" => entity(&mut scene, key),
        "subgraph" => {
            scene.push(path(Rect::new(0.0, 0.0, 56.0, 36.0).to_path(0.1), Some((4.0, 3.0))));
            scene.push(path(line(Point::new(8.0, 9.0), Point::new(28.0, 9.0)), None));
        }
        _ => {
            let mut parts = key.strip_prefix("rel:")?.split(':');
            let left = Card::from_key(parts.next()?)?;
            let right = Card::from_key(parts.next()?)?;
            let identifying = parts.next()? == "1";
            relationship(&mut scene, left, right, identifying);
        }
    }
    Some(scene)
}

fn entity(scene: &mut Scene, key: &str) {
    let r = Rect::new(4.0, 2.0, 52.0, 34.0);
    scene.push(path(r.to_path(0.1), None));
    scene.push(path(line(Point::new(4.0, 12.0), Point::new(52.0, 12.0)), None));
    // The title bar: wider for a plain name, shorter for an alias.
    let w = if key == "entity-alias" { 12.0 } else { 20.0 };
    scene.push(path(line(Point::new(28.0 - w / 2.0, 7.0), Point::new(28.0 + w / 2.0, 7.0)), None));
    if key == "entity-attrs" {
        for y in [18.0, 24.0, 30.0] {
            scene.push(path(line(Point::new(9.0, y), Point::new(25.0, y)), None));
            scene.push(path(line(Point::new(30.0, y), Point::new(45.0, y)), None));
        }
    }
}

fn relationship(scene: &mut Scene, left: Card, right: Card, identifying: bool) {
    let (a, b) = (Point::new(2.0, 18.0), Point::new(54.0, 18.0));
    let dash = if identifying { None } else { Some((5.0, 4.0)) };
    scene.push(path(line(a, b), dash));
    let w = 1.5;
    for p in edge::marker_prims(marker(left), a, Vec2::new(-1.0, 0.0), ink(), paper(), w) {
        scene.push(p);
    }
    for p in edge::marker_prims(marker(right), b, Vec2::new(1.0, 0.0), ink(), paper(), w) {
        scene.push(p);
    }
}

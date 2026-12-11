//! Gesture and scene tests for User Journey: placement, slots, indicator, behaviour.

use super::layout::{layout, Frame, ROW_H};
use super::model::Journey;
use super::place::{behaviour, indicator, placement, slot};
use super::scene::build_scene;
use super::tests::parse;
use alp_core::layout::{DragAxis, SceneContext};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_render::text::ApproxMeasurer;
use alp_render::{Lod, Prim};
use kurbo::{Point, Rect, Vec2};
use std::collections::HashMap;

const SRC: &str = "journey\n    title T\n    section A\n        a1: 5: Me\n        a2: 3: Me, Cat\n    section B\n        b1: 1: Cat\n        b2: 4: Me\n";

fn task(j: &Journey, name: &str) -> ElementId {
    j.tasks().find(|(_, _, t)| t.name == name).unwrap().2.eid
}

fn section(j: &Journey, name: &str) -> ElementId {
    j.sections.iter().find(|s| s.name == name).unwrap().eid
}

fn setup() -> (Journey, alp_core::Geometry) {
    let (j, _) = parse(SRC);
    let g = layout(&j);
    (j, g)
}

fn moved(g: &alp_core::Geometry, id: ElementId, d: Vec2) -> Vec<(ElementId, Rect)> {
    vec![(id, g.rects[&id] + d)]
}

#[test]
fn behaviour_per_element() {
    let (j, _) = setup();
    assert_eq!(behaviour(&j, task(&j, "a1")).drag, DragAxis::Free);
    assert!(behaviour(&j, task(&j, "a1")).resize.is_empty());
    assert_eq!(behaviour(&j, section(&j, "A")).drag, DragAxis::Horizontal);
    assert_eq!(behaviour(&j, j.actors[0].eid).drag, DragAxis::Free);
}

#[test]
fn a_small_drag_changes_nothing() {
    let (j, g) = setup();
    let id = task(&j, "a2");
    assert_eq!(placement(&j, &g, &moved(&g, id, Vec2::new(3.0, 5.0))), None);
}

#[test]
fn dragging_sideways_reorders_and_crosses_sections() {
    let (j, g) = setup();
    let (a1, a2, b1) = (task(&j, "a1"), task(&j, "a2"), task(&j, "b1"));
    // a2 over the left half of a1: before a1.
    let dx = g.rects[&a1].x0 - g.rects[&a2].center().x + 10.0;
    assert_eq!(
        placement(&j, &g, &moved(&g, a2, Vec2::new(dx, 0.0))),
        Some(ModelCommand::Reorder {
            id: a2,
            before: Some(a1)
        })
    );
    // a1 onto b1's left half: into section B before b1.
    let dx = g.rects[&b1].x0 - g.rects[&a1].center().x + 10.0;
    assert_eq!(
        placement(&j, &g, &moved(&g, a1, Vec2::new(dx, 0.0))),
        Some(ModelCommand::Reorder {
            id: a1,
            before: Some(b1)
        })
    );
    // a1 far right: the end of section B.
    let far = g.rects[&task(&j, "b2")].x1 + 200.0 - g.rects[&a1].center().x;
    assert_eq!(
        placement(&j, &g, &moved(&g, a1, Vec2::new(far, 0.0))),
        Some(ModelCommand::Reparent {
            ids: vec![a1],
            parent: Some(section(&j, "B"))
        })
    );
}

#[test]
fn dragging_up_and_down_changes_the_score_in_whole_rows() {
    let (j, g) = setup();
    let a2 = task(&j, "a2");
    let score = |v: i64| ModelCommand::SetProperty {
        ids: vec![a2],
        key: "score".into(),
        value: PropValue::Int(v),
    };
    assert_eq!(
        placement(&j, &g, &moved(&g, a2, Vec2::new(0.0, -ROW_H))),
        Some(score(4))
    );
    assert_eq!(
        placement(&j, &g, &moved(&g, a2, Vec2::new(0.0, 2.2 * ROW_H))),
        Some(score(1))
    );
    // Past the ends it stops at 5 and 1.
    assert_eq!(
        placement(&j, &g, &moved(&g, a2, Vec2::new(0.0, -9.0 * ROW_H))),
        Some(score(5))
    );
    // A task already at the limit does not change.
    let a1 = task(&j, "a1");
    assert_eq!(
        placement(&j, &g, &moved(&g, a1, Vec2::new(0.0, -ROW_H))),
        None
    );
}

#[test]
fn a_diagonal_drag_is_one_batch() {
    let (j, g) = setup();
    let (a1, a2) = (task(&j, "a1"), task(&j, "a2"));
    let dx = g.rects[&a1].x0 - g.rects[&a2].center().x + 10.0;
    let cmd = placement(&j, &g, &moved(&g, a2, Vec2::new(dx, -ROW_H))).unwrap();
    assert_eq!(
        cmd,
        ModelCommand::Batch(vec![
            ModelCommand::Reorder {
                id: a2,
                before: Some(a1)
            },
            ModelCommand::SetProperty {
                ids: vec![a2],
                key: "score".into(),
                value: PropValue::Int(4)
            },
        ])
    );
}

#[test]
fn dragging_a_section_reorders_it() {
    let (j, g) = setup();
    let (a, b) = (section(&j, "A"), section(&j, "B"));
    let dx = g.rects[&a].x0 - g.rects[&b].center().x + 10.0;
    assert_eq!(
        placement(&j, &g, &moved(&g, b, Vec2::new(dx, 0.0))),
        Some(ModelCommand::Reorder {
            id: b,
            before: Some(a)
        })
    );
    assert_eq!(placement(&j, &g, &moved(&g, a, Vec2::new(-5.0, 0.0))), None);
}

#[test]
fn an_actor_chip_dropped_on_a_task_adds_the_actor() {
    let (j, g) = setup();
    let cat = j.actors.iter().find(|a| a.name == "Cat").unwrap().eid;
    let a1 = task(&j, "a1");
    let target = g.rects[&a1].center();
    let r = g.rects[&cat];
    let d = target - r.center();
    let cmd = placement(&j, &g, &moved(&g, cat, d)).unwrap();
    assert_eq!(
        cmd,
        ModelCommand::AddElement {
            kind: ElementKind::new("actor"),
            id_hint: None,
            props: vec![("label".into(), PropValue::Str("Cat".into()))],
            parent: Some(a1),
        }
    );
    // Dropped on empty space: nothing.
    assert_eq!(
        placement(&j, &g, &moved(&g, cat, Vec2::new(0.0, 900.0))),
        None
    );
}

fn add(kind: &str) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: vec![
            ("label".into(), PropValue::Str("N".into())),
            ("score".into(), PropValue::Int(3)),
        ],
        parent: None,
    }
}

fn prop(cmd: &ModelCommand, key: &str) -> Option<PropValue> {
    match cmd {
        ModelCommand::AddElement { props, .. } => {
            props.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
        }
        _ => None,
    }
}

#[test]
fn a_task_dropped_on_a_column_gets_its_section_index_and_score_row() {
    let (j, g) = setup();
    let f = Frame::of(&j);
    let b1 = g.rects[&task(&j, "b1")];
    // Left half of b1, in the top row of the lane: index 0 of B, score 5.
    let at = Point::new(b1.x0 + 5.0, f.lane_y + 3.0);
    let cmd = slot(&j, &g, &add("task"), at).unwrap();
    assert_eq!(prop(&cmd, "index"), Some(PropValue::Int(0)));
    assert_eq!(prop(&cmd, "score"), Some(PropValue::Int(5)));
    match &cmd {
        ModelCommand::AddElement { parent, .. } => assert_eq!(*parent, Some(section(&j, "B"))),
        _ => unreachable!(),
    }
    // Right of b1, above the lane: index 1, the palette's score stays.
    let at = Point::new(b1.x1 - 5.0, f.card_y + 5.0);
    let cmd = slot(&j, &g, &add("task"), at).unwrap();
    assert_eq!(prop(&cmd, "index"), Some(PropValue::Int(1)));
    assert_eq!(prop(&cmd, "score"), Some(PropValue::Int(3)));
}

#[test]
fn a_section_dropped_between_sections_gets_the_index() {
    let (j, g) = setup();
    let a = g.rects[&section(&j, "A")];
    let at = Point::new(a.x1 + 2.0, 10.0);
    let cmd = slot(&j, &g, &add("section"), at).unwrap();
    assert_eq!(prop(&cmd, "index"), Some(PropValue::Int(1)));
}

#[test]
fn an_actor_dropped_off_a_task_is_left_for_apply_to_refuse() {
    let (j, g) = setup();
    let cmd = slot(&j, &g, &add("actor"), Point::new(-500.0, -500.0)).unwrap();
    let mut work = j.clone();
    let err = alp_core::DiagramModel::apply(&mut work, &cmd).unwrap_err();
    assert!(matches!(err, alp_core::model::ModelError::Invalid(_)), "{err:?}");
    let on = g.rects[&task(&j, "a1")].center();
    let cmd = slot(&j, &g, &add("actor"), on).unwrap();
    assert!(matches!(
        &cmd,
        ModelCommand::AddElement { parent: Some(p), .. } if *p == task(&j, "a1")
    ));
}

#[test]
fn the_indicator_is_a_vertical_bar_between_columns() {
    let (j, g) = setup();
    let b1 = g.rects[&task(&j, "b1")];
    let (p0, p1) = indicator(&j, &g, None, Point::new(b1.x0 + 3.0, 50.0)).unwrap();
    assert_eq!(p0.x, p1.x);
    assert!(p0.x < b1.x0 && p1.y > p0.y);
    let (q0, _) = indicator(&j, &g, Some(task(&j, "a1")), Point::new(b1.x1 + 400.0, 50.0)).unwrap();
    assert!(q0.x > g.rects[&task(&j, "b2")].x1);
    assert!(indicator(&j, &g, Some(j.actors[0].eid), Point::new(0.0, 0.0)).is_none());
}

fn scene_of(j: &Journey, g: &alp_core::Geometry, lod: Lod, preview: &HashMap<ElementId, Rect>) -> usize {
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let cx = SceneContext {
 styles: alp_core::no_styles(),
        lod,
        visible: None,
        preview,
        measurer: &ApproxMeasurer,
        config: &cfg,
    };
    build_scene(j, g, &cx).len()
}

#[test]
fn the_scene_shrinks_with_the_level_of_detail() {
    let (j, g) = setup();
    let none = HashMap::new();
    let full = scene_of(&j, &g, Lod::Full, &none);
    let bars = scene_of(&j, &g, Lod::Bars, &none);
    let plain = scene_of(&j, &g, Lod::Plain, &none);
    assert!(full > bars && bars > plain && plain > 0, "{full} {bars} {plain}");
    assert_eq!(scene_of(&Journey::new(), &layout(&Journey::new()), Lod::Full, &none), 0);
}

/// The y of the first face circle drawn (the first circle with radius 15).
fn first_face_y(j: &Journey, g: &alp_core::Geometry, preview: &HashMap<ElementId, Rect>) -> f64 {
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let cx = SceneContext {
 styles: alp_core::no_styles(),
        lod: Lod::Full,
        visible: None,
        preview,
        measurer: &ApproxMeasurer,
        config: &cfg,
    };
    for p in &build_scene(j, g, &cx).prims {
        if let Prim::Path { path, fill: Some(_), stroke: Some(s), .. } = p {
            if (s.width - 1.5).abs() < 1e-9 {
                let b = kurbo::Shape::bounding_box(path);
                if (b.width() - 30.0).abs() < 0.5 {
                    return b.center().y;
                }
            }
        }
    }
    panic!("no face drawn");
}

#[test]
fn the_face_sits_at_its_score_and_follows_a_drag() {
    let (j, g) = setup();
    let f = Frame::of(&j);
    let a1 = task(&j, "a1");
    let none = HashMap::new();
    assert!((first_face_y(&j, &g, &none) - f.face_y(5.0)).abs() < 0.5);
    let mut preview = HashMap::new();
    preview.insert(a1, g.rects[&a1] + Vec2::new(0.0, 2.0 * ROW_H));
    assert!((first_face_y(&j, &g, &preview) - f.face_y(3.0)).abs() < 0.5);
}

//! Layout, gestures, scene and refusal tests for Kanban.

use super::layout::layout;
use super::model::Board;
use super::place;
use super::scene::build_scene;
use super::tests::parse;
use alp_core::layout::{DragAxis, SceneContext};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_render::text::ApproxMeasurer;
use alp_render::{Lod, Prim};
use kurbo::{Point, Vec2};
use std::collections::HashMap;

const BOARD: &str = "kanban\n  a[A]\n    t1[One]@{ priority: High, ticket: X-1 }\n    t2[Two]\n  b[B]\n    t3[Three]\n  c[C]\n";

fn board() -> (Board, alp_core::Geometry) {
    let (b, _) = parse(BOARD);
    let g = layout(&b, &ApproxMeasurer);
    (b, g)
}

fn id(b: &Board, m: &str) -> ElementId {
    b.nodes()
        .find(|(_, n)| n.id.as_deref() == Some(m))
        .expect(m)
        .1
        .eid
}

#[test]
fn columns_sit_side_by_side_and_cards_stack() {
    let (b, g) = board();
    let (a, bb, c) = (g.rects[&id(&b, "a")], g.rects[&id(&b, "b")], g.rects[&id(&b, "c")]);
    assert!(a.x1 < bb.x0 && bb.x1 < c.x0);
    assert_eq!((a.y0, a.y1), (bb.y0, bb.y1), "columns share one height");
    let (t1, t2) = (g.rects[&id(&b, "t1")], g.rects[&id(&b, "t2")]);
    assert!(t1.y1 < t2.y0);
    assert!(a.contains(t1.center()) && a.contains(t2.center()));
    assert!(t2.y1 < a.y1, "the add slot fits below the last card");
}

#[test]
fn behaviour_per_element() {
    let (b, _) = board();
    let col = place::behaviour(&b, id(&b, "a"));
    assert_eq!(col.drag, DragAxis::Horizontal);
    assert!(col.resize.is_empty());
    let card = place::behaviour(&b, id(&b, "t1"));
    assert_eq!(card.drag, DragAxis::Free);
    assert!(card.resize.is_empty());
}

#[test]
fn a_dragged_card_becomes_reorder_or_reparent() {
    let (b, g) = board();
    let (t1, t2, t3) = (id(&b, "t1"), id(&b, "t2"), id(&b, "t3"));
    // Below t2 in its own column: goes to the end of the column.
    let r2 = g.rects[&t2];
    let r1 = g.rects[&t1];
    let to = r1 + Vec2::new(0.0, r2.y1 - r1.center().y + 10.0);
    assert_eq!(
        place::placement(&b, &g, &[(t1, to)]),
        Some(ModelCommand::Reorder { id: t1, before: None })
    );
    // Above t3 in the next column: before it.
    let r3 = g.rects[&t3];
    let to = r1 + Vec2::new(r3.center().x - r1.center().x, r3.y0 - r1.center().y + 1.0);
    assert_eq!(
        place::placement(&b, &g, &[(t1, to)]),
        Some(ModelCommand::Reorder { id: t1, before: Some(t3) })
    );
    // Into the empty column: the end of that column.
    let rc = g.rects[&id(&b, "c")];
    let to = r1 + Vec2::new(rc.center().x - r1.center().x, 80.0);
    assert_eq!(
        place::placement(&b, &g, &[(t1, to)]),
        Some(ModelCommand::Reparent { ids: vec![t1], parent: Some(id(&b, "c")) })
    );
    // Not moved: no command.
    assert_eq!(place::placement(&b, &g, &[(t1, r1 + Vec2::new(2.0, 1.0))]), None);
}

#[test]
fn a_dragged_column_is_reordered_by_its_centre() {
    let (b, g) = board();
    let (a, c) = (id(&b, "a"), id(&b, "c"));
    let rc = g.rects[&c];
    let ra = g.rects[&a];
    let to = ra + Vec2::new(rc.center().x - ra.center().x + 5.0, 0.0);
    assert_eq!(
        place::placement(&b, &g, &[(a, to)]),
        Some(ModelCommand::Reorder { id: a, before: None })
    );
    let bb = id(&b, "b");
    let to = rc + Vec2::new(g.rects[&bb].x0 - rc.center().x, 0.0);
    assert_eq!(
        place::placement(&b, &g, &[(c, to)]),
        Some(ModelCommand::Reorder { id: c, before: Some(bb) })
    );
}

fn add(kind: &str) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: vec![("label".into(), PropValue::Str("N".into()))],
        parent: None,
    }
}

fn index_of(cmd: &ModelCommand) -> (Option<i64>, Option<ElementId>) {
    match cmd {
        ModelCommand::AddElement { props, parent, .. } => (
            props.iter().find_map(|(k, v)| match (k.as_str(), v) {
                ("index", PropValue::Int(i)) => Some(*i),
                _ => None,
            }),
            *parent,
        ),
        _ => panic!("not an add"),
    }
}

#[test]
fn slot_command_reads_the_column_and_the_index_from_the_point() {
    let (b, g) = board();
    let (t1, t2) = (g.rects[&id(&b, "t1")], g.rects[&id(&b, "t2")]);
    let between = Point::new(t1.center().x, (t1.y1 + t2.y0) / 2.0);
    let cmd = place::slot(&b, &g, &add("task"), between).unwrap();
    assert_eq!(index_of(&cmd), (Some(1), Some(id(&b, "a"))));
    let below = Point::new(t1.center().x, t2.y1 + 5.0);
    assert_eq!(index_of(&place::slot(&b, &g, &add("task"), below).unwrap()).0, Some(2));
    // Between two columns picks the nearest.
    let gap = Point::new(g.rects[&id(&b, "a")].x1 + 6.0, 80.0);
    assert!(index_of(&place::slot(&b, &g, &add("task"), gap).unwrap()).1.is_some());
    // A column: index by x.
    let rb = g.rects[&id(&b, "b")];
    let cmd = place::slot(&b, &g, &add("column"), Point::new(rb.x1 + 3.0, 0.0)).unwrap();
    assert_eq!(index_of(&cmd), (Some(2), None));
    // Other commands are left alone.
    let del = ModelCommand::RemoveElements { ids: vec![], keep_children: false };
    assert_eq!(place::slot(&b, &g, &del, between), None);
}

#[test]
fn the_indicator_follows_the_slot() {
    let (b, g) = board();
    let (t1, t2) = (g.rects[&id(&b, "t1")], g.rects[&id(&b, "t2")]);
    let (p, q) = place::indicator(&b, &g, None, Point::new(t1.center().x, t2.y0 - 1.0)).unwrap();
    assert!(p.y > t1.y1 && p.y < t2.y0 && p.y == q.y && p.x < q.x);
    let (p, q) = place::indicator(&b, &g, Some(id(&b, "a")), Point::new(g.rects[&id(&b, "c")].center().x, 0.0)).unwrap();
    assert!(p.x == q.x && p.y < q.y);
    assert!(place::indicator(&Board::new(), &Default::default(), None, Point::ZERO).is_none());
}

#[test]
fn refusals_carry_a_reason() {
    let (mut b, _) = board();
    let bad = ModelCommand::SetProperty {
        ids: vec![id(&b, "t1")],
        key: "label".into(),
        value: PropValue::Str("\"quoted\" (and bracketed)".into()),
    };
    assert!(matches!(b.apply(&bad), Err(ModelError::Invalid(_))));
    let empty = ModelCommand::Batch(vec![add("task"), add("task")]);
    let mut none = Board::new();
    assert_eq!(none.apply(&empty), Err(ModelError::Invalid("Add a column first.".into())));
    let dup = ModelCommand::SetProperty {
        ids: vec![id(&b, "t1")],
        key: "id".into(),
        value: PropValue::Str("t2".into()),
    };
    assert!(matches!(b.apply(&dup), Err(ModelError::Invalid(_))));
    let col_prop = ModelCommand::SetProperty {
        ids: vec![id(&b, "a")],
        key: "priority".into(),
        value: PropValue::Str("High".into()),
    };
    assert_eq!(b.apply(&col_prop), Err(ModelError::Unsupported));
    // A failed batch leaves the model unchanged.
    let before = b.clone();
    let batch = ModelCommand::Batch(vec![
        ModelCommand::RemoveElements { ids: vec![id(&b, "t1")], keep_children: false },
        ModelCommand::Reorder { id: ElementId(999), before: None },
    ]);
    assert!(b.apply(&batch).is_err());
    assert_eq!(b, before);
}

fn scene_of(src: &str, lod: Lod) -> alp_render::Scene {
    let (b, _) = parse(src);
    let g = layout(&b, &ApproxMeasurer);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let preview = HashMap::new();
    let cx = SceneContext {
 styles: alp_core::no_styles(), lod, visible: None, preview: &preview, measurer: &ApproxMeasurer, config: &cfg };
    build_scene(&b, &g, &cx)
}

#[test]
fn scene_draws_stripes_text_and_the_add_slot() {
    let theme = alp_render::mermaid_theme::theme_for("default", "classic");
    let scene = scene_of(BOARD, Lod::Full);
    let texts: Vec<&str> = scene
        .prims
        .iter()
        .filter_map(|p| match p {
            Prim::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    for want in ["A", "One", "X-1", "+ Add task"] {
        assert!(texts.contains(&want), "{want} in {texts:?}");
    }
    let high = theme.kanban.stripe("High").unwrap();
    assert!(scene.prims.iter().any(|p| matches!(
        p,
        Prim::Path { stroke: Some(s), fill: None, .. } if s.color == high && s.width == 4.0
    )));
    for lod in [Lod::Bars, Lod::Plain] {
        assert!(!scene_of(BOARD, lod).is_empty());
    }
    assert!(scene_of("kanban\n", Lod::Full).is_empty());
}

#[test]
fn the_add_slot_is_a_button_for_a_plain_task() {
    let (b, g) = board();
    let col = g.rects[&id(&b, "a")];
    let last = g.rects[&id(&b, "t2")];
    let slot = super::layout::add_slot(col, Some(last.y1), 0.0);
    assert_eq!(place::slot_button(&b, &g, slot.center()), Some("task:plain"));
    assert_eq!(place::slot_button(&b, &g, last.center()), None, "a card is no button");
    assert_eq!(place::slot_button(&b, &g, Point::new(col.x0 + 1.0, slot.center().y)), None, "the inset");
    // The slot of the second column is below its own last card.
    let slot_b = super::layout::add_slot(g.rects[&id(&b, "b")], Some(g.rects[&id(&b, "t3")].y1), 0.0);
    assert_eq!(place::slot_button(&b, &g, slot_b.center()), Some("task:plain"));
    // An empty column keeps its slot under the header.
    let c = g.rects[&id(&b, "c")];
    let head = super::layout::header_height(&b, &ApproxMeasurer);
    let slot_c = super::layout::add_slot(c, None, c.y0 + head);
    assert_eq!(place::slot_button(&b, &g, slot_c.center()), Some("task:plain"));
    // A click there adds to that column, at the end.
    let cmd = place::slot(&b, &g, &add("task"), slot_c.center()).unwrap();
    assert_eq!(index_of(&cmd).0, Some(0));
    // Through the kind.
    let hit = super::KIND.slot_button(&b, &g, slot.center());
    assert_eq!(hit, Some("task:plain"));
}

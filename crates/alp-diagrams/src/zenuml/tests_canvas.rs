//! Layout, scene, slot and behaviour tests on parsed models (no editor).

use super::model::{ItemKind, Zenuml};
use super::tests::parse_ok;
use super::{layout, place, scene};
use alp_core::layout::{DragAxis, Geometry, SceneContext};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_render::text::ApproxMeasurer;
use alp_render::Lod;
use kurbo::Point;
use std::collections::HashMap;

const DOC: &str = "zenuml\n    @Actor A\n    B\n    C\n    A->B.run(1) {\n        B->C: two\n        if(ok) {\n            C->B: three\n        } else {\n            B.self()\n        }\n        return done\n    }\n    A.top()\n";

fn laid_out(text: &str) -> (Zenuml, Geometry) {
    let m = parse_ok(text);
    let g = layout::auto_layout(&m, &ApproxMeasurer);
    (m, g)
}

fn config() -> EffectiveConfig {
    let empty = serde_json::json!({});
    EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    )
}

#[test]
fn every_element_has_a_rect_and_columns_follow_the_order() {
    let (m, g) = laid_out(DOC);
    for e in m.elements() {
        assert!(g.rects.contains_key(&e.id), "{} has no rect", e.layout_key);
    }
    let x = |n: &str| g.rects[&m.participants[m.find(n).unwrap()].eid].center().x;
    assert!(x("_STARTER_") < x("A") && x("A") < x("B") && x("B") < x("C"));
    for e in m.elements().iter().filter(|e| e.ends.is_some()) {
        assert!(g.routes.contains_key(&e.id), "{} has no route", e.layout_key);
    }
}

#[test]
fn rows_stack_downwards_in_source_order() {
    let (m, g) = laid_out(DOC);
    let ys: Vec<f64> = m
        .items
        .iter()
        .filter(|i| i.is_message())
        .map(|i| g.rects[&i.eid].center().y)
        .collect();
    assert_eq!(ys.len(), 6);
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
    let frame = m.items.iter().find(|i| matches!(i.kind, ItemKind::Open(_))).unwrap();
    let inner = m.items.iter().find(|i| matches!(&i.kind, ItemKind::Async(a) if a.text == "three")).unwrap();
    let (f, r) = (g.rects[&frame.eid], g.rects[&inner.eid]);
    assert!(f.y0 < r.y0 && r.y1 < f.y1 && f.x0 < r.x0 && r.x1 < f.x1, "{f:?} holds {r:?}");
}

#[test]
fn a_long_label_pushes_its_neighbours_apart() {
    let gap = |text: &str| {
        let (m, g) = laid_out(text);
        g.rects[&m.participants[m.find("B").unwrap()].eid].center().x
            - g.rects[&m.participants[m.find("A").unwrap()].eid].center().x
    };
    let short = gap("zenuml\n    A->B: hi\n");
    let long = gap("zenuml\n    A->B: a considerably longer message label than the other one\n");
    assert!(long > short);
}

#[test]
fn layout_is_deterministic_and_total_on_degenerate_input() {
    let (_, a) = laid_out(DOC);
    let (_, b) = laid_out(DOC);
    assert_eq!(a.rects.len(), b.rects.len());
    for (k, r) in &a.rects {
        assert_eq!(*r, b.rects[k]);
    }
    let (m, g) = laid_out("zenuml\n");
    assert!(m.elements().is_empty() && g.rects.is_empty());
}

#[test]
fn the_scene_draws_at_every_level_of_detail_and_honours_culling() {
    let (m, g) = laid_out(DOC);
    let cfg = config();
    let preview = HashMap::new();
    let draw = |lod, visible: Option<&std::collections::HashSet<alp_core::ElementId>>| {
        let cx = SceneContext {
 styles: alp_core::no_styles(), lod, visible, preview: &preview, measurer: &ApproxMeasurer, config: &cfg };
        scene::build_scene(&m, &g, &cx)
    };
    for lod in [Lod::Full, Lod::Bars, Lod::Plain] {
        assert!(!draw(lod, None).is_empty(), "{lod:?}");
    }
    let none = std::collections::HashSet::new();
    assert!(draw(Lod::Full, Some(&none)).len() < draw(Lod::Full, None).len());
}

#[test]
fn behaviours_follow_the_element_kind() {
    let (m, _) = laid_out(DOC);
    let part = m.participants[1].eid;
    let msg = m.items.iter().find(|i| i.is_message()).unwrap().eid;
    let frag = m.items.iter().find(|i| matches!(i.kind, ItemKind::Open(_))).unwrap().eid;
    let branch = m.items.iter().find(|i| matches!(i.kind, ItemKind::Branch(_))).unwrap().eid;
    assert_eq!(place::behaviour(&m, part).drag, DragAxis::Locked);
    assert_eq!(place::behaviour(&m, msg).drag, DragAxis::Vertical);
    assert_eq!(place::behaviour(&m, frag).drag, DragAxis::Vertical);
    assert_eq!(place::behaviour(&m, branch).drag, DragAxis::Locked);
    assert_eq!(place::behaviour(&m, alp_core::ElementId(u64::MAX)).drag, DragAxis::Locked);
}

fn connect_at(m: &Zenuml, from: &str, to: &str, at: Point, g: &Geometry) -> ModelCommand {
    let cmd = ModelCommand::Connect {
        from: m.participants[m.find(from).unwrap()].eid,
        to: m.participants[m.find(to).unwrap()].eid,
        props: Vec::new(),
    };
    place::slot_command(m, g, &cmd, at).expect("a slot command")
}

#[test]
fn a_message_released_inside_a_block_is_nested_in_it() {
    let (m, g) = laid_out(DOC);
    // Just below `B->C: two` (inside run's block, whose receiver is B): B->C is implicit.
    let two = m.items.iter().find(|i| matches!(&i.kind, ItemKind::Async(a) if a.text == "two")).unwrap();
    let r = g.rects[&two.eid];
    let at = Point::new(r.x0, r.y1 + 1.0);
    let cmd = connect_at(&m, "B", "C", at, &g);
    let mut m2 = m.clone();
    m2.apply(&cmd).expect("applies");
    let text = m2.serialize(&alp_core::SerializeStyle::default());
    assert!(text.contains("        B->C: two\n        C.method()\n"), "{text}");
    // Released below everything: top level, sent by A so it is written.
    let bottom = g.bounds().unwrap().y1 + 50.0;
    let cmd = connect_at(&m, "C", "A", Point::new(r.x0, bottom), &g);
    let mut m3 = m.clone();
    m3.apply(&cmd).expect("applies");
    assert!(m3.serialize(&alp_core::SerializeStyle::default()).ends_with("    A.top()\n    C->A.method()\n"));
}

#[test]
fn drops_of_participants_blocks_and_branches_get_their_slot() {
    let (m, g) = laid_out(DOC);
    let b = g.rects[&m.participants[m.find("B").unwrap()].eid];
    let c = g.rects[&m.participants[m.find("C").unwrap()].eid];
    let add = |kind: &str, props: Vec<(&str, PropValue)>| ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        parent: None,
    };
    let slot_of = |cmd: &ModelCommand| match cmd {
        ModelCommand::AddElement { props, .. } => props.iter().find(|(k, _)| k == "index").map(|(_, v)| v.clone()),
        _ => None,
    };
    let at = Point::new((b.center().x + c.center().x) / 2.0, b.center().y);
    let cmd = place::slot_command(&m, &g, &add("participant", vec![]), at).unwrap();
    assert_eq!(slot_of(&cmd), Some(PropValue::Int(2)), "between B and C");
    let inner = m.items.iter().find(|i| matches!(&i.kind, ItemKind::Async(a) if a.text == "three")).unwrap();
    let r = g.rects[&inner.eid];
    let at = Point::new(r.x0 + 5.0, r.center().y);
    let cmd = place::slot_command(&m, &g, &add("branch", vec![("type", PropValue::Str("else".into()))]), at);
    // `else` already exists in this `if`, so the slot is found but apply refuses a second one.
    let cmd = cmd.expect("a branch slot");
    let mut m2 = m.clone();
    assert!(m2.apply(&cmd).is_err());
}

#[test]
fn the_indicator_is_a_vertical_bar_in_the_header_row_and_a_horizontal_one_below() {
    let (m, g) = laid_out(DOC);
    let b = g.rects[&m.participants[m.find("B").unwrap()].eid];
    let c = g.rects[&m.participants[m.find("C").unwrap()].eid];
    let at = Point::new((b.center().x + c.center().x) / 2.0, b.center().y);
    let (p, q) = place::indicator(&m, &g, None, at).expect("a bar");
    assert!(p.x > b.center().x && p.x < c.center().x && (p.x - q.x).abs() < 0.5, "{p:?} {q:?}");
    let first = m.items.iter().find(|i| i.is_message()).unwrap();
    let r = g.rects[&first.eid];
    let (p, q) = place::indicator(&m, &g, None, Point::new(b.center().x, r.y1 + 2.0)).expect("a bar");
    assert!((p.y - q.y).abs() < 0.5 && p.y > r.y0, "{p:?} {q:?}");
}

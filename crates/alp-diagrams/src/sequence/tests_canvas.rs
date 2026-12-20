//! Layout, scene, slot and behaviour tests on parsed models (no editor).

use super::model::{ItemKind, Sequence};
use super::tests::parse_ok;
use super::{layout, place, scene};
use alp_core::layout::{DragAxis, Geometry, SceneContext};
use alp_core::model::DiagramModel;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_render::text::ApproxMeasurer;
use alp_render::Lod;
use kurbo::Point;
use std::collections::HashMap;

const DOC: &str = "sequenceDiagram\n    participant A\n    participant B\n    participant C\n    A->>B: one\n    B->>C: two\n    alt ok\n        C-->>A: three\n    else no\n        A->>A: self\n    end\n    Note over A,C: wide\n";

fn laid_out(text: &str) -> (Sequence, Geometry) {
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
    let x = |id: &str| g.rects[&m.participants[m.find(id).unwrap()].eid].center().x;
    assert!(x("A") < x("B") && x("B") < x("C"));
    for e in m.elements().iter().filter(|e| e.ends.is_some()) {
        assert!(g.routes.contains_key(&e.id), "{} has no route", e.layout_key);
    }
}

#[test]
fn messages_stack_downwards_in_source_order() {
    let (m, g) = laid_out(DOC);
    let ys: Vec<f64> = m
        .items
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Message(_)))
        .map(|i| g.rects[&i.eid].center().y)
        .collect();
    assert_eq!(ys.len(), 4);
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
}

#[test]
fn a_long_label_pushes_its_neighbours_apart() {
    let short = laid_out("sequenceDiagram\n    A->>B: hi\n");
    let long = laid_out("sequenceDiagram\n    A->>B: a considerably longer message label than the other\n");
    let gap = |(m, g): &(Sequence, Geometry)| {
        g.rects[&m.participants[m.find("B").unwrap()].eid].center().x
            - g.rects[&m.participants[m.find("A").unwrap()].eid].center().x
    };
    assert!(gap(&long) > gap(&short));
}

#[test]
fn layout_is_deterministic_and_total_on_degenerate_input() {
    let (_, a) = laid_out(DOC);
    let (_, b) = laid_out(DOC);
    assert_eq!(a.rects.len(), b.rects.len());
    for (k, r) in &a.rects {
        assert_eq!(*r, b.rects[k]);
    }
    let (m, g) = laid_out("sequenceDiagram\n");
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
    let part = m.participants[0].eid;
    let msg = m.items.iter().find(|i| matches!(i.kind, ItemKind::Message(_))).unwrap().eid;
    let note = m.items.iter().find(|i| matches!(i.kind, ItemKind::Note(_))).unwrap().eid;
    let frag = m.items.iter().find(|i| matches!(i.kind, ItemKind::Open(_))).unwrap().eid;
    assert_eq!(place::behaviour(&m, part).drag, DragAxis::Horizontal);
    assert_eq!(place::behaviour(&m, msg).drag, DragAxis::Vertical);
    assert_eq!(place::behaviour(&m, frag).drag, DragAxis::Vertical);
    assert_eq!(place::behaviour(&m, note).drag, DragAxis::Free);
    assert_eq!(place::behaviour(&m, alp_core::ElementId(u64::MAX)).drag, DragAxis::Locked);
}

#[test]
fn drops_land_in_the_slot_under_the_pointer() {
    let (m, g) = laid_out(DOC);
    let b = g.rects[&m.participants[1].eid];
    let a = g.rects[&m.participants[0].eid];
    // A pointer in the header row between A and B proposes an insertion bar between the columns.
    let at = Point::new((a.center().x + b.center().x) / 2.0, a.center().y);
    let (p, q) = place::indicator(&m, &g, None, at).expect("a bar");
    assert!(p.x > a.center().x && p.x < b.center().x && (p.x - q.x).abs() < 0.5, "{p:?} {q:?}");
    // Below the header it is a horizontal bar between messages.
    let m1 = g.rects[&m.items.iter().find(|i| matches!(i.kind, ItemKind::Message(_))).unwrap().eid];
    let (p, q) = place::indicator(&m, &g, None, Point::new(a.center().x, m1.y1 + 4.0)).expect("a bar");
    assert!((p.y - q.y).abs() < 0.5 && p.y > m1.y0, "{p:?} {q:?}");
}

/// The right-most x of the message strokes (width 1.5), with the centre x of participant B.
fn message_reach(text: &str) -> (f64, f64) {
    use alp_render::Prim;
    use kurbo::Shape;
    let (m, g) = laid_out(text);
    let cfg = config();
    let preview = HashMap::new();
    let cx = SceneContext {
 styles: alp_core::no_styles(), lod: Lod::Full, visible: None, preview: &preview, measurer: &ApproxMeasurer, config: &cfg };
    let scene = scene::build_scene(&m, &g, &cx);
    let reach = scene
        .prims
        .iter()
        .filter_map(|p| match p {
            Prim::Path { path, stroke: Some(s), .. } if (s.width - 1.5).abs() < 1e-9 => {
                Some(path.bounding_box().x1)
            }
            _ => None,
        })
        .fold(f64::NEG_INFINITY, f64::max);
    let b = g.rects[&m.participants[1].eid].center().x;
    (reach, b)
}

#[test]
fn an_arrow_into_an_activation_ends_on_the_bar_edge() {
    let head = "sequenceDiagram\n    participant A\n    participant B\n";
    let (plain, b) = message_reach(&format!("{head}    A->>B: x\n"));
    assert!((plain - b).abs() < 1.0, "{plain} vs {b}");
    let (active, b) = message_reach(&format!("{head}    A->>+B: x\n"));
    assert!((active - (b - 5.0)).abs() < 1.0, "{active} vs {b}");
}

const BOXED: &str = "sequenceDiagram\n    box Aqua Front\n        participant A\n        participant B\n    end\n    participant C\n    A->>C: hi\n";

/// Drag participant `who` so its centre lands at `x`, and apply the command the drop stands for.
fn drag_participant(text: &str, who: &str, x: f64) -> Option<String> {
    let (mut m, g) = laid_out(text);
    let id = m.participants[m.find(who).unwrap()].eid;
    let old = g.rects[&id];
    let dx = x - old.center().x;
    let moved = [(id, kurbo::Rect::new(old.x0 + dx, old.y0, old.x1 + dx, old.y1))];
    let cmd = place::placement_command(&m, &g, &moved)?;
    super::edits::apply(&mut m, &cmd).ok()?;
    Some(super::serialize::serialize(&m, &alp_core::model::SerializeStyle::default()))
}

#[test]
fn dragging_a_participant_into_or_out_of_a_box_changes_its_membership() {
    let (m, g) = laid_out(BOXED);
    let cx = |id: &str| g.rects[&m.participants[m.find(id).unwrap()].eid].center().x;
    let frame = g.rects[&m.boxes[0].eid];
    // C dropped on B (inside the frame) joins the box.
    let out = drag_participant(BOXED, "C", cx("B") + 10.0).expect("join");
    assert!(out.contains("participant B\n        participant C\n    end"), "{out}");
    // B dropped beyond the frame, next to C, leaves it.
    let out = drag_participant(BOXED, "B", frame.x1 + 40.0).expect("leave");
    assert!(out.contains("participant A\n    end\n    participant B\n    participant C"), "{out}");
    // A drop inside its own frame only reorders.
    let out = drag_participant(BOXED, "A", cx("B") + 5.0).expect("reorder");
    assert!(out.contains("participant B\n        participant A\n    end"), "{out}");
}

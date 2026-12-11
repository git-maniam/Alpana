//! The M5 canvas contracts seen through [`Editor`] on real kinds, and the structured-journey
//! helpers: default element behaviour, edge rows, `Connect { at }` and one-step drops.
//!
//! Slot rewriting and refusals need a kind that overrides the hooks; the engine tests cover them
//! with a toy kind (`alp-sync/tests/engine.rs`), the kind units cover them with their own.

#[path = "support/structured.rs"]
mod structured;

use alp_core::layout::ElementBehaviour;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};
use structured::*;

fn first_template(kind_header: &str) -> Editor {
    let boot = Editor::new(kind_header);
    let kind = boot.engine().kind().expect("kind registered");
    let template = kind.templates().first().expect("a template");
    Editor::new(template.source)
}

fn default_for(is_edge: bool) -> ElementBehaviour {
    if is_edge {
        ElementBehaviour::EDGE
    } else {
        ElementBehaviour::NODE
    }
}

#[test]
fn free_graph_kinds_keep_the_default_behaviour() {
    let ed = Editor::new("flowchart LR\n    A --> B\n");
    let els = canvas_elements(&ed);
    assert_eq!(els.len(), 3);
    for e in els {
        assert_eq!(e.behaviour, default_for(e.ends.is_some()), "{e:?}");
        if e.ends.is_some() {
            let route = &ed.engine().geometry().routes[&e.id];
            let bbox = route
                .iter()
                .fold(Rect::from_points(route[0], route[0]), |a, p| a.union_pt(*p));
            assert_eq!(e.rect, bbox, "an edge without a row is its route's box");
        }
    }
}

#[test]
fn derived_kinds_without_overrides_get_the_defaults_too() {
    let mut ed = first_template("block\n");
    for e in canvas_elements(&ed) {
        assert_eq!(e.behaviour, default_for(e.ends.is_some()), "{e:?}");
    }
    // A drop runs through the helper as one minimal edit and one undo step.
    let before = ed.source().to_owned();
    let r = drop_item(&mut ed, "block:plain", Point::new(900.0, 0.0));
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert_one_undo_step(&mut ed, &before);
    assert!(ed.engine().element(r.new_elements[0]).is_none(), "undone");
}

#[test]
fn a_connect_with_a_release_point_is_one_new_line() {
    let mut ed = first_template("block\n");
    let a = drop_item(&mut ed, "block:plain", Point::new(900.0, 0.0)).new_elements[0];
    let b = drop_item(&mut ed, "shape:circle", Point::new(900.0, 300.0)).new_elements[0];
    let before = ed.source().to_owned();
    connect_at(&mut ed, a, b, Point::new(900.0, 150.0));
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    // Dragging a derived block reaches `placement_command` or snaps back; neither is a refusal.
    let r = drag_by(&mut ed, a, Vec2::new(40.0, 30.0));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert!(!ed.has_errors(), "{}", ed.source());
}

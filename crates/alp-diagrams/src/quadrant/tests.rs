//! Unit tests for Quadrant Chart parser, serializer, minimal edits, and canvas gestures.

use super::KIND;
use alp_core::layout::{DragAxis, LayoutOptions, ResizeEdges};
use alp_core::model::{ModelCommand, PropValue, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{apply_edits, Severity};
use alp_render::text::ApproxMeasurer;
use kurbo::{Point, Rect, Vec2};

fn parse_doc(src: &str) -> (Box<dyn alp_core::model::DiagramModel>, Cst) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &KIND.defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else {
        panic!("expected Parsed");
    };
    let errs: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errs.is_empty(), "unexpected errors: {errs:?}");
    (out.model.unwrap(), out.cst.unwrap())
}

#[test]
fn round_trip_and_minimal_point_add_move_resize() {
    let src = "quadrantChart\n    title Matrix\n    x-axis Low --> High\n    y-axis Low --> High\n    quadrant-1 Q1\n    quadrant-2 Q2\n    quadrant-3 Q3\n    quadrant-4 Q4\n    Alpha: [0.3, 0.6]\n";
    let (model, cst) = parse_doc(src);
    let ser = model.serialize(&SerializeStyle::default());
    let (m2, _) = parse_doc(&ser);
    assert_eq!(ser, m2.serialize(&SerializeStyle::default()));

    let fixed = alp_core::layout::Geometry::default();
    let geo = KIND.auto_layout(
        &*model,
        &LayoutOptions {
            measurer: &ApproxMeasurer,
            node_spacing: 50.0,
            rank_spacing: 50.0,
            fixed: &fixed,
            place: &[],
        },
    );

    // Slot drop adds a point at normalized coordinates.
    let raw_add = ModelCommand::AddElement {
        kind: alp_core::model::ElementKind::new("point"),
        id_hint: None,
        props: vec![("radius".to_owned(), PropValue::Int(12))],
        parent: None,
    };
    let slotted = KIND
        .slot_command(
            &*model,
            &geo,
            &raw_add,
            Point::new(350.0, 150.0),
            &ApproxMeasurer,
        )
        .expect("slot_command");
    let edits = KIND.plan_edits(&*model, &cst, &slotted).expect("plan_edits");
    let updated = apply_edits(src, &edits).expect("apply_edits");
    assert!(updated.contains("radius: 12"), "{updated}");

    // Drag and resize behaviour on point.
    let pt_id = model
        .elements()
        .into_iter()
        .find(|e| e.kind.0 == "point")
        .unwrap()
        .id;
    let beh = KIND.element_behaviour(&*model, pt_id);
    assert_eq!(beh.drag, DragAxis::Free);
    assert_eq!(beh.resize, ResizeEdges::ALL);

    // Resize updates radius via minimal edit.
    let old_rect = geo.rects[&pt_id];
    let bigger = Rect::from_center_size(old_rect.center(), old_rect.size() * 2.0);
    let resize_cmd = KIND
        .placement_command(&*model, &geo, &[(pt_id, bigger)], &ApproxMeasurer)
        .expect("resize placement");
    let resize_edits = KIND
        .plan_edits(&*model, &cst, &resize_cmd)
        .expect("resize plan");
    let resized_src = apply_edits(src, &resize_edits).expect("apply resize");
    assert!(resized_src.contains("Alpha: [0.3, 0.6] radius:"), "{resized_src}");

    // Move updates [x, y] via minimal edit.
    let moved = old_rect + Vec2::new(40.0, -40.0);
    let move_cmd = KIND
        .placement_command(&*model, &geo, &[(pt_id, moved)], &ApproxMeasurer)
        .expect("move placement");
    let move_edits = KIND
        .plan_edits(&*model, &cst, &move_cmd)
        .expect("move plan");
    let moved_src = apply_edits(src, &move_edits).expect("apply move");
    assert!(!moved_src.contains("[0.3, 0.6]"), "{moved_src}");
}

#[test]
fn rejects_out_of_range_coords() {
    let src = "quadrantChart\n    Bad: [1.5, 0.2]\n";
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &KIND.defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else {
        panic!("expected Parsed");
    };
    assert!(out
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error && d.code == "bad-coords"));
}

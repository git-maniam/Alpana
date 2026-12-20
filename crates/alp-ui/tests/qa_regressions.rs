//! Regressions for the bugs of `docs/QA_BUG_LOG.md` that have a headless reproduction.

use alp_canvas::camera::Camera;
use alp_canvas::CanvasAction;
use alp_core::PropValue;
use alp_ui::editor::Editor;
use alp_ui::inspector::InspectorEdit;
use kurbo::Point;

fn set(ed: &mut Editor, key: &str, v: &str) -> Result<(), String> {
    let id = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends.is_some() && e.label.is_empty())
        .map(|e| e.id)
        .expect("an edge");
    ed.apply_inspector_edit(InspectorEdit::Element {
        ids: vec![id],
        key: key.into(),
        value: PropValue::Str(v.into()),
    })
    .map(|_| ())
    .map_err(|e| e.to_string())
}

const AGENT: &str = "agentflow-beta TB\n    a[\"A\"]\n    b[\"B\"]\n    a --> b\n";

#[test]
fn agentflow_edge_styles_stay_valid_or_are_refused() {
    let mut ed = Editor::new(AGENT);
    set(&mut ed, "line", "dotted").unwrap();
    assert!(ed.source().contains("a -.- b"), "{}", ed.source());
    assert!(!ed.engine().has_errors());
    assert!(set(&mut ed, "line", "thick").is_err());
    assert!(set(&mut ed, "start_marker", "arrow").is_err());
    set(&mut ed, "end_marker", "cross").unwrap();
    assert!(ed.source().contains("a --x b"), "{}", ed.source());
    assert!(!ed.engine().has_errors());
}

#[test]
fn icon_and_image_shapes_can_be_dropped() {
    for item in ["shape:icon", "shape:img"] {
        let mut ed = Editor::new("flowchart TD\n    a[A] --> b[B]\n");
        let r = ed
            .dispatch(CanvasAction::AddFromPalette {
                item: item.into(),
                at: Point::new(5.0, 5.0),
                parent: None,
            })
            .unwrap_or_else(|e| panic!("{item}: {e}"));
        assert_eq!(r.new_elements.len(), 1, "{item}");
        assert!(!ed.engine().has_errors());
    }
}

#[test]
fn a_second_quadrant_grid_is_refused_not_regenerated() {
    let src = "quadrantChart\n    x-axis L --> H\n    y-axis L --> H\n    quadrant-1 a\n    quadrant-2 b\n    quadrant-3 c\n    quadrant-4 d\n";
    let mut ed = Editor::new(src);
    let before = ed.source().to_owned();
    let r = ed.dispatch(CanvasAction::AddFromPalette {
        item: "grid".into(),
        at: Point::new(5.0, 5.0),
        parent: None,
    });
    assert!(r.is_err() || r.unwrap().refused.is_some());
    assert_eq!(ed.source(), before);
}

#[test]
fn out_of_range_integers_do_not_panic() {
    let mut ed = Editor::new("packet-beta\n    0-7: \"a\"\n");
    if let Some(id) = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends.is_none())
        .map(|e| e.id)
    {
        let _ = ed.apply_inspector_edit(InspectorEdit::Element {
            ids: vec![id],
            key: "end".into(),
            value: PropValue::Int(i64::MAX),
        });
    }
}

#[test]
fn a_non_finite_zoom_anchor_keeps_the_camera_finite() {
    let mut c = Camera::default();
    c.zoom_about((f32::NAN, f32::INFINITY), 2.0);
    assert!(c.origin.x.is_finite() && c.origin.y.is_finite());
}

#[test]
fn restyling_an_edge_with_an_inline_label_is_a_minimal_edit() {
    let src = "flowchart TD\n    a[A] -- yes --> b[B]\n    b --> c[C]\n";
    for (key, v, want) in [
        ("line", "dotted", "a[A] -. yes .-> b[B]"),
        ("line", "thick", "a[A] == yes ==> b[B]"),
        ("end_marker", "cross", "a[A] -- yes --x b[B]"),
        ("end_marker", "none", "a[A] -- yes --- b[B]"),
        ("start_marker", "arrow", "a[A] <-- yes --> b[B]"),
        ("line", "invisible", "a[A] ~~~|yes| b[B]"),
    ] {
        let mut ed = Editor::new(src);
        let id = ed
            .engine()
            .elements()
            .iter()
            .find(|e| e.ends.is_some() && e.label == "yes")
            .map(|e| e.id)
            .unwrap();
        ed.apply_inspector_edit(InspectorEdit::Element {
            ids: vec![id],
            key: key.into(),
            value: PropValue::Str(v.into()),
        })
        .unwrap_or_else(|e| panic!("{key}={v}: {e}"));
        assert!(!ed.engine().has_errors(), "{key}={v}\n{}", ed.source());
        assert!(ed.source().contains(want), "{key}={v}\n{}", ed.source());
        assert!(
            ed.source().contains("    b --> c[C]"),
            "other lines stay: {}",
            ed.source()
        );
    }
}

#[test]
fn a_node_grows_with_its_label_but_keeps_a_larger_user_size() {
    let mut ed = Editor::new("flowchart TD\n    a[A] --> b[B]\n");
    let a = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "A")
        .map(|e| e.id)
        .unwrap();
    let before = ed.engine().geometry().rects[&a];
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "A much longer label than before".into(),
    })
    .unwrap();
    let grown = ed.engine().geometry().rects[&a];
    assert!(
        grown.width() > before.width() + 40.0,
        "{before:?} -> {grown:?}"
    );
    assert!(
        (grown.center().x - before.center().x).abs() < 1.0,
        "grows about its centre"
    );
    // undo gives the old size back, redo the new one
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.engine().geometry().rects[&a], before);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(ed.engine().geometry().rects[&a], grown);
    // a box the user made much larger keeps its size when the label changes
    let big = grown.inflate(100.0, 60.0);
    ed.dispatch(CanvasAction::SetRects(vec![(a, big)])).unwrap();
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "Short".into(),
    })
    .unwrap();
    assert_eq!(ed.engine().geometry().rects[&a], big);
}

#[test]
fn a_longer_inline_labelled_edge_stays_a_minimal_edit() {
    let src = "flowchart TD\n    a[A] -- yes --> b[B]\n    b --> c[C]\n";
    let mut ed = Editor::new(src);
    let id = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends.is_some() && e.label == "yes")
        .map(|e| e.id)
        .unwrap();
    ed.apply_inspector_edit(InspectorEdit::Element {
        ids: vec![id],
        key: "min_len".into(),
        value: PropValue::Int(3),
    })
    .unwrap();
    assert!(!ed.engine().has_errors(), "{}", ed.source());
    assert!(
        ed.source().contains("a[A] -- yes ----> b[B]"),
        "{}",
        ed.source()
    );
    assert!(ed.source().contains("    b --> c[C]"));
}

#[test]
fn open_text_refreshes_cached_scene_and_canvas_view_on_first_frame() {
    let ctx = egui::Context::default();
    let mut ed = Editor::with_context(&ctx, "flowchart TD\n    A[Start] --> B[End]\n");
    let paint = |ed: &mut Editor| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ed.ui(ui);
        });
        out.textures_delta.clear();
    };
    paint(&mut ed);
    let initial_svg = ed.export_svg().expect("starter svg");
    assert!(initial_svg.contains("Start") && initial_svg.contains("End"));

    // Replacing a pristine flowchart with another flowchart resets DocumentEngine revision to 0;
    // the cache and CanvasView hit index must still rebuild immediately without needing an edit.
    ed.open_text("flowchart TD\n    X[Alpha] --> Y[Beta]\n    Y --> Z[Gamma]\n");
    paint(&mut ed);
    let opened_svg = ed.export_svg().expect("opened flowchart svg");
    assert!(!opened_svg.contains("Start"), "{opened_svg}");
    assert!(opened_svg.contains("Alpha") && opened_svg.contains("Gamma"));
    assert_eq!(ed.view.stats.visible, 5);

    // Cross-kind replacement also bumps the source epoch so CanvasView rebuilds its hit index.
    ed.open_text("quadrantChart\n    title Matrix\n    P1: [0.3, 0.7]\n");
    paint(&mut ed);
    let quad_svg = ed.export_svg().expect("opened quadrant svg");
    assert!(quad_svg.contains("Matrix") && quad_svg.contains("P1"));
    assert!(ed.view.stats.visible > 0);
}

#[test]
fn edge_bending_persists_across_move_save_and_undo() {
    use alp_core::PaletteAction;

    let ctx = egui::Context::default();
    let mut ed = Editor::with_context(&ctx, "flowchart TD\n    A[Start] --> B[End]\n");
    let a = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "Start")
        .unwrap()
        .id;
    let edge = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends.is_some())
        .unwrap()
        .id;

    let orig_route = ed.engine().geometry().routes[&edge].clone();
    let mid_bend = Point::new(420.0, 260.0);
    let bent = vec![orig_route[0], mid_bend, orig_route[orig_route.len() - 1]];
    ed.dispatch(CanvasAction::SetEdgeRoute {
        edge,
        route: bent.clone(),
    })
    .unwrap();
    let stored = &ed.engine().geometry().routes[&edge];
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[1], mid_bend);

    // Moving node A keeps the manual bend point while re-anchoring the start on A's outline.
    let rect_a = ed.engine().geometry().rects[&a];
    ed.dispatch(CanvasAction::SetRects(vec![(
        a,
        rect_a + kurbo::Vec2::new(-80.0, 40.0),
    )]))
    .unwrap();
    let after_move = &ed.engine().geometry().routes[&edge];
    assert_eq!(after_move.len(), 3);
    assert_eq!(after_move[1], mid_bend);

    // Save + reopen keeps the manual bend in @alpana sidecar.
    let saved = ed.engine().save_text();
    let reopened = Editor::with_context(&ctx, &saved);
    let reopened_edge = reopened
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends.is_some())
        .unwrap()
        .id;
    let reopened_route = &reopened.engine().geometry().routes[&reopened_edge];
    assert_eq!(reopened_route.len(), 3);
    assert_eq!(reopened_route[1], mid_bend);

    // Confirm palette EdgeStyle items can be armed cleanly too.
    assert!(ed
        .engine()
        .kind()
        .unwrap()
        .palette()
        .sections
        .iter()
        .flat_map(|s| &s.items)
        .any(|i| matches!(i.action, PaletteAction::EdgeStyle { .. })));

    // Resetting route restores auto-routing cleanly.
    ed.dispatch(CanvasAction::SetEdgeRoute {
        edge,
        route: Vec::new(),
    })
    .unwrap();
    assert_ne!(ed.engine().geometry().routes[&edge].get(1), Some(&mid_bend));
}

#[test]
fn armed_edge_draws_freehand_draft_then_snaps_to_valid_mermaid() {
    use alp_core::{PaletteAction, PropValue};
    use alp_mermaid_common::Severity;

    let ctx = egui::Context::default();
    let mut ed = Editor::with_context(&ctx, "flowchart TD\n    A[Alpha]\n    B[Beta]\n");
    let a = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "Alpha")
        .unwrap()
        .id;
    let b = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "Beta")
        .unwrap()
        .id;

    let thick = ed
        .engine()
        .kind()
        .unwrap()
        .palette()
        .sections
        .iter()
        .flat_map(|s| &s.items)
        .find(|i| matches!(i.action, PaletteAction::EdgeStyle { .. }) && i.id.contains("thick"))
        .expect("thick edge item")
        .clone();
    let PaletteAction::EdgeStyle { props } = thick.action else {
        panic!("expected EdgeStyle");
    };

    // Draw an unattached freehand arrow on the canvas -> creates a draft connector and surfaces an
    // error diagnostic without freezing the canvas.
    ed.dispatch(CanvasAction::AddDraftEdge {
        from: None,
        to: None,
        points: vec![Point::new(10.0, 20.0), Point::new(220.0, 20.0)],
        style_item: thick.id.clone(),
        label: thick.name.clone(),
        props: props.clone(),
    })
    .unwrap();
    assert_eq!(ed.engine().draft_edges().len(), 1);
    let diags = ed.engine().draft_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].severity, Severity::Error);
    assert!(!ed.engine().has_errors(), "canvas stays editable");
    let draft_id = ed.engine().draft_edges()[0].id;

    // Frame renders cleanly with draft connector present.
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| ed.ui(ui));
    out.textures_delta.clear();

    // Bend the draft edge, then snap-connect both ends onto Alpha and Beta.
    let bend = Point::new(115.0, 95.0);
    let bent = vec![Point::new(10.0, 20.0), bend, Point::new(220.0, 20.0)];
    ed.dispatch(CanvasAction::UpdateDraftEdge {
        id: draft_id,
        from: Some(a),
        to: None,
        points: bent.clone(),
    })
    .unwrap();
    ed.dispatch(CanvasAction::PromoteDraftEdge {
        id: draft_id,
        from: a,
        to: b,
        at: Point::new(220.0, 20.0),
        route: Some(bent),
    })
    .unwrap();

    assert!(ed.engine().draft_edges().is_empty());
    assert!(ed.engine().draft_diagnostics().is_empty());
    assert!(ed.source().contains("A ==> B"), "{}", ed.source());
    let promoted = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends == Some((a, b)))
        .unwrap()
        .id;
    assert_eq!(ed.engine().geometry().routes[&promoted].get(1), Some(&bend));

    // Undo restores the draft connector and removes the promoted Mermaid line in one step.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.engine().draft_edges().len(), 1);
    assert!(!ed.source().contains("==>"));
    let _ = PropValue::None;
}

#[test]
fn auto_arrange_scopes_to_selected_edge_or_shapes_and_full_diagram_when_unselected() {
    let ctx = egui::Context::default();
    let mut ed = Editor::with_context(&ctx, "flowchart TD\n    A[One] --> B[Two]\n    C[Three]\n");
    let id_of = |ed: &Editor, label: &str| {
        ed.engine()
            .elements()
            .iter()
            .find(|e| e.label == label)
            .unwrap()
            .id
    };
    let a = id_of(&ed, "One");
    let b = id_of(&ed, "Two");
    let c = id_of(&ed, "Three");
    let edge = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends == Some((a, b)))
        .unwrap()
        .id;

    // Manually scatter nodes A and C, and add a manual bend to A->B.
    let displaced_a = ed.engine().geometry().rects[&a] + kurbo::Vec2::new(150.0, 80.0);
    let displaced_c = ed.engine().geometry().rects[&c] + kurbo::Vec2::new(-180.0, 140.0);
    ed.dispatch(CanvasAction::SetRects(vec![
        (a, displaced_a),
        (c, displaced_c),
    ]))
    .unwrap();
    let route = ed.engine().geometry().routes[&edge].clone();
    let mid_bend = Point::new(500.0, 350.0);
    ed.dispatch(CanvasAction::SetEdgeRoute {
        edge,
        route: vec![route[0], mid_bend, route[route.len() - 1]],
    })
    .unwrap();

    // 1. Selecting only the edge and running Auto-arrange straightens ONLY that edge; nodes stay put.
    ed.view.set_selection(vec![edge]);
    ed.auto_arrange();
    assert_eq!(ed.engine().geometry().rects[&a], displaced_a);
    assert_eq!(ed.engine().geometry().rects[&c], displaced_c);
    assert!(!ed.engine().geometry().routes[&edge].contains(&mid_bend));

    // 2. Selecting only shape A rearranges A while leaving unselected C untouched.
    ed.view.set_selection(vec![a]);
    ed.auto_arrange();
    assert_ne!(ed.engine().geometry().rects[&a], displaced_a);
    assert_eq!(ed.engine().geometry().rects[&c], displaced_c);

    // 3. Clearing selection and running Auto-arrange lays out the whole diagram (including C).
    ed.view.set_selection(Vec::new());
    ed.auto_arrange();
    assert_ne!(ed.engine().geometry().rects[&c], displaced_c);
}

#[test]
fn a_flowchart_start_marker_must_match_the_end_marker() {
    // Mermaid draws a start marker only when it equals the end marker; the inspector used to
    // offer the others, and the edit made an invalid document (a panic in debug builds).
    for src in [
        "flowchart TD\n    A --> B\n",
        "flowchart TD\n    A ==> B\n",
        "grid-beta\n    A --> B\n",
    ] {
        let mut ed = Editor::new(src);
        if ed.engine().elements().iter().all(|e| e.ends.is_none()) {
            continue;
        }
        let before = ed.source().to_owned();
        assert!(set(&mut ed, "start_marker", "circle").is_err(), "{src}");
        assert_eq!(ed.source(), before, "a refused edit changes nothing");
        set(&mut ed, "end_marker", "circle").unwrap();
        set(&mut ed, "start_marker", "circle").unwrap();
        assert!(
            ed.source().contains("o--o") || ed.source().contains("o==o"),
            "{}",
            ed.source()
        );
        assert!(!ed.engine().has_errors(), "{}", ed.source());
        // Changing the end of a two-headed edge keeps both ends equal.
        set(&mut ed, "end_marker", "cross").unwrap();
        assert!(!ed.engine().has_errors(), "{}", ed.source());
    }
}

#[test]
fn a_quadrant_label_with_a_line_break_or_a_comment_is_refused_with_a_reason() {
    let src = "quadrantChart\n    title Matrix\n    x-axis Low --> High\n    y-axis Low --> High\n    quadrant-1 a\n    quadrant-2 b\n    quadrant-3 c\n    quadrant-4 d\n    P: [0.3, 0.6]\n";
    let ed0 = Editor::new(src);
    let title = ed0
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "Matrix")
        .map(|e| e.id)
        .expect("the title");
    for bad in ["line1\nline2", "50% %% off"] {
        let mut ed = Editor::new(src);
        let err = ed
            .apply_inspector_edit(InspectorEdit::Element {
                ids: vec![title],
                key: "label".into(),
                value: PropValue::Str(bad.into()),
            })
            .expect_err("refused");
        assert!(err.to_string().contains("one line"), "{bad:?}: {err}");
        assert_eq!(ed.source(), src);
    }
}

#[test]
fn a_blank_label_edit_works_in_every_graph_kind() {
    for kind in ["flowchart", "grid_layout", "agentflow", "swimlane"] {
        let k = alp_diagrams::registry()
            .all()
            .iter()
            .copied()
            .find(|k| k.id().0 == kind)
            .unwrap();
        let src = alp_ui::gallery::starter_text(k, 0);
        let id = Editor::new(&src)
            .engine()
            .elements()
            .iter()
            .find(|e| e.ends.is_none() && !e.label.is_empty())
            .map(|e| e.id)
            .unwrap();
        let mut ed = Editor::new(&src);
        ed.dispatch(CanvasAction::EditLabel {
            id,
            text: "   ".into(),
        })
        .unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert!(!ed.has_errors(), "{kind}: {}", ed.source());
    }
}

#[test]
fn fit_to_view_includes_the_legend_and_the_frame_of_a_chart() {
    // Pie, Quadrant and Wardley drew more than their element rectangles, so the first view
    // cut the legend or the right half of the frame off.
    let bounds = |kind: &str| {
        let k = alp_diagrams::registry()
            .all()
            .iter()
            .copied()
            .find(|k| k.id().0 == kind)
            .unwrap();
        let ed = Editor::new(&alp_ui::gallery::starter_text(k, 0));
        ed.engine().geometry().bounds().expect("bounds")
    };
    // The pie legend starts at x = 400 and its captions run to about 500.
    assert!(bounds("pie").x1 > 480.0, "{:?}", bounds("pie"));
    // The quadrant plot is wider than the labels inside it.
    let q = bounds("quadrant");
    assert!(q.width() > 400.0, "{q:?}");
    // The Wardley frame is 900 wide by default (less the margins).
    assert!(bounds("wardley").width() > 800.0, "{:?}", bounds("wardley"));
}

#[test]
fn agentflow_extra_metadata_is_edited_as_key_value_rows() {
    let src = "agentflow-beta TB\n    a[\"A\"]@{ shape: task, owner: \"team-a\" }\n    b[\"B\"]\n    a --> b\n";
    let mut ed = Editor::new(src);
    let a = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "A")
        .map(|e| e.id)
        .unwrap();
    let get = |ed: &Editor| ed.engine().model().unwrap().property(a, "extra_meta");
    assert_eq!(get(&ed), Some(PropValue::Str("owner: team-a".into())));
    let edit = |ed: &mut Editor, v: PropValue| {
        ed.apply_inspector_edit(InspectorEdit::Element {
            ids: vec![a],
            key: "extra_meta".into(),
            value: v,
        })
        .map_err(|e| e.to_string())
    };
    edit(
        &mut ed,
        PropValue::Str("owner: team-a\nticket: JIRA-7".into()),
    )
    .unwrap();
    assert!(
        ed.source().contains("ticket: JIRA-7") || ed.source().contains("ticket: \"JIRA-7\""),
        "{}",
        ed.source()
    );
    assert!(!ed.engine().has_errors(), "{}", ed.source());
    // A known key has its own field; a row without a colon is refused; nothing changes.
    let before = ed.source().to_owned();
    assert!(edit(&mut ed, PropValue::Str("model: gpt".into()))
        .unwrap_err()
        .contains("own field"));
    assert!(edit(&mut ed, PropValue::Str("no colon here".into())).is_err());
    assert_eq!(ed.source(), before);
    // Clearing removes the extra keys and keeps the known ones.
    edit(&mut ed, PropValue::None).unwrap();
    assert!(
        !ed.source().contains("owner") && !ed.source().contains("ticket"),
        "{}",
        ed.source()
    );
    // `task` is an alias of `rounded`, so with nothing else left the node shrinks to `a("A")`.
    assert!(
        ed.source().contains("shape: task") || ed.source().contains("a(\"A\")"),
        "{}",
        ed.source()
    );
}

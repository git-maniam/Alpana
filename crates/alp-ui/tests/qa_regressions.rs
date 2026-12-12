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

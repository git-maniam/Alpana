//! The spec journeys (§2.3, §2.4) driven headlessly against the real flowchart kind through
//! [`Editor`]. Pointer-driven parts run in an egui_kittest harness.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_sync::SourceChange;
use alp_ui::editor::{Editor, EditorError};
use kurbo::{Point, Rect};

fn ids(ed: &Editor) -> Vec<ElementId> {
    ed.engine().elements().iter().map(|e| e.id).collect()
}

fn nodes(ed: &Editor) -> Vec<(ElementId, Rect)> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none() && !e.is_container)
        .map(|e| (e.id, ed.engine().geometry().rects[&e.id]))
        .collect()
}

fn add(ed: &mut Editor, item: &str, at: (f64, f64)) -> ElementId {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(at.0, at.1),
            parent: None,
        })
        .expect("add");
    assert_eq!(r.new_elements.len(), 1, "one element per palette drop");
    r.new_elements[0]
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

#[test]
fn journey_2_3_draw_then_save_and_reopen() {
    let mut ed = Editor::new("flowchart TD\n");
    assert!(!ed.has_errors());
    let a = add(&mut ed, "shape:rect", (0.0, 0.0));
    assert_eq!(ed.selection(), &[a], "the new element is selected");
    assert_eq!(ed.view.editing_label, Some(a), "its label editor opens");

    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "Receive order".into(),
    })
    .unwrap();
    let r = ed
        .dispatch(CanvasAction::ConnectToNew {
            from: a,
            item: "shape:diam".into(),
            at: Point::new(300.0, 0.0),
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 2, "a node and an edge");

    let src = ed.source().to_owned();
    assert!(src.starts_with("flowchart TD\n"), "{src}");
    assert!(src.contains("Receive order"), "{src}");
    assert!(src.contains('{') && src.contains('}'), "diamond: {src}");
    assert_eq!(src.matches("-->").count(), 1, "{src}");
    assert!(!ed.has_errors());

    // The nodes do not overlap and the diamond is where it was dropped (centre).
    let ns = nodes(&ed);
    assert_eq!(ns.len(), 2);
    assert!(!overlaps(ns[0].1, ns[1].1));
    let diamond = ns.iter().find(|(i, _)| *i != a).unwrap().1;
    assert!((diamond.center().x - 300.0).abs() < 1.0, "{diamond:?}");

    // Saving writes the layout block; reopening restores the same rectangles.
    let saved = ed.save_text();
    assert!(saved.contains("%% @alpana"), "{saved}");
    assert!(saved.starts_with(&src));
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let mut before = nodes(&ed).into_iter().map(|(_, r)| r).collect::<Vec<_>>();
    let mut after = nodes(&reopened)
        .into_iter()
        .map(|(_, r)| r)
        .collect::<Vec<_>>();
    let key = |r: &Rect| (r.x0 as i64, r.y0 as i64);
    before.sort_by_key(key);
    after.sort_by_key(key);
    assert_eq!(before, after);
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn saving_without_the_layout_preference_writes_no_block() {
    let mut ed = Editor::new("flowchart TD\n");
    ed.set_store_layout_in_file(false);
    add(&mut ed, "shape:rect", (0.0, 0.0));
    assert!(!ed.save_text().contains("%% @alpana"));
    assert!(ed.dirty());
    ed.mark_saved();
    assert!(!ed.dirty());
}

#[test]
fn undo_and_redo_follow_every_action() {
    let mut ed = Editor::new("flowchart TD\n");
    let a = add(&mut ed, "shape:rect", (0.0, 0.0));
    let one = ed.source().to_owned();
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "Hello".into(),
    })
    .unwrap();
    assert!(ed.source().contains("Hello"));
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), one);
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), "flowchart TD\n");
    assert!(
        ed.selection().is_empty(),
        "removed elements leave the selection"
    );
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(ed.source(), one);
    assert_eq!(ids(&ed).len(), 1);
}

#[test]
fn unknown_items_and_missing_elements_are_errors_not_panics() {
    let mut ed = Editor::new("flowchart TD\n");
    let e = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "nope".into(),
            at: Point::ZERO,
            parent: None,
        })
        .unwrap_err();
    assert!(matches!(e, EditorError::UnknownItem(_)));
    assert!(ed.last_error.is_some());
    assert_eq!(
        ed.dispatch(CanvasAction::Delete(vec![ElementId(99)])),
        Err(EditorError::NothingToDo)
    );
    assert_eq!(ed.source(), "flowchart TD\n");
    let _ = SourceChange::Paste;
}

const PASTED: &str = "flowchart LR\n%% the happy path\n  A[Start]   -->   B{Ok?}\n\n  %% branch\nB -- yes -->C[Done]\nB-.->D((Retry))\n";

fn lines(s: &str) -> Vec<&str> {
    s.lines().collect()
}

fn pasted_editor() -> Editor {
    let mut ed = Editor::new("flowchart TD\n");
    ed.set_source(PASTED, SourceChange::Paste);
    ed
}

#[test]
fn journey_2_4_pasted_code_is_laid_out_without_overlaps() {
    for start in ["flowchart TD\n", ""] {
        let mut ed = Editor::new(start);
        ed.set_source(PASTED, SourceChange::Paste);
        assert!(!ed.has_errors());
        assert_eq!(ed.source(), PASTED, "the pasted text is kept verbatim");
        let ns = nodes(&ed);
        assert_eq!(ns.len(), 4);
        for (i, (_, a)) in ns.iter().enumerate() {
            assert!(a.width() > 0.0 && a.height() > 0.0);
            for (_, b) in &ns[i + 1..] {
                assert!(!overlaps(*a, *b), "{a:?} overlaps {b:?}");
            }
        }
        for e in ed.engine().elements().iter().filter(|e| e.ends.is_some()) {
            assert!(
                ed.engine().geometry().routes.contains_key(&e.id),
                "edge has a route"
            );
        }
    }
}

#[test]
fn journey_2_4_dragging_changes_only_the_layout_block() {
    let mut ed = pasted_editor();
    let before = ed.source().to_owned();
    let (id, rect) = nodes(&ed)[0];
    let moved = rect + kurbo::Vec2::new(200.0, 120.0);
    ed.dispatch(CanvasAction::SetRects(vec![(id, moved)]))
        .unwrap();
    assert_eq!(ed.source(), before, "positions are not Mermaid");
    assert_eq!(ed.engine().geometry().rects[&id], moved);
    assert!(ed.dirty());
    let saved = ed.save_text();
    assert!(saved.starts_with(&before));
    let tail = &saved[before.len()..];
    assert!(tail.contains("%% @alpana"), "{tail}");
    // Reopening gives the moved rectangle back.
    let reopened = Editor::new(&saved);
    let again = nodes(&reopened);
    assert!(again.iter().any(|(_, r)| *r == moved), "{again:?}");
    // One undo restores the old place.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.engine().geometry().rects[&id], rect);
}

#[test]
fn journey_2_4_renaming_changes_exactly_one_line_and_keeps_comments() {
    let mut ed = pasted_editor();
    let before = ed.source().to_owned();
    let start = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.mermaid_id.as_deref() == Some("A"))
        .unwrap()
        .id;
    ed.dispatch(CanvasAction::EditLabel {
        id: start,
        text: "Begin".into(),
    })
    .unwrap();
    let after = ed.source().to_owned();
    let (b, a) = (lines(&before), lines(&after));
    assert_eq!(b.len(), a.len());
    let changed: Vec<usize> = (0..b.len()).filter(|i| b[*i] != a[*i]).collect();
    assert_eq!(changed.len(), 1, "{after}");
    assert!(a[changed[0]].contains("Begin") && a[changed[0]].contains("-->"));
    assert!(after.contains("%% the happy path") && after.contains("  %% branch"));
    assert!(
        after.contains("  A[Begin]   -->   B{Ok?}"),
        "spacing kept: {after}"
    );
}

#[test]
fn error_journey_invalid_code_makes_the_canvas_read_only() {
    let mut ed = pasted_editor();
    let a = nodes(&ed)[0].0;
    let count = ids(&ed).len();
    let broken = PASTED.replace("A[Start]", "A[Start");
    ed.set_source(&broken, SourceChange::Typing { burst: 1 });
    assert!(ed.has_errors());
    assert_eq!(ids(&ed).len(), count, "the last valid model stays");
    assert_eq!(ed.source(), broken);
    let e = ed
        .dispatch(CanvasAction::EditLabel {
            id: a,
            text: "x".into(),
        })
        .unwrap_err();
    assert!(matches!(
        e,
        EditorError::Engine(alp_sync::EngineError::ReadOnly)
    ));
    assert!(ed.last_error.is_some());
    assert!(ed
        .dispatch(CanvasAction::SetRects(vec![(
            a,
            Rect::new(0.0, 0.0, 9.0, 9.0)
        )]))
        .is_err());
    assert_eq!(ed.source(), broken, "nothing changed");
    // Fixing the code restores editing.
    ed.set_source(PASTED, SourceChange::Typing { burst: 1 });
    assert!(!ed.has_errors());
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "Go".into(),
    })
    .unwrap();
    assert!(ed.last_error.is_none());
    assert!(ed.source().contains("Go"));
}

#[test]
fn selection_reveals_the_statement_in_the_code() {
    let mut ed = pasted_editor();
    for e in ed.engine().elements().to_vec() {
        ed.select(vec![e.id]);
        assert_eq!(ed.selection(), &[e.id]);
        ed.dispatch(CanvasAction::RevealInCode(e.id)).unwrap();
        let (id, span) = ed.take_reveal().expect("a pending reveal");
        assert_eq!(id, e.id);
        let text = &ed.source()[span];
        if let Some(name) = &e.mermaid_id {
            assert!(
                text.contains(name.as_str()),
                "{text:?} should contain {name}"
            );
        }
        assert!(ed.take_reveal().is_none(), "taken once");
    }
}

#[test]
fn deleted_elements_leave_the_selection_and_edges_go_with_nodes() {
    let mut ed = pasted_editor();
    let b = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.mermaid_id.as_deref() == Some("B"))
        .unwrap()
        .id;
    ed.select(vec![b]);
    ed.dispatch(CanvasAction::Delete(vec![b])).unwrap();
    assert!(ed.selection().is_empty());
    assert!(
        ed.engine().elements().iter().all(|e| e.ends.is_none()),
        "its edges went too"
    );
}

#[test]
fn duplicate_insert_in_edge_and_reconnect() {
    let mut ed = pasted_editor();
    let by = |ed: &Editor, name: &str| {
        ed.engine()
            .elements()
            .iter()
            .find(|e| e.mermaid_id.as_deref() == Some(name))
            .unwrap()
            .id
    };
    let a = by(&ed, "A");
    let r = ed
        .dispatch(CanvasAction::Duplicate {
            ids: vec![a],
            offset: kurbo::Vec2::new(40.0, 40.0),
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 1);
    assert!(ed.source().matches("Start").count() == 2, "{}", ed.source());

    // Insert a node into the first edge: A --> B becomes A --> new --> B, label kept on the first half.
    let edge = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends == Some((a, by(&ed, "B"))))
        .unwrap()
        .id;
    let before = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_some())
        .count();
    ed.dispatch(CanvasAction::InsertInEdge {
        item: "shape:rect".into(),
        edge,
    })
    .unwrap();
    let after = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_some())
        .count();
    assert_eq!(after, before + 1);
    assert!(!ed.has_errors());
    assert!(
        ed.engine().element(edge).is_none()
            || ed.engine().element(edge).unwrap().ends != Some((a, by(&ed, "B")))
    );
}

#[test]
fn inserting_into_a_labelled_edge_keeps_the_label_on_the_first_half() {
    let mut ed = pasted_editor();
    let edge = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.label == "yes")
        .expect("the labelled edge")
        .id;
    ed.dispatch(CanvasAction::InsertInEdge {
        item: "shape:rect".into(),
        edge,
    })
    .unwrap();
    let src = ed.source();
    assert_eq!(src.matches("yes").count(), 1, "{src}");
    assert!(!ed.has_errors(), "{src}");
    let labelled: Vec<_> = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_some() && e.label == "yes")
        .collect();
    assert_eq!(labelled.len(), 1);
    let (from, _) = labelled[0].ends.unwrap();
    assert_eq!(
        ed.engine().element(from).unwrap().mermaid_id.as_deref(),
        Some("B")
    );
    println!("{src}");
}

#[test]
fn compound_gestures_keep_comments_and_are_one_undo_step() {
    let mut ed = pasted_editor();
    let before = ed.source().to_owned();
    let a = nodes(&ed)[0].0;
    let r = ed
        .dispatch(CanvasAction::ConnectToNew {
            from: a,
            item: "shape:diam".into(),
            at: Point::new(0.0, 300.0),
        })
        .unwrap();
    assert!(!r.fell_back, "minimal edits, not a canonical rewrite");
    assert!(ed.source().starts_with(&before), "{}", ed.source());
    assert!(ed.source().contains("%% the happy path") && ed.source().contains("  %% branch"));
    assert_eq!(ed.selection().len(), 1, "the new node is selected");
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), before, "one undo reverts add and connect");
}

#[test]
fn the_default_edge_style_applies_to_new_connections() {
    let mut ed = Editor::new("flowchart TD\n");
    let a = add(&mut ed, "shape:rect", (0.0, 0.0));
    ed.dispatch(CanvasAction::SetDefaultEdgeFromPalette(
        "edge:dotted-arrow".into(),
    ))
    .unwrap();
    ed.dispatch(CanvasAction::ConnectToNew {
        from: a,
        item: "shape:rect".into(),
        at: Point::new(200.0, 0.0),
    })
    .unwrap();
    assert!(ed.source().contains("-.->"), "{}", ed.source());
}

// ---- pointer-driven, through the real egui frame -------------------------------------------------

mod pointer {
    use super::*;
    use egui::{vec2, Event, Modifiers, PointerButton, Pos2};
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    fn harness(text: &str) -> Harness<'static, Editor> {
        let mut h = Harness::builder()
            .with_size(vec2(1300.0, 700.0))
            .with_step_dt(0.02)
            .allow_missing_glyphs()
            .build_ui_state(|ui, ed: &mut Editor| ed.ui(ui), Editor::new(text));
        h.run();
        h
    }

    fn press(h: &Harness<'_, Editor>, pos: Pos2, pressed: bool) {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }

    fn click_at(h: &mut Harness<'_, Editor>, pos: Pos2) {
        h.hover_at(pos);
        press(h, pos, true);
        press(h, pos, false);
        h.run();
    }

    /// A spot on the canvas well away from both panels.
    fn empty_spot() -> Pos2 {
        Pos2::new(650.0, 300.0)
    }

    fn label_editor_open(h: &Harness<'_, Editor>) -> bool {
        h.state().view.editing_label.is_some()
    }

    #[test]
    fn arming_from_the_palette_and_clicking_the_canvas_creates_a_node() {
        let mut h = harness("flowchart TD\n");
        assert!(ids(h.state()).is_empty());
        // Click "Rectangle" in the palette (last match: the item, not a "Recent" entry).
        h.get_all_by_label("Process")
            .last()
            .expect("palette item")
            .click();
        h.run();
        assert_eq!(h.state().view.armed.as_deref(), Some("shape:rect"));
        click_at(&mut h, empty_spot());
        h.run();
        let ed = h.state();
        assert_eq!(ed.engine().elements().len(), 1, "{}", ed.source());
        assert!(ed.source().contains("A["), "{}", ed.source());
        assert_eq!(ed.view.armed, None, "placing disarms");
        assert_eq!(ed.selection().len(), 1);
        assert!(
            label_editor_open(&h),
            "the new node's label opens for editing"
        );
    }

    #[test]
    fn typing_a_label_and_pressing_return_edits_the_code() {
        let mut h = harness("flowchart TD\n");
        h.state_mut().view.armed = Some("shape:rect".into());
        h.run();
        click_at(&mut h, empty_spot());
        h.run();
        assert!(label_editor_open(&h));
        h.event(Event::Text("Receive order".into()));
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let ed = h.state();
        assert!(ed.source().contains("Receive order"), "{}", ed.source());
        assert!(!ed.view.editing_label.is_some());
        assert!(!ed.has_errors());
    }

    #[test]
    fn floating_tools_do_not_place_shapes_under_controls() {
        let mut h = harness("flowchart TD\n");
        h.get_by_label("Draw Decision").click();
        h.run();
        assert_eq!(h.state().view.armed.as_deref(), Some("shape:diam"));
        h.get_by_label("Hand (H)").click();
        h.run();
        assert_eq!(h.state().view.tool, alp_canvas::Tool::Hand);
        assert!(h.state().view.armed.is_none());
        h.get_by_label("Select (V)").click();
        h.run();
        let zoom = h.state().view.camera.zoom;
        h.get_by_label("Zoom in").click();
        h.run();
        assert!(h.state().view.camera.zoom > zoom);
        assert!(ids(h.state()).is_empty());
        assert!(!h.state().dirty());
        h.get_by_label("Draw Decision").click();
        h.run();
        click_at(&mut h, empty_spot());
        h.run();
        assert_eq!(ids(h.state()).len(), 1);
        assert!(h.state().source().contains('{'));
    }

    #[test]
    fn layers_select_without_editing_and_swatch_survives_reopen() {
        let src = "flowchart TD\n    A[Invoice] --> B[Paid]\n";
        let mut h = harness(src);
        h.get_by_label("Layers").click();
        h.run();
        let before = h.state().view.camera.zoom;
        h.get_all_by_label("Invoice")
            .find(|el| el.rect().center().x < 252.0)
            .expect("layer row")
            .click();
        h.run();
        assert_eq!(h.state().view.camera.zoom, before);
        let id = h.state().engine().elements()[0].id;
        assert_eq!(h.state().selection(), &[id]);
        assert!(!h.state().dirty());
        h.get_by_label("Fill: Teal").click();
        h.run();
        let fill = h
            .state()
            .engine()
            .style_of(id, "fill")
            .expect("fill")
            .to_owned();
        assert!(h.state().dirty());
        assert_eq!(h.state().source(), src);
        let reopened = Editor::new(&h.state().save_text());
        assert_eq!(reopened.engine().style_of(id, "fill"), Some(fill.as_str()));
        h.state_mut().dispatch(CanvasAction::Undo).unwrap();
        assert_eq!(h.state().engine().style_of(id, "fill"), None);
    }

    #[test]
    fn dragging_a_palette_item_onto_the_canvas_creates_it_under_the_cursor() {
        let mut h = harness("flowchart TD\n");
        let start = h
            .get_all_by_label("Decision")
            .last()
            .expect("palette item")
            .rect()
            .center();
        h.hover_at(start);
        h.step();
        h.drag_at(start);
        h.step();
        let target = empty_spot();
        for k in 1..=4 {
            h.hover_at(start + (target - start) * (k as f32 / 4.0));
            h.step();
        }
        h.drop_at(target);
        h.run();
        let ed = h.state();
        assert_eq!(ed.engine().elements().len(), 1, "{}", ed.source());
        assert!(ed.source().contains('{'), "a diamond: {}", ed.source());
    }

    #[test]
    fn a_node_shows_on_the_canvas_after_code_changes() {
        let mut h = harness("flowchart TD\n");
        h.state_mut()
            .set_source("flowchart TD\n  A[Hi] --> B[There]\n", SourceChange::Paste);
        h.run();
        assert_eq!(h.state().engine().elements().len(), 3);
        assert!(
            h.state().view.stats.visible >= 3,
            "{:?}",
            h.state().view.stats
        );
    }
}

mod inspector_edits {
    use super::*;
    use alp_core::PropValue;
    use alp_ui::inspector::InspectorEdit;
    use serde_json::json;

    #[test]
    fn element_diagram_title_and_config_edits_reach_the_code() {
        let mut ed = pasted_editor();
        let a = nodes(&ed)[0].0;
        ed.apply_inspector_edit(InspectorEdit::Element {
            ids: vec![a],
            key: "label".into(),
            value: PropValue::Str("Begin".into()),
        })
        .unwrap();
        assert!(ed.source().contains("A[Begin]"), "{}", ed.source());

        ed.apply_inspector_edit(InspectorEdit::Diagram {
            key: "direction".into(),
            value: PropValue::Str("TD".into()),
        })
        .unwrap();
        assert!(ed.source().starts_with("flowchart TD"), "{}", ed.source());

        ed.apply_inspector_edit(InspectorEdit::Title(Some("Order flow".into())))
            .unwrap();
        assert!(
            ed.source().starts_with("---\ntitle: Order flow\n---\n"),
            "{}",
            ed.source()
        );
        assert_eq!(ed.title(), "Order flow");

        ed.apply_inspector_edit(InspectorEdit::Config {
            path: vec!["theme".into()],
            value: Some(json!("forest")),
        })
        .unwrap();
        assert!(ed.source().contains("theme: forest"), "{}", ed.source());
        assert!(!ed.has_errors());
        assert!(
            ed.source().contains("%% the happy path"),
            "comments survive"
        );
    }

    #[test]
    fn a_theme_preset_is_one_undo_step() {
        let mut ed = pasted_editor();
        let original = ed.source().to_owned();
        let vars = json!({"background": "#FFFFFF", "primaryColor": "#EEEEEE"});
        ed.apply_inspector_edit(InspectorEdit::ConfigMany(vec![
            (vec!["theme".into()], Some(json!("base"))),
            (vec!["themeVariables".into()], Some(vars)),
        ]))
        .unwrap();
        let src = ed.source().to_owned();
        assert!(src.contains("theme: base"), "{src}");
        assert!(src.contains("primaryColor"), "{src}");
        assert!(!ed.has_errors());
        ed.dispatch(CanvasAction::Undo).unwrap();
        assert_eq!(ed.source(), original);
    }

    #[test]
    fn typing_into_one_field_is_one_undo_step() {
        let mut ed = pasted_editor();
        let a = nodes(&ed)[0].0;
        let original = ed.source().to_owned();
        for text in ["B", "Be", "Beg"] {
            ed.apply_inspector_edit(InspectorEdit::Element {
                ids: vec![a],
                key: "label".into(),
                value: PropValue::Str(text.into()),
            })
            .unwrap();
        }
        ed.dispatch(CanvasAction::Undo).unwrap();
        assert_eq!(ed.source(), original);
    }

    #[test]
    fn edits_are_refused_while_the_code_has_errors() {
        let mut ed = pasted_editor();
        ed.set_source("flowchart LR\n A[x --> \n", SourceChange::Paste);
        assert!(ed.has_errors());
        let e = ed.apply_inspector_edit(InspectorEdit::Title(Some("x".into())));
        assert!(e.is_err() && ed.last_error.is_some());
    }
}

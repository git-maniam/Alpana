//! The State diagram journey, driven headlessly through [`Editor`] against the real kind
//! (M4 plan §7): create from the first template, add two palette items, connect them, edit a
//! label in place, delete one, check the Code text, save and reopen.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_sync::SourceChange;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect};

fn template() -> String {
    let probe = Editor::new("stateDiagram-v2\n");
    let kind = probe.engine().kind().expect("the state kind is registered");
    assert_eq!(kind.id().0, "state");
    kind.templates()[0].source.to_string()
}

fn add(ed: &mut Editor, item: &str, at: (f64, f64)) -> ElementId {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(at.0, at.1),
            parent: None,
        })
        .unwrap_or_else(|e| panic!("add {item}: {e}"));
    assert_eq!(
        r.new_elements.len(),
        1,
        "one element per palette drop of {item}"
    );
    assert!(!r.fell_back, "{item} was planned as a minimal edit");
    r.new_elements[0]
}

/// The rectangle of every element that is not an edge, keyed by layout key.
fn rects(ed: &Editor) -> Vec<(String, Rect)> {
    let mut v: Vec<(String, Rect)> = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none())
        .map(|e| (e.layout_key.clone(), ed.engine().geometry().rects[&e.id]))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn close(a: Rect, b: Rect) -> bool {
    (a.x0 - b.x0).abs() < 0.5
        && (a.y0 - b.y0).abs() < 0.5
        && (a.x1 - b.x1).abs() < 0.5
        && (a.y1 - b.y1).abs() < 0.5
}

fn changed_lines(before: &str, after: &str) -> usize {
    let (b, a): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    assert_eq!(
        b.len(),
        a.len(),
        "line count changed:\n{before}\n--\n{after}"
    );
    (0..b.len()).filter(|i| b[*i] != a[*i]).count()
}

#[test]
fn journey_create_add_connect_edit_delete_save_reopen() {
    let tpl = template();
    let mut ed = Editor::new(&tpl);
    assert!(!ed.has_errors());
    assert_eq!(ed.source(), tpl);
    // Every element of the template has a rectangle.
    for e in ed.engine().elements().iter().filter(|e| e.ends.is_none()) {
        assert!(
            ed.engine().geometry().rects.contains_key(&e.id),
            "{:?}",
            e.layout_key
        );
    }

    // Two palette items, one of them a choice.
    let a = add(&mut ed, "state:state", (420.0, 0.0));
    let b = add(&mut ed, "state:choice", (420.0, 160.0));
    assert!(
        ed.source()
            .ends_with("    s1 : State\n    state choice1 <<choice>>\n"),
        "{}",
        ed.source()
    );

    // Connect them: one new transition line, after the last transition.
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::Connect {
            from: a,
            to: b,
            at: kurbo::Point::ZERO,
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 1);
    assert!(!r.fell_back);
    assert_eq!(
        ed.source(),
        before.replacen(
            "    Active --> [*]\n",
            "    Active --> [*]\n    s1 --> choice1\n",
            1
        )
    );

    // Edit the label in place: exactly one line changes.
    let before = ed.source().to_owned();
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "Waiting".into(),
    })
    .unwrap();
    assert_eq!(changed_lines(&before, ed.source()), 1);
    assert!(
        ed.source().contains("    s1 : Waiting\n"),
        "{}",
        ed.source()
    );

    // Deleting the choice takes its transition with it.
    ed.dispatch(CanvasAction::Delete(vec![b])).unwrap();
    assert_eq!(ed.source(), format!("{tpl}    s1 : Waiting\n"));
    assert!(!ed.has_errors());

    // Save, reopen: same text and the same rectangles.
    let saved = ed.save_text();
    assert!(saved.contains("%% @alpana"), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), ed.source());
    let (before, after) = (rects(&ed), rects(&reopened));
    assert_eq!(before.len(), after.len());
    for ((ka, ra), (kb, rb)) in before.iter().zip(&after) {
        assert_eq!(ka, kb);
        assert!(close(*ra, *rb), "{ka}: {ra:?} vs {rb:?}");
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn undo_returns_to_the_template() {
    let tpl = template();
    let mut ed = Editor::new(&tpl);
    add(&mut ed, "state:state", (0.0, 0.0));
    assert_ne!(ed.source(), tpl);
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), tpl);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert!(ed.source().contains("s1 : State"));
}

#[test]
fn start_and_end_marks_keep_their_place_after_unrelated_code_edits() {
    let tpl = template();
    let mut ed = Editor::new(&tpl);
    let before = rects(&ed);
    let key = |v: &[(String, Rect)], k: &str| v.iter().find(|(n, _)| n == k).map(|(_, r)| *r);
    assert!(
        key(&before, "[*]start:root").is_some() && key(&before, "[*]end:root").is_some(),
        "{before:?}"
    );
    // A new state and a changed label elsewhere.
    let edited = tpl.replace("Idle --> Active : start", "Idle --> Active : begin")
        + "    Extra : added in code\n";
    ed.set_source(&edited, SourceChange::Paste);
    assert!(!ed.has_errors());
    let after = rects(&ed);
    for k in ["[*]start:root", "[*]end:root", "Idle", "Active"] {
        let (b, a) = (key(&before, k).unwrap(), key(&after, k).unwrap());
        assert!(close(b, a), "{k} moved: {b:?} -> {a:?}");
    }
    assert!(key(&after, "Extra").is_some(), "the new state is laid out");
}

#[test]
fn composite_regions_and_notes_come_from_the_palette() {
    let mut ed = Editor::new("stateDiagram-v2\n    [*] --> A\n");
    let c = add(&mut ed, "state:composite", (300.0, 0.0));
    assert!(
        ed.source()
            .ends_with("    state \"Composite\" as s1 {\n    }\n"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors());
    let inner = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "state:state".into(),
            at: Point::new(300.0, 0.0),
            parent: Some(c),
        })
        .unwrap();
    assert_eq!(inner.new_elements.len(), 1);
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "note:note".into(),
            at: Point::new(0.0, 0.0),
            parent: None,
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 1);
    assert!(ed.source().contains("note right of"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
}

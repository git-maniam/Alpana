//! The Agentflow journey, driven headlessly through [`Editor`] against the real kind (M4 plan
//! §7): create from the first template, add two palette items, connect them, edit a label in
//! place, delete one, check the Code text, save and reopen.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect};

fn template() -> String {
    let probe = Editor::new("agentflow-beta TB\n");
    let kind = probe
        .engine()
        .kind()
        .expect("the agentflow kind is registered");
    assert_eq!(kind.id().0, "agentflow");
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
    assert!(!ed.has_errors(), "{:?}", ed.source());
    assert_eq!(ed.source(), tpl);
    for e in ed.engine().elements().iter().filter(|e| e.ends.is_none()) {
        assert!(
            ed.engine().geometry().rects.contains_key(&e.id),
            "{:?}",
            e.layout_key
        );
    }

    // Two palette items: a tool and a decision, written with the Agentflow aliases.
    let a = add(&mut ed, "agent:tool", (420.0, 0.0));
    let b = add(&mut ed, "agent:decision", (420.0, 160.0));
    let src = ed.source().to_owned();
    assert_eq!(
        src,
        format!("{tpl}    n1[[tool_name]]\n    n2{{Decision?}}\n")
    );
    assert!(!ed.has_errors(), "{:?}", ed.source());

    // Connect them: one new line.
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
    assert_eq!(ed.source().lines().count(), before.lines().count() + 1);
    assert!(ed.source().contains("    n1 --> n2\n"), "{}", ed.source());

    // Edit the label in place: exactly one line changes.
    let before = ed.source().to_owned();
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "web_search".into(),
    })
    .unwrap();
    assert_eq!(changed_lines(&before, ed.source()), 1);
    assert!(
        ed.source().contains("    n1[[web_search]]\n"),
        "{}",
        ed.source()
    );

    // Deleting the decision takes its edge with it.
    ed.dispatch(CanvasAction::Delete(vec![b])).unwrap();
    assert_eq!(ed.source(), format!("{tpl}    n1[[web_search]]\n"));
    assert!(!ed.has_errors(), "{:?}", ed.source());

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
    add(&mut ed, "agent:task", (0.0, 0.0));
    assert_ne!(ed.source(), tpl);
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), tpl);
}

#[test]
fn flows_and_connectors_come_from_the_palette() {
    let mut ed = Editor::new("agentflow-beta TB\n    a[\"A\"]\n");
    add(&mut ed, "containers:flow", (300.0, 0.0));
    add(&mut ed, "integration:connector", (300.0, 200.0));
    let src = ed.source().to_owned();
    assert!(src.contains("flow flow1[Flow]\n"), "{src}");
    assert!(src.contains("connector n1[Connector]\n"), "{src}");
    assert!(!ed.has_errors(), "{:?}\n{src}", ed.source());
}

#[test]
fn the_global_block_comes_from_the_palette_and_undo_restores_the_text() {
    let src = "agentflow-beta TB\n    a[\"A\"]\n";
    let mut ed = Editor::new(src);
    let first = add(&mut ed, "containers:global", (300.0, 0.0));
    let text = ed.source().to_owned();
    assert_eq!(
        text,
        format!("{src}    global\n        n1(Shared)\n    end\n")
    );
    assert!(!ed.has_errors(), "{text}");
    assert!(ed.engine().geometry().rects.contains_key(&first));

    // A second drop reuses the block: one added line, still one `global`.
    add(&mut ed, "containers:global", (300.0, 160.0));
    assert_eq!(ed.source().matches("global").count(), 1, "{}", ed.source());
    assert_eq!(ed.source().lines().count(), text.lines().count() + 1);
    assert!(!ed.has_errors(), "{}", ed.source());

    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), text);
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), src, "undo drops the block again");
}

#[test]
fn the_global_block_item_leaves_the_corpus_example_byte_identical_after_undo() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/agentflow/007-the-global-block.mmd"
    );
    let src = std::fs::read_to_string(path).unwrap();
    let mut ed = Editor::new(&src);
    add(&mut ed, "containers:global", (0.0, 0.0));
    assert_ne!(ed.source(), src);
    assert!(!ed.has_errors(), "{}", ed.source());
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), src);
}

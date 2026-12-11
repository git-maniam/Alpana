//! The Kanban journey (spec §12.23) driven headlessly through [`Editor`]: start from the first
//! template, drop a column and a card where the pointer is (slot drops), arrange by dragging a
//! card between columns and a column sideways, edit a label in place, delete, check the Code
//! text, save and reopen. Kanban geometry is derived, so reopening gives the same rectangles.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::DragAxis;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Vec2};
use structured::*;

fn template_editor() -> Editor {
    let boot = Editor::new("kanban\n");
    let kind = boot.engine().kind().expect("the Kanban kind is registered");
    assert_eq!(kind.id().as_str(), "kanban");
    let template = kind.templates().first().expect("Kanban has a template");
    Editor::new(template.source)
}

fn by_id(ed: &Editor, mermaid: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.mermaid_id.as_deref() == Some(mermaid))
        .unwrap_or_else(|| panic!("no element {mermaid}"))
        .id
}

fn parent_id(ed: &Editor, id: ElementId) -> Option<String> {
    let p = ed.engine().element(id)?.parent?;
    ed.engine().element(p)?.mermaid_id.clone()
}

/// Mermaid ids of the cards of a column, in order.
fn cards(ed: &Editor, column: &str) -> Vec<String> {
    let col = by_id(ed, column);
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "task" && e.parent == Some(col))
        .map(|e| e.mermaid_id.clone().unwrap_or_else(|| e.label.clone()))
        .collect()
}

fn columns(ed: &Editor) -> Vec<String> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "column")
        .map(|e| e.mermaid_id.clone().unwrap_or_default())
        .collect()
}

#[test]
fn journey_kanban_template_drop_arrange_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let template_text = ed.source().to_owned();
    assert_eq!(columns(&ed), ["todo", "doing", "done"]);

    // Drop a card on the upper half of the first card of "doing": it goes in front of it.
    let doing = by_id(&ed, "doing");
    let t3 = by_id(&ed, "t3");
    let at = Point::new(rect_of(&ed, doing).center().x, rect_of(&ed, t3).y0 + 2.0);
    let before = ed.source().to_owned();
    let r = drop_item(&mut ed, "task:plain", at);
    let new_task = r.new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert_eq!(parent_id(&ed, new_task).as_deref(), Some("doing"));
    assert_eq!(cards(&ed, "doing")[1], "t3", "{:?}", cards(&ed, "doing"));
    assert_eq!(cards(&ed, "doing").len(), 2);

    // Drop a column to the right of the last one: it becomes the last column.
    let far = rect_of(&ed, by_id(&ed, "done"));
    let before = ed.source().to_owned();
    let r = drop_item(&mut ed, "column:new", Point::new(far.x1 + 80.0, 20.0));
    let new_col = r.new_elements[0];
    assert_eq!(lines_changed(&before, ed.source()), (0, 1));
    assert_eq!(columns(&ed).len(), 4);
    assert_eq!(
        columns(&ed)[3],
        ed.engine()
            .element(new_col)
            .unwrap()
            .mermaid_id
            .clone()
            .unwrap()
    );
    for line in template_text.lines() {
        assert!(
            ed.source().lines().any(|l| l == line),
            "template line `{line}` is untouched:\n{}",
            ed.source()
        );
    }

    // "Arrange" replaces "connect": drag t1 into "done", below its card.
    let t1 = by_id(&ed, "t1");
    assert_eq!(behaviour_of(&ed, t1).drag, DragAxis::Free);
    assert!(behaviour_of(&ed, t1).resize.is_empty());
    assert_eq!(behaviour_of(&ed, doing).drag, DragAxis::Horizontal);
    let t4 = by_id(&ed, "t4");
    let (r1, r4) = (rect_of(&ed, t1), rect_of(&ed, t4));
    let before = ed.source().to_owned();
    let r = drag_by(
        &mut ed,
        t1,
        Vec2::new(r4.center().x - r1.center().x, r4.y1 + 30.0 - r1.center().y),
    );
    assert_eq!(cards(&ed, "done"), ["t4", "t1"], "{}", ed.source());
    assert!(!r.fell_back, "a card move is a minimal edit");
    // The same lines, one of them moved: nothing else was rewritten.
    let sorted = |t: &str| {
        let mut v: Vec<String> = t.lines().map(|l| l.trim().to_owned()).collect();
        v.sort();
        v
    };
    assert_eq!(sorted(&before), sorted(ed.source()));
    assert!(
        ed.source()
            .contains("        t1[Write the spec]@{ priority: High }\n"),
        "{}",
        ed.source()
    );

    // Drag the "done" column to the front. Its vertical component is dropped by the axis.
    let done = by_id(&ed, "done");
    let todo = by_id(&ed, "todo");
    let dx = rect_of(&ed, todo).x0 - rect_of(&ed, done).center().x;
    let rect_before = rect_of(&ed, done);
    drag_by(&mut ed, done, Vec2::new(dx, 500.0));
    assert_eq!(&columns(&ed)[..3], ["done", "todo", "doing"]);
    assert_eq!(rect_of(&ed, done).y0, rect_before.y0);
    assert!(rect_of(&ed, done).x0 < rect_of(&ed, todo).x0);

    // Edit the new card's label in place; a title with brackets is quoted.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: new_task,
            text: "Fix (urgent) bug".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains("[\"Fix (urgent) bug\"]"),
        "{}",
        ed.source()
    );

    // Delete the new column: one line goes.
    let before = ed.source().to_owned();
    ed.select(vec![new_col]);
    let r = ed.dispatch(CanvasAction::Delete(vec![new_col])).unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert_eq!(lines_changed(&before, ed.source()), (1, 0));
    assert_eq!(columns(&ed).len(), 3);
    assert!(!ed.has_errors(), "{}", ed.source());

    // One undo restores the text from before the delete, and redo removes it again.
    assert_one_undo_step(&mut ed, &before);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(columns(&ed).len(), 3);

    // Save and reopen: same text, same rectangles, byte-identical second save.
    let src = ed.source().to_owned();
    let saved = ed.save_text();
    assert!(saved.starts_with(&src), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let rects = |e: &Editor| {
        let mut v: Vec<(String, kurbo::Rect)> = e
            .engine()
            .elements()
            .iter()
            .map(|el| (el.layout_key.clone(), e.engine().geometry().rects[&el.id]))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let (a, b) = (rects(&ed), rects(&reopened));
    assert_eq!(a.len(), b.len());
    for ((k1, r1), (k2, r2)) in a.iter().zip(&b) {
        assert_eq!(k1, k2);
        for (p, q) in [
            (r1.x0, r2.x0),
            (r1.y0, r2.y0),
            (r1.x1, r2.x1),
            (r1.y1, r2.y1),
        ] {
            assert!((p - q).abs() < 0.5, "{k1}: {r1:?} vs {r2:?}");
        }
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn a_card_needs_a_column() {
    let mut ed = Editor::new("kanban\n");
    let reason = drop_item_refused(&mut ed, "task:plain", Point::new(10.0, 10.0));
    assert!(reason.contains("column"), "{reason}");
    // A column can always be added.
    drop_item(&mut ed, "column:new", Point::new(10.0, 10.0));
    drop_item(&mut ed, "task:meta", Point::new(60.0, 100.0));
    assert!(ed.source().contains("priority: High"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
}

#[test]
fn moving_a_card_in_place_changes_nothing() {
    let mut ed = template_editor();
    let t1 = by_id(&ed, "t1");
    let before = ed.source().to_owned();
    let r = drag_by(&mut ed, t1, Vec2::new(0.0, 1.0));
    assert!(!r.body_changed);
    assert_eq!(ed.source(), before);
}

#[test]
fn dropping_a_card_past_the_end_of_a_column_appends_it() {
    let mut ed = template_editor();
    let todo = by_id(&ed, "todo");
    let col = rect_of(&ed, todo);
    let before = ed.source().to_owned();
    drop_item(
        &mut ed,
        "task:plain",
        Point::new(col.center().x, col.y1 - 5.0),
    );
    assert_eq!(cards(&ed, "todo").len(), 3);
    assert_eq!(lines_changed(&before, ed.source()), (0, 1));
    assert!(
        ed.source().contains("    todo[Todo]\n        t1"),
        "{}",
        ed.source()
    );
}

#[test]
fn every_palette_item_adds_something_valid() {
    let boot = Editor::new("kanban\n");
    let kind = boot.engine().kind().unwrap();
    let ids: Vec<String> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.id.clone()))
        .collect();
    assert_eq!(ids, ["column:new", "task:plain", "task:meta"]);
    for id in &ids {
        let mut ed = Editor::new("kanban\n    a[A]\n        t[T]\n");
        let r = ed
            .dispatch(CanvasAction::AddFromPalette {
                item: id.clone(),
                at: Point::new(5.0, 5.0),
                parent: None,
            })
            .unwrap();
        assert!(!r.new_elements.is_empty() && !r.fell_back, "{id}");
        assert!(!ed.has_errors(), "{id}: {}", ed.source());
    }
}

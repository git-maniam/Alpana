//! The User Journey journey (spec §12.8) driven headlessly through [`Editor`]: start from the
//! first template, drop a task and a section where the pointer is (slot drops, the score from
//! the row), arrange by dragging a task sideways and up (order and score together), drag an actor
//! chip onto a task, edit a label in place, delete, check the Code text, save and reopen.
//! Journey geometry is derived, so reopening gives the same rectangles.
//!
//! Layout numbers used below (journey/layout.rs): a task column starts with a 60 px name card,
//! then a 10 px gap, then five 44 px score rows (5 at the top).

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::DragAxis;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Vec2};
use structured::*;

const ROW: f64 = 44.0;
/// Offset from the top of a task column to the middle of the score-5 row.
const TOP_ROW: f64 = 60.0 + 10.0 + ROW / 2.0;

fn template_editor() -> Editor {
    let boot = Editor::new("journey\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the Journey kind is registered");
    assert_eq!(kind.id().as_str(), "journey");
    let template = kind.templates().first().expect("Journey has a template");
    Editor::new(template.source)
}

fn by_label(ed: &Editor, kind: &str, label: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.kind.0 == kind && e.label == label)
        .unwrap_or_else(|| panic!("no {kind} {label}"))
        .id
}

fn section_of(ed: &Editor, id: ElementId) -> Option<String> {
    let p = ed.engine().element(id)?.parent?;
    Some(ed.engine().element(p)?.label.clone())
}

/// Task names of a section, in order.
fn tasks(ed: &Editor, section: &str) -> Vec<String> {
    let s = by_label(ed, "section", section);
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "task" && e.parent == Some(s))
        .map(|e| e.label.clone())
        .collect()
}

fn sections(ed: &Editor) -> Vec<String> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "section")
        .map(|e| e.label.clone())
        .collect()
}

#[test]
fn journey_journey_template_drop_arrange_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let template_text = ed.source().to_owned();
    assert_eq!(sections(&ed), ["Go to work", "Go home"]);

    // Drop a task on the left half of "Go downstairs", in the top row: it goes in front of it
    // with score 5.
    let down = by_label(&ed, "task", "Go downstairs");
    let r = rect_of(&ed, down);
    let before = ed.source().to_owned();
    let report = drop_item(&mut ed, "task:new", Point::new(r.x0 + 4.0, r.y0 + TOP_ROW));
    let new_task = report.new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert_eq!(section_of(&ed, new_task).as_deref(), Some("Go home"));
    assert_eq!(tasks(&ed, "Go home")[..2], ["New task", "Go downstairs"]);
    assert!(
        ed.source()
            .contains("        New task: 5: Me\n        Go downstairs"),
        "{}",
        ed.source()
    );

    // Drop a section right of the last one: it becomes the last section.
    let far = rect_of(&ed, by_label(&ed, "task", "Sit down"));
    let before = ed.source().to_owned();
    let report = drop_item(&mut ed, "section:new", Point::new(far.x1 + 100.0, 10.0));
    let new_section = report.new_elements[0];
    assert_eq!(lines_changed(&before, ed.source()), (0, 1));
    assert_eq!(sections(&ed), ["Go to work", "Go home", "New section"]);
    for line in template_text.lines() {
        assert!(
            ed.source().lines().any(|l| l == line),
            "template line `{line}` is untouched:\n{}",
            ed.source()
        );
    }

    // "Arrange" replaces "connect": drag "Do work" (score 1) in front of "Go downstairs" and two
    // rows up (score 3): order and score change in one step.
    let work = by_label(&ed, "task", "Do work");
    assert_eq!(behaviour_of(&ed, work).drag, DragAxis::Free);
    assert!(behaviour_of(&ed, work).resize.is_empty());
    assert_eq!(
        behaviour_of(&ed, by_label(&ed, "section", "Go home")).drag,
        DragAxis::Horizontal
    );
    let (rw, rd) = (
        rect_of(&ed, work),
        rect_of(&ed, by_label(&ed, "task", "New task")),
    );
    let r = drag_by(
        &mut ed,
        work,
        Vec2::new(rd.x0 + 10.0 - rw.center().x, -2.0 * ROW),
    );
    assert!(!r.fell_back, "a drag is a minimal edit");
    assert_eq!(tasks(&ed, "Go home")[0], "Do work", "{}", ed.source());
    assert!(
        ed.source()
            .contains("        Do work: 3: Me, Cat\n        New task: 5: Me\n"),
        "{}",
        ed.source()
    );
    assert_eq!(tasks(&ed, "Go to work"), ["Make tea", "Go upstairs"]);

    // A vertical drag alone changes only the score.
    let up = by_label(&ed, "task", "Go upstairs");
    let before = ed.source().to_owned();
    let r = drag_by(&mut ed, up, Vec2::new(0.0, -ROW));
    assert!(!r.fell_back);
    assert_eq!(lines_changed(&before, ed.source()), (1, 1));
    assert!(
        ed.source().contains("Go upstairs: 4: Me\n"),
        "{}",
        ed.source()
    );

    // Drag the actor chip "Cat" onto "Sit down": the actor is added to that line only.
    let cat = by_label(&ed, "actor", "Cat");
    let sit = by_label(&ed, "task", "Sit down");
    let before = ed.source().to_owned();
    let to = rect_of(&ed, sit).center() - rect_of(&ed, cat).center();
    let r = drag_by(&mut ed, cat, to);
    assert!(!r.fell_back);
    assert_eq!(lines_changed(&before, ed.source()), (1, 1));
    assert!(
        ed.source().contains("Sit down: 5: Me, Cat\n"),
        "{}",
        ed.source()
    );
    // Dropped on empty space, the chip snaps back and nothing changes.
    let before = ed.source().to_owned();
    drag_by(&mut ed, cat, Vec2::new(0.0, 2000.0));
    assert_eq!(ed.source(), before);

    // Drag the "Go home" section to the front.
    let home = by_label(&ed, "section", "Go home");
    let first = by_label(&ed, "section", "Go to work");
    let dx = rect_of(&ed, first).x0 - rect_of(&ed, home).center().x + 5.0;
    let y0 = rect_of(&ed, home).y0;
    drag_by(&mut ed, home, Vec2::new(dx, 300.0));
    assert_eq!(&sections(&ed)[..2], ["Go home", "Go to work"]);
    assert_eq!(rect_of(&ed, home).y0, y0, "a section moves sideways only");

    // Edit the new task's label in place.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: new_task,
            text: "Pour the tea".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains("Pour the tea: 5: Me"),
        "{}",
        ed.source()
    );

    // Delete the new section: one line goes.
    let before = ed.source().to_owned();
    ed.select(vec![new_section]);
    let r = ed
        .dispatch(CanvasAction::Delete(vec![new_section]))
        .unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert_eq!(lines_changed(&before, ed.source()), (1, 0));
    assert_eq!(sections(&ed).len(), 2);
    assert!(!ed.has_errors(), "{}", ed.source());

    // One undo restores the text from before the delete, and redo removes it again.
    assert_one_undo_step(&mut ed, &before);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(sections(&ed).len(), 2);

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
fn a_task_dropped_on_a_row_takes_its_score() {
    let mut ed = template_editor();
    let tea = by_label(&ed, "task", "Make tea");
    let r = rect_of(&ed, tea);
    // The bottom row (score 1) of "Make tea".
    drop_item(
        &mut ed,
        "task:new",
        Point::new(r.x1 - 4.0, r.y0 + 60.0 + 10.0 + 4.0 * ROW + 20.0),
    );
    assert!(
        ed.source()
            .contains("        Make tea: 5: Me\n        New task: 1: Me\n"),
        "{}",
        ed.source()
    );
}

#[test]
fn an_actor_is_dropped_on_a_task_or_refused() {
    let mut ed = template_editor();
    let reason = drop_item_refused(&mut ed, "actor:new", Point::new(-400.0, -400.0));
    assert!(reason.contains("task"), "{reason}");
    let sit = rect_of(&ed, by_label(&ed, "task", "Sit down"));
    let before = ed.source().to_owned();
    drop_item(&mut ed, "actor:new", sit.center());
    assert_eq!(lines_changed(&before, ed.source()), (1, 1));
    assert!(
        ed.source().contains("Sit down: 5: Me, New actor\n"),
        "{}",
        ed.source()
    );
    // Dropping the same actor again on that task is refused.
    let reason = drop_item_refused(&mut ed, "actor:new", sit.center());
    assert!(reason.contains("already"), "{reason}");
    assert!(!ed.has_errors());
}

#[test]
fn moving_a_task_in_place_changes_nothing() {
    let mut ed = template_editor();
    let t = by_label(&ed, "task", "Do work");
    let before = ed.source().to_owned();
    let r = drag_by(&mut ed, t, Vec2::new(2.0, 3.0));
    assert!(!r.body_changed);
    assert_eq!(ed.source(), before);
}

#[test]
fn renaming_an_actor_chip_renames_it_in_every_task() {
    let mut ed = template_editor();
    let me = by_label(&ed, "actor", "Me");
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: me,
            text: "Ana".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains("Make tea: 5: Ana\n"),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("Do work: 1: Ana, Cat\n"),
        "{}",
        ed.source()
    );
    assert!(!ed.source().contains(": Me"));
}

#[test]
fn every_palette_item_adds_something_valid() {
    let boot = Editor::new("journey\n");
    let kind = boot.engine().kind().unwrap();
    let ids: Vec<String> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.id.clone()))
        .collect();
    assert_eq!(ids, ["section:new", "task:new", "actor:new"]);
    for id in ["section:new", "task:new"] {
        let mut ed = Editor::new("journey\n    section A\n        t: 3: Me\n");
        let r = ed
            .dispatch(CanvasAction::AddFromPalette {
                item: id.into(),
                at: Point::new(5.0, 5.0),
                parent: None,
            })
            .unwrap();
        assert!(!r.new_elements.is_empty() && !r.fell_back, "{id}");
        assert!(!ed.has_errors(), "{id}: {}", ed.source());
    }
    // An empty diagram accepts a task too: it goes before any section.
    let mut ed = Editor::new("journey\n");
    drop_item(&mut ed, "task:new", Point::new(5.0, 5.0));
    assert!(ed.source().contains("New task: 3: Me"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
}

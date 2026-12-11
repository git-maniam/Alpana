//! The Gantt journey (spec §2.3 for a structured kind) driven headlessly against the real kind
//! through [`Editor`]: start from the first template, drop two palette items into slots, arrange
//! bars (start, length, row), connect a dependency, edit a label in place, delete, check the Code
//! text, save and reopen. Geometry is derived from the code, so reopening gives the same
//! rectangles without reading the sidecar.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::{DragAxis, ResizeEdges};
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};
use structured::*;

fn template_editor() -> Editor {
    let boot = Editor::new("gantt\n");
    let kind = boot.engine().kind().expect("the Gantt kind is registered");
    assert_eq!(kind.id().as_str(), "gantt");
    let template = kind.templates().first().expect("Gantt has a template");
    Editor::new(template.source)
}

fn named(ed: &Editor, label: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.label == label)
        .unwrap_or_else(|| panic!("no element `{label}` in\n{}", ed.source()))
        .id
}

fn rects(ed: &Editor) -> Vec<(String, Rect)> {
    let mut v: Vec<(String, Rect)> = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none())
        .map(|e| {
            (
                format!("{}:{}", e.kind.0, e.label),
                ed.engine().geometry().rects[&e.id],
            )
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn journey_gantt_template_drop_arrange_connect_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{}", ed.source());
    let template_text = ed.source().to_owned();
    let design = named(&ed, "Design");
    let implement = named(&ed, "Implement");
    let qa = named(&ed, "QA");
    let release = named(&ed, "Release");
    let freeze = named(&ed, "Code freeze");

    // What the canvas lets the user do with each element.
    let b = behaviour_of(&ed, design);
    assert_eq!((b.drag, b.resize), (DragAxis::Free, ResizeEdges::E));
    let b = behaviour_of(&ed, freeze);
    assert_eq!(
        (b.drag, b.resize),
        (DragAxis::Horizontal, ResizeEdges::NONE)
    );
    assert_eq!(
        behaviour_of(&ed, named(&ed, "Ship")).drag,
        DragAxis::Vertical
    );
    assert_eq!(behaviour_of(&ed, release).resize, ResizeEdges::NONE);

    // Two palette drops land in the slot under the point, each as one minimal edit and one undo
    // step: a task at the top of the Ship section, a critical task at the end.
    let at_qa = Point::new(rect_of(&ed, design).x0 + 60.0, rect_of(&ed, qa).y0 + 2.0);
    let before = ed.source().to_owned();
    let r = drop_item(&mut ed, "task:plain", at_qa);
    let first = r.new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    let lines: Vec<&str> = ed.source().lines().collect();
    let at = lines
        .iter()
        .position(|l| l.contains("New task"))
        .expect("the new task");
    assert!(
        lines[at - 1].contains("section Ship") && lines[at + 1].contains("QA"),
        "{}",
        ed.source()
    );
    assert!(
        rect_of(&ed, first).y0 < rect_of(&ed, qa).y0,
        "the new row is above QA"
    );
    assert_one_undo_step(&mut ed, &before);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert!(ed.source().contains("New task"));
    let first = named(&ed, "New task");
    let end = Point::new(rect_of(&ed, design).x0, rect_of(&ed, release).y1 + 30.0);
    let before = ed.source().to_owned();
    let r = drop_item(&mut ed, "task:crit", end);
    assert!(!r.new_elements.is_empty());
    let second = named(&ed, "Critical task");
    assert_eq!(lines_changed(&before, ed.source()), (0, 1));
    assert!(
        ed.source().trim_end().ends_with(":crit, 3d")
            || ed.source().contains("Critical task :crit,"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors(), "{}", ed.source());

    // Arrange. A horizontal drag moves a fixed start by whole days and touches one line.
    let before = ed.source().to_owned();
    let x = rect_of(&ed, design).x0;
    drag_by(&mut ed, design, Vec2::new(50.0, 0.0));
    assert!(rect_of(&ed, design).x0 != x || ed.source() != before);
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("Design :done, des, 2026-01-"),
        "{}",
        ed.source()
    );
    // A start that follows another task is refused, with a reason, and the bar snaps back.
    let reason = drag_by_refused(&mut ed, implement, Vec2::new(40.0, 0.0));
    assert!(reason.contains("after des"), "{reason}");
    // The east edge changes the length.
    let before = ed.source().to_owned();
    let r = rect_of(&ed, design);
    set_rect(&mut ed, design, Rect::new(r.x0, r.y0, r.x1 + 80.0, r.y1));
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert!(!ed.source().contains(", 5d"), "{}", ed.source());
    // A vertical drag reorders: the new task goes below QA.
    let before = ed.source().to_owned();
    let (qa_y, new_y) = (rect_of(&ed, qa).y0, rect_of(&ed, first).y0);
    drag_by(&mut ed, first, Vec2::new(0.0, qa_y - new_y + 24.0));
    let lines: Vec<&str> = ed.source().lines().collect();
    let pos = |needle: &str| lines.iter().position(|l| l.contains(needle)).unwrap();
    assert!(pos("QA") < pos("New task"), "{}", ed.source());
    assert_ne!(ed.source(), before);

    // Connect: Release now also follows the new task, which gets an id.
    let r = connect_at(&mut ed, first, release, Point::ZERO);
    assert!(r.new_elements.is_empty(), "a dependency is not an element");
    let rel_line = ed
        .source()
        .lines()
        .find(|l| l.contains("Release :"))
        .unwrap()
        .to_owned();
    assert!(rel_line.contains("after qa t1"), "{rel_line}");
    assert!(ed.source().contains("New task :t1,"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());

    // Edit labels in place.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: first,
            text: "Review".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains("Review :t1,") && !ed.source().contains("New task"),
        "{}",
        ed.source()
    );
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: implement,
            text: "Build it".into(),
        })
        .unwrap();
    assert!(
        !r.fell_back && ed.source().contains("Build it :active, imp"),
        "{}",
        ed.source()
    );

    // Delete the critical task (nothing refers to it); one that others follow is refused.
    ed.select(vec![second]);
    let before = ed.source().to_owned();
    let r = ed.dispatch(CanvasAction::Delete(vec![second])).unwrap();
    assert!(!r.fell_back);
    assert!(ed.selection().is_empty());
    assert_eq!(lines_changed(&before, ed.source()), (1, 0));
    assert!(
        ed.dispatch(CanvasAction::Delete(vec![design])).is_err(),
        "Implement follows Design"
    );
    assert!(!ed.has_errors(), "{}", ed.source());

    // The Code text keeps everything that was not touched.
    let src = ed.source().to_owned();
    for kept in [
        "title Release plan",
        "excludes weekends",
        "section Build",
        "Code freeze :vert, frz, 2026-01-23, 1d",
    ] {
        assert!(src.contains(kept), "{kept} in\n{src}");
    }
    assert!(template_text
        .lines()
        .filter(|l| !l.contains("Design") && !l.contains("Implement") && !l.contains("Release"))
        .all(|l| src.contains(l)));

    // Save and reopen: same text, same rectangles, and a second save is byte identical.
    let saved = ed.save_text();
    assert!(saved.starts_with(&src), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let (before, after) = (rects(&ed), rects(&reopened));
    assert_eq!(before.len(), after.len());
    for ((n1, r1), (n2, r2)) in before.iter().zip(&after) {
        assert_eq!(n1, n2);
        for (p, q) in [
            (r1.x0, r2.x0),
            (r1.y0, r2.y0),
            (r1.x1, r2.x1),
            (r1.y1, r2.y1),
        ] {
            assert!((p - q).abs() < 0.5, "{n1}: {r1:?} vs {r2:?}");
        }
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn sections_move_as_blocks_and_cycles_are_refused() {
    let mut ed = template_editor();
    let (build, ship) = (named(&ed, "Build"), named(&ed, "Ship"));
    let before = ed.source().to_owned();
    // Drag Ship above Build: the section and its three tasks move together.
    let up = rect_of(&ed, build).y0 - rect_of(&ed, ship).y0;
    drag_by(&mut ed, ship, Vec2::new(30.0, up));
    let lines: Vec<&str> = ed.source().lines().collect();
    let pos = |needle: &str| lines.iter().position(|l| l.contains(needle)).unwrap();
    assert!(
        pos("section Ship") < pos("section Build"),
        "{}",
        ed.source()
    );
    assert!(
        pos("QA") < pos("Release :") && pos("Release :") < pos("Code freeze"),
        "{}",
        ed.source()
    );
    assert_eq!(ed.source().lines().count(), before.lines().count());
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before);

    // Design cannot follow Implement, which follows Design.
    let (design, implement) = (named(&ed, "Design"), named(&ed, "Implement"));
    let err = ed
        .dispatch(CanvasAction::Connect {
            from: implement,
            to: design,
            at: Point::ZERO,
        })
        .expect_err("a cycle is refused");
    assert!(!err.to_string().is_empty());
    assert_eq!(ed.source(), before);
}

#[test]
fn every_palette_item_drops_into_a_valid_diagram() {
    let boot = Editor::new("gantt\n");
    let kind = boot.engine().kind().unwrap();
    let ids: Vec<String> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.id.clone()))
        .collect();
    for id in ids.iter().filter(|i| !i.starts_with("link:")) {
        let mut ed = template_editor();
        let at = Point::new(300.0, 120.0);
        ed.dispatch(CanvasAction::AddFromPalette {
            item: id.clone(),
            at,
            parent: None,
        })
        .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(!ed.has_errors(), "{id}: {}", ed.source());
        let base = template_editor().source().to_owned();
        assert_one_undo_step(&mut ed, &base);
    }
}

#[test]
fn an_empty_gantt_takes_a_first_task() {
    let mut ed = Editor::new("gantt\n    dateFormat YYYY-MM-DD\n");
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "task:plain".into(),
            at: Point::new(200.0, 60.0),
            parent: None,
        })
        .unwrap();
    assert!(!r.new_elements.is_empty());
    assert!(!ed.has_errors(), "{}", ed.source());
    assert!(ed.source().contains("New task :"), "{}", ed.source());
}

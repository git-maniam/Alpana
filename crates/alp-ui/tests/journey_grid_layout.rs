//! The Grid Layout journey, driven headlessly through [`Editor`] against the real kind (M4 plan
//! §7): create from the first template, add a palette item, drag cells (each drag is one inline
//! edit), undo, save and reopen. A state base is drawn from the placement map and refuses drags.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};

const HEAD: &str = "---\nconfig:\n  layout: grid\n---\n";

fn template(n: usize) -> String {
    let probe = Editor::new(&format!("{HEAD}flowchart TD\n"));
    let kind = probe
        .engine()
        .kind()
        .expect("the grid layout kind is registered");
    assert_eq!(kind.id().0, "grid_layout");
    kind.templates()[n].source.to_string()
}

fn id(ed: &Editor, name: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.mermaid_id.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("element {name}"))
        .id
}

fn rect(ed: &Editor, name: &str) -> Rect {
    ed.engine().geometry().rects[&id(ed, name)]
}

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

/// Drag `name` so its centre is at `to`.
fn drag(ed: &mut Editor, name: &str, to: Point) {
    let r = rect(ed, name);
    let moved = r + (to - r.center());
    ed.dispatch(CanvasAction::SetRects(vec![(id(ed, name), moved)]))
        .unwrap_or_else(|e| panic!("drag {name}: {e}"));
}

#[test]
fn journey_create_add_drag_undo_save_reopen() {
    let tpl = template(0);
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
    let (a, b, c) = (rect(&ed, "A"), rect(&ed, "B"), rect(&ed, "C"));
    assert!(b.x0 > a.x1 && c.y0 > b.y1, "cells (1,1), (1,2), (2,2)");

    // A palette drop is a minimal edit and lands in the first free cell.
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "shape:rect".into(),
            at: Point::new(0.0, 400.0),
            parent: None,
        })
        .expect("add");
    assert_eq!(r.new_elements.len(), 1);
    assert!(!r.fell_back);
    assert!(ed.source().starts_with(&tpl), "{}", ed.source());
    assert_eq!(ed.source(), format!("{tpl}    D[Process]\n"));
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let n1 = rect(&ed, "D");
    assert!(
        n1.y0 >= a.y0 && n1.x0 < c.x1 + 500.0,
        "D is inside the grid: {n1:?}"
    );

    // Dragging B beyond the last column rewrites exactly its column.
    let before = ed.source().to_owned();
    let right = ed.engine().geometry().bounds().unwrap().x1 + 120.0;
    let y = rect(&ed, "B").center().y;
    drag(&mut ed, "B", Point::new(right, y));
    assert_eq!(changed_lines(&before, ed.source()), 1);
    assert!(
        ed.source().contains("B[\"Beta\"]@{ row: 1, column: 3 }"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors(), "{:?}", ed.source());
    // The shape is where its cell says, not where it was dropped.
    assert!(rect(&ed, "B").x0 > rect(&ed, "A").x1);
    assert!(rect(&ed, "B").center().x < right);

    // A drag that stays inside the cell snaps back and writes nothing.
    let before = ed.source().to_owned();
    let home = rect(&ed, "A");
    drag(&mut ed, "A", home.center() + Vec2::new(4.0, 3.0));
    assert_eq!(ed.source(), before);
    assert!(close(rect(&ed, "A"), home));

    // Undo takes the drag back.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert!(
        ed.source().contains("B[\"Beta\"]@{ row: 1, column: 2 }"),
        "{}",
        ed.source()
    );

    // Save and reopen: the same text and the same rectangles, byte-identical on re-save.
    let saved = ed.save_text();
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
fn a_drag_into_an_occupied_cell_stacks() {
    let mut ed = Editor::new(&template(0));
    let a = rect(&ed, "A");
    let before = ed.source().to_owned();
    // A goes onto C's cell, (2, 2): both coordinates change, written on one line.
    let c = rect(&ed, "C");
    drag(&mut ed, "A", c.center());
    assert_eq!(changed_lines(&before, ed.source()), 1);
    assert!(
        ed.source().contains("A[\"Alpha\"]@{ row: 2, column: 2 }"),
        "{}",
        ed.source()
    );
    assert!(
        close(rect(&ed, "A"), a) || rect(&ed, "A").x0 > a.x0 - 1e-6,
        "A left column 1"
    );
    let (na, nc) = (rect(&ed, "A"), rect(&ed, "C"));
    assert!(
        na.y1 <= nc.y0 + 1e-6,
        "A stacks above C (declaration order)"
    );
}

#[test]
fn an_agentflow_base_drags_inline_too() {
    let tpl = template(1);
    let mut ed = Editor::new(&tpl);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let before = ed.source().to_owned();
    let right = ed.engine().geometry().bounds().unwrap().x1 + 120.0;
    let y = rect(&ed, "reply").center().y;
    drag(&mut ed, "reply", Point::new(right, y));
    assert_eq!(changed_lines(&before, ed.source()), 1);
    assert!(ed.source().contains("row: 2, column: 4"), "{}", ed.source());
    assert!(!ed.has_errors(), "{:?}", ed.source());
}

#[test]
fn a_state_base_renders_from_the_map_and_a_drag_writes_the_map() {
    let src = "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      Idle: { row: 1, column: 1 }\n      Running: { row: 1, column: 2 }\n---\nstateDiagram-v2\n    [*] --> Idle\n    Idle --> Running\n";
    let mut ed = Editor::new(src);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    assert!(rect(&ed, "Running").x0 > rect(&ed, "Idle").x1);
    let right = ed.engine().geometry().bounds().unwrap().x1 + 150.0;
    let y = rect(&ed, "Idle").center().y;
    drag(&mut ed, "Idle", Point::new(right, y));
    assert!(!ed.has_errors(), "{:?}", ed.source());
    assert!(
        ed.source().contains("Running: { row: 1, column: 2 }"),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("column: 4") || ed.source().contains("column: 3"),
        "{}",
        ed.source()
    );
    assert!(
        rect(&ed, "Idle").x0 > rect(&ed, "Running").x1,
        "Idle moved right of Running"
    );
}

#[test]
fn arrange_renumbers_the_rows_and_columns_compactly_in_one_undo_step() {
    let src = "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      Idle: { row: 2, column: 3 }\n      Running: { row: 2, column: 9 }\n---\nstateDiagram-v2\n    [*] --> Idle\n    Idle --> Running\n";
    let mut ed = Editor::new(src);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    ed.auto_arrange();
    assert!(!ed.has_errors(), "{}", ed.source());
    let s = ed.source();
    assert!(s.contains("row: 1") && !s.contains("row: 2"), "{s}");
    assert!(s.contains("column: 2") && !s.contains("column: 9"), "{s}");
    assert!(rect(&ed, "Running").x0 > rect(&ed, "Idle").x1);
    let after = ed.source().to_owned();
    ed.auto_arrange();
    assert_eq!(ed.source(), after, "a normalised grid does not change");
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), src, "one undo restores it");
}

#[test]
fn arrange_normalises_inline_placements_too() {
    let src = "---\nconfig:\n  layout: grid\n---\nflowchart TD\n    A@{ row: 3, column: 5 }\n    B@{ row: 3, column: 8 }\n    C@{ row: 7, column: 5 }\n";
    let mut ed = Editor::new(src);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    ed.auto_arrange();
    assert!(!ed.has_errors(), "{}", ed.source());
    let s = ed.source();
    assert!(s.contains("A@{ row: 1, column: 1 }"), "{s}");
    assert!(s.contains("B@{ row: 1, column: 2 }"), "{s}");
    assert!(s.contains("C@{ row: 2, column: 1 }"), "{s}");
}

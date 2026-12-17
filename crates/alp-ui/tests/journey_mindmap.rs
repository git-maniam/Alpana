//! The Branch connector of the Hierarchy kinds (CR-008), driven headlessly through [`Editor`]:
//! a connector between two nodes re-parents, a connector to blank canvas adds a child, a
//! refused branch leaves the text alone, and the text changes only by indentation.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::Point;

fn nodes(ed: &Editor) -> Vec<ElementId> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none())
        .map(|e| e.id)
        .collect()
}

fn try_connect(
    ed: &mut Editor,
    from: ElementId,
    to: ElementId,
) -> Result<alp_sync::ChangeReport, alp_ui::editor::EditorError> {
    ed.dispatch(CanvasAction::Connect {
        from,
        to,
        at: Point::new(0.0, 0.0),
    })
}

fn connect(ed: &mut Editor, from: ElementId, to: ElementId) -> alp_sync::ChangeReport {
    try_connect(ed, from, to).expect("dispatch")
}

/// Connects where the kind refuses; returns the message and checks it is shown and nothing moved.
fn refused(ed: &mut Editor, from: ElementId, to: ElementId) -> String {
    let before = ed.source().to_owned();
    let msg = try_connect(ed, from, to).expect_err("refused").to_string();
    assert_eq!(ed.last_error.as_deref(), Some(msg.as_str()));
    assert_eq!(ed.source(), before, "a refused branch changes nothing");
    msg
}

fn connect_to_new(ed: &mut Editor, from: ElementId, item: &str) -> alp_sync::ChangeReport {
    ed.dispatch(CanvasAction::ConnectToNew {
        from,
        item: item.into(),
        at: Point::new(300.0, 300.0),
    })
    .expect("dispatch")
}

fn undo(ed: &mut Editor) {
    ed.dispatch(CanvasAction::Undo).expect("undo");
}

const MINDMAP: &str = "mindmap\n  root((R))\n    A\n      A1\n    B\n";

#[test]
fn mindmap_branch_connect_moves_a_node_and_undo_restores_the_bytes() {
    let mut ed = Editor::new(MINDMAP);
    // Arming the Branch connector is the same call as any edge style.
    ed.dispatch(CanvasAction::SetDefaultEdgeFromPalette("branch".into()))
        .expect("branch is an edge item");
    let n = nodes(&ed);
    let r = connect(&mut ed, n[3], n[1]);
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_eq!(
        ed.source(),
        "mindmap\n  root((R))\n    B\n      A\n        A1\n"
    );
    assert!(!ed.has_errors());
    undo(&mut ed);
    assert_eq!(ed.source(), MINDMAP);
}

#[test]
fn mindmap_connect_to_new_adds_one_child_line_as_one_undo_step() {
    let mut ed = Editor::new(MINDMAP);
    let n = nodes(&ed);
    let r = connect_to_new(&mut ed, n[3], "node");
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_eq!(r.new_elements.len(), 1);
    assert_eq!(
        ed.source().lines().count(),
        MINDMAP.lines().count() + 1,
        "{}",
        ed.source()
    );
    assert!(
        ed.source().ends_with("    B\n      Node\n"),
        "{}",
        ed.source()
    );
    undo(&mut ed);
    assert_eq!(ed.source(), MINDMAP);
}

#[test]
fn mindmap_branch_that_makes_a_cycle_is_refused_and_changes_nothing() {
    let mut ed = Editor::new(MINDMAP);
    let n = nodes(&ed);
    assert!(refused(&mut ed, n[2], n[1]).contains("ancestor"));
}

#[test]
fn a_selected_node_gets_the_new_item_as_a_child() {
    // "Place at centre" with one node selected is a ConnectToNew from it; the Hierarchy kinds
    // used to fail here because they have no edge statement to write.
    let mut ed = Editor::new(MINDMAP);
    let n = nodes(&ed);
    let before = nodes(&ed).len();
    let r = connect_to_new(&mut ed, n[1], "node:circle");
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_eq!(nodes(&ed).len(), before + 1);
    assert!(ed.source().contains("((Node))"), "{}", ed.source());
}

#[test]
fn treeview_branch_moves_a_row_into_a_folder_and_refuses_a_file() {
    let src = "treeView-beta\n    src/\n        index.ts\n    README.md\n";
    let mut ed = Editor::new(src);
    let n = nodes(&ed);
    assert!(refused(&mut ed, n[1], n[2]).contains("file"));
    connect(&mut ed, n[0], n[2]);
    assert_eq!(
        ed.source(),
        "treeView-beta\n    src/\n        index.ts\n        README.md\n"
    );
    undo(&mut ed);
    assert_eq!(ed.source(), src);
    let r = connect_to_new(&mut ed, n[0], "file");
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_eq!(ed.source().lines().count(), src.lines().count() + 1);
    undo(&mut ed);
    assert_eq!(ed.source(), src);
}

#[test]
fn treemap_branch_refuses_a_leaf_as_parent() {
    let src = "treemap-beta\n    \"Main\"\n        \"A\": 20\n    \"C\": 5\n";
    let mut ed = Editor::new(src);
    let n = nodes(&ed);
    assert!(refused(&mut ed, n[1], n[2]).contains("leaf"));
    connect(&mut ed, n[0], n[2]);
    assert!(
        ed.source().contains("        \"C\": 5\n"),
        "{}",
        ed.source()
    );
    undo(&mut ed);
    assert_eq!(ed.source(), src);
}

#[test]
fn ishikawa_branch_refuses_the_effect_and_categories() {
    let src = "ishikawa-beta\n    Blurry\n    Process\n        Out of focus\n    Equipment\n";
    let mut ed = Editor::new(src);
    let n = nodes(&ed);
    assert!(refused(&mut ed, n[0], n[2]).contains("effect"));
    assert!(refused(&mut ed, n[3], n[1]).contains("category"));
    connect(&mut ed, n[3], n[2]);
    undo(&mut ed);
    assert_eq!(ed.source(), src);
}

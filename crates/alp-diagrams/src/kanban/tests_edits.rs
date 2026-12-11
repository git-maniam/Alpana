//! Minimal-edit tests: one per planned command, asserting the exact output text.

use super::model::Board;
use super::plan::plan;
use super::tests::parse;
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::apply_edits;

fn cst_of(src: &str) -> Cst {
    let mut b = alp_mermaid_common::cst::CstBuilder::new(src);
    b.token(alp_mermaid_common::cst::TokKind::Other, src.len());
    b.finish()
}

/// Apply `cmd` through the planner and return the new text; panics when there is no plan.
fn run(src: &str, cmd: ModelCommand) -> String {
    let (b, d) = parse(src);
    assert!(d.iter().all(|d| d.severity != alp_mermaid_common::Severity::Error), "{d:?}");
    let edits = plan(&b, &cst_of(src), &cmd).unwrap_or_else(|| panic!("no plan for {cmd:?}"));
    apply_edits(src, &edits).expect("edits apply")
}

fn id_of(b: &Board, mermaid: &str) -> ElementId {
    b.nodes()
        .find(|(_, n)| n.id.as_deref() == Some(mermaid))
        .unwrap_or_else(|| panic!("no {mermaid}"))
        .1
        .eid
}

fn set(src: &str, who: &str, key: &str, v: PropValue) -> String {
    let (b, _) = parse(src);
    let id = id_of(&b, who);
    run(
        src,
        ModelCommand::SetProperty {
            ids: vec![id],
            key: key.into(),
            value: v,
        },
    )
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.into())
}

const BOARD: &str = "kanban\n  todo[Todo]\n    t1[One]@{ ticket: A-1, priority: High }\n    t2[Two]\n  done[Done]\n    t3[Three]\n";

#[test]
fn label_edit_changes_one_line() {
    let out = set(BOARD, "t2", "label", s("Second (b)"));
    assert_eq!(out, BOARD.replace("t2[Two]", "t2[\"Second (b)\"]"));
}

#[test]
fn bare_label_gets_brackets_and_rename_keeps_the_label() {
    let src = "kanban\n  Todo\n    Card @{ ticket: X }\n";
    let out = set(src, "Todo", "label", s("To do"));
    assert_eq!(out, "kanban\n  Todo[To do]\n    Card @{ ticket: X }\n");
    let out = set(src, "Card", "id", s("c1"));
    assert_eq!(out, "kanban\n  Todo\n    c1[Card]@{ ticket: X }\n");
}

#[test]
fn id_set_and_removed() {
    let out = set(BOARD, "t2", "id", s("two"));
    assert_eq!(out, BOARD.replace("t2[Two]", "two[Two]"));
    let out = set(BOARD, "t2", "id", PropValue::None);
    assert_eq!(out, BOARD.replace("t2[Two]", "[Two]"));
}

#[test]
fn metadata_edits_keep_quotes_and_add_or_remove_blocks() {
    let src = "kanban\n  a[A]\n    t[T]@{ assigned: 'bob', ticket: X-1 }\n    u[U]\n";
    assert_eq!(
        set(src, "t", "assigned", s("alice")),
        src.replace("'bob'", "'alice'")
    );
    assert_eq!(
        set(src, "t", "priority", s("Low")),
        src.replace("X-1 }", "X-1, priority: Low }")
    );
    assert_eq!(
        set(src, "t", "assigned", PropValue::None),
        src.replace("assigned: 'bob', ", "")
    );
    assert_eq!(
        set(src, "u", "ticket", s("Y-2")),
        src.replace("u[U]", "u[U]@{ ticket: Y-2 }")
    );
    let one = "kanban\n  a[A]\n    t[T]@{ ticket: X }\n";
    assert_eq!(set(one, "t", "ticket", PropValue::None), "kanban\n  a[A]\n    t[T]\n");
}

#[test]
fn add_task_at_an_index() {
    let (b, _) = parse(BOARD);
    let todo = id_of(&b, "todo");
    let add = |index: i64| ModelCommand::AddElement {
        kind: ElementKind::new("task"),
        id_hint: None,
        props: vec![("label".into(), s("New")), ("index".into(), PropValue::Int(index))],
        parent: Some(todo),
    };
    assert_eq!(
        run(BOARD, add(1)),
        BOARD.replace("    t2[Two]\n", "    task1[New]\n    t2[Two]\n")
    );
    assert_eq!(
        run(BOARD, add(2)),
        BOARD.replace("    t2[Two]\n", "    t2[Two]\n    task1[New]\n")
    );
}

#[test]
fn add_task_to_an_empty_column_and_a_column() {
    let src = "kanban\n    a[A]\n    b[B]\n";
    let (m, _) = parse(src);
    let a = id_of(&m, "a");
    let out = run(
        src,
        ModelCommand::AddElement {
            kind: ElementKind::new("task"),
            id_hint: None,
            props: vec![],
            parent: Some(a),
        },
    );
    assert_eq!(out, "kanban\n    a[A]\n        task1[New task]\n    b[B]\n");
    let out = run(
        src,
        ModelCommand::AddElement {
            kind: ElementKind::new("column"),
            id_hint: None,
            props: vec![("index".into(), PropValue::Int(1))],
            parent: None,
        },
    );
    assert_eq!(out, "kanban\n    a[A]\n    col1[New column]\n    b[B]\n");
}

#[test]
fn add_to_a_file_without_a_final_newline() {
    let src = "kanban\n  a[A]\n    t[T]";
    let out = run(
        src,
        ModelCommand::AddElement {
            kind: ElementKind::new("task"),
            id_hint: Some("u".into()),
            props: vec![("label".into(), s("U"))],
            parent: None,
        },
    );
    assert_eq!(out, "kanban\n  a[A]\n    t[T]\n    u[U]");
}

#[test]
fn remove_task_and_column() {
    let (b, _) = parse(BOARD);
    let out = run(
        BOARD,
        ModelCommand::RemoveElements {
            ids: vec![id_of(&b, "t2")],
            keep_children: false,
        },
    );
    assert_eq!(out, BOARD.replace("    t2[Two]\n", ""));
    let out = run(
        BOARD,
        ModelCommand::RemoveElements {
            ids: vec![id_of(&b, "todo"), id_of(&b, "t1")],
            keep_children: false,
        },
    );
    assert_eq!(out, "kanban\n  done[Done]\n    t3[Three]\n");
}

#[test]
fn move_card_between_columns_reindents_and_keeps_other_lines() {
    let src = "kanban\n  todo[Todo]\n    t1[One]\n  done[Done]\n      t3[Three]\n";
    let (b, _) = parse(src);
    let cmd = ModelCommand::Reorder {
        id: id_of(&b, "t1"),
        before: Some(id_of(&b, "t3")),
    };
    assert_eq!(
        run(src, cmd),
        "kanban\n  todo[Todo]\n  done[Done]\n      t1[One]\n      t3[Three]\n"
    );
    let cmd = ModelCommand::Reparent {
        ids: vec![id_of(&b, "t3")],
        parent: Some(id_of(&b, "todo")),
    };
    assert_eq!(
        run(src, cmd),
        "kanban\n  todo[Todo]\n    t1[One]\n    t3[Three]\n  done[Done]\n"
    );
}

#[test]
fn reorder_within_a_column_and_to_the_end() {
    let (b, _) = parse(BOARD);
    let cmd = ModelCommand::Reorder {
        id: id_of(&b, "t1"),
        before: None,
    };
    assert_eq!(
        run(BOARD, cmd),
        "kanban\n  todo[Todo]\n    t2[Two]\n    t1[One]@{ ticket: A-1, priority: High }\n  done[Done]\n    t3[Three]\n"
    );
}

#[test]
fn move_columns_with_their_cards() {
    let (b, _) = parse(BOARD);
    let cmd = ModelCommand::Reorder {
        id: id_of(&b, "done"),
        before: Some(id_of(&b, "todo")),
    };
    assert_eq!(
        run(BOARD, cmd),
        "kanban\n  done[Done]\n    t3[Three]\n  todo[Todo]\n    t1[One]@{ ticket: A-1, priority: High }\n    t2[Two]\n"
    );
    let cmd = ModelCommand::Reorder {
        id: id_of(&b, "todo"),
        before: None,
    };
    assert_eq!(
        run(BOARD, cmd),
        "kanban\n  done[Done]\n    t3[Three]\n  todo[Todo]\n    t1[One]@{ ticket: A-1, priority: High }\n    t2[Two]\n"
    );
}

#[test]
fn moving_the_last_line_of_a_file_without_a_newline() {
    let src = "kanban\n  a[A]\n    t[T]\n  b[B]\n    u[U]";
    let (b, _) = parse(src);
    let cmd = ModelCommand::Reorder {
        id: id_of(&b, "u"),
        before: Some(id_of(&b, "t")),
    };
    assert_eq!(run(src, cmd), "kanban\n  a[A]\n    u[U]\n    t[T]\n  b[B]");
}

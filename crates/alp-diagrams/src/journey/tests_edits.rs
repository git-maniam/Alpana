//! Minimal-edit tests: one per planned command, asserting the exact output text.

use super::model::Journey;
use super::plan::plan;
use super::tests::parse;
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::apply_edits;

const SRC: &str = "journey\n    title My day\n    section Work\n        Make tea: 5: Me\n        Go up: 3: Me, Cat\n        Do work: 1: Cat # hard\n    section Home\n        Sit: 5: Me\n";

fn cst_of(src: &str) -> Cst {
    let mut b = alp_mermaid_common::cst::CstBuilder::new(src);
    b.token(alp_mermaid_common::cst::TokKind::Other, src.len());
    b.finish()
}

/// Apply `cmd` through the planner and return the new text; panics when there is no plan.
fn run(src: &str, cmd: ModelCommand) -> String {
    let (j, d) = parse(src);
    assert!(
        d.iter()
            .all(|d| d.severity != alp_mermaid_common::Severity::Error),
        "{d:?}"
    );
    let edits = plan(&j, &cst_of(src), &cmd).unwrap_or_else(|| panic!("no plan for {cmd:?}"));
    apply_edits(src, &edits).expect("edits apply")
}

fn task(j: &Journey, name: &str) -> ElementId {
    j.tasks()
        .find(|(_, _, t)| t.name == name)
        .unwrap_or_else(|| panic!("no task {name}"))
        .2
        .eid
}

fn section(j: &Journey, name: &str) -> ElementId {
    j.sections
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no section {name}"))
        .eid
}

fn actor(j: &Journey, name: &str) -> ElementId {
    j.actors
        .iter()
        .find(|a| a.name == name)
        .unwrap_or_else(|| panic!("no actor {name}"))
        .eid
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn set(src: &str, who: &str, key: &str, v: PropValue) -> String {
    let (j, _) = parse(src);
    run(
        src,
        ModelCommand::SetProperty {
            ids: vec![task(&j, who)],
            key: key.into(),
            value: v,
        },
    )
}

fn add(src: &str, kind: &str, parent: Option<ElementId>, props: Vec<(&str, PropValue)>) -> String {
    run(
        src,
        ModelCommand::AddElement {
            kind: ElementKind::new(kind),
            id_hint: None,
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
            parent,
        },
    )
}

#[test]
fn rename_a_task_changes_one_line() {
    let out = set(SRC, "Make tea", "label", s("Brew tea"));
    assert_eq!(out, SRC.replace("Make tea", "Brew tea"));
}

#[test]
fn set_a_score_keeps_the_trailing_comment() {
    let out = set(SRC, "Do work", "score", PropValue::Int(2));
    assert_eq!(out, SRC.replace("1: Cat # hard", "2: Cat # hard"));
    let out = set(SRC, "Go up", "score", PropValue::Num(3.5));
    assert_eq!(out, SRC.replace("Go up: 3:", "Go up: 3.5:"));
}

#[test]
fn actors_are_added_removed_and_replaced_in_place() {
    let cases = [
        ("Me, Cat, Dog", "Go up: 3: Me, Cat, Dog"),
        ("Me", "Go up: 3: Me"),
        ("Cat", "Go up: 3: Cat"),
        ("Me, Bat", "Go up: 3: Me, Bat"),
        ("", "Go up: 3"),
        ("Dog, Cat", "Go up: 3: Dog, Cat"),
    ];
    for (list, line) in cases {
        let out = set(SRC, "Go up", "actors", s(list));
        assert_eq!(out, SRC.replace("Go up: 3: Me, Cat", line), "{list:?}");
    }
}

#[test]
fn actors_in_awkward_spacing_keep_their_spacing() {
    let src = "journey\n  section S\n    A  :  3  :  Me ,  You , Cat  \n";
    let out = set(src, "A", "actors", s("Me, Cat"));
    assert_eq!(out, "journey\n  section S\n    A  :  3  :  Me ,  Cat  \n");
    let out = set(src, "A", "actors", s("You, Cat"));
    assert_eq!(out, "journey\n  section S\n    A  :  3  :  You , Cat  \n");
    let out = set(src, "A", "actors", s("Me, You"));
    assert_eq!(out, "journey\n  section S\n    A  :  3  :  Me ,  You  \n");
}

#[test]
fn an_actor_goes_onto_a_task_without_actors() {
    let src = "journey\n  section S\n    A: 3\n    B: 4:\n";
    let (j, _) = parse(src);
    let out = set(src, "A", "actors", s("Me"));
    assert_eq!(out, "journey\n  section S\n    A: 3: Me\n    B: 4:\n");
    let out = set(src, "B", "actors", s("Me"));
    assert_eq!(out, "journey\n  section S\n    A: 3\n    B: 4: Me\n");
    let _ = j;
}

#[test]
fn drop_an_actor_on_a_task_through_add_element() {
    let (j, _) = parse(SRC);
    let out = add(
        SRC,
        "actor",
        Some(task(&j, "Make tea")),
        vec![("label", s("Cat"))],
    );
    assert_eq!(out, SRC.replace("Make tea: 5: Me", "Make tea: 5: Me, Cat"));
}

#[test]
fn rename_an_actor_in_every_task() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::SetProperty {
            ids: vec![actor(&j, "Cat")],
            key: "label".into(),
            value: s("Dog"),
        },
    );
    assert_eq!(
        out,
        SRC.replace("Me, Cat", "Me, Dog").replace("1: Cat #", "1: Dog #")
    );
}

#[test]
fn deleting_an_actor_removes_it_from_every_task() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::RemoveElements {
            ids: vec![actor(&j, "Cat")],
            keep_children: false,
        },
    );
    assert_eq!(
        out,
        SRC.replace("Me, Cat", "Me").replace("1: Cat # hard", "1 # hard")
    );
}

#[test]
fn add_a_section_before_another_or_at_the_end() {
    let (j, _) = parse(SRC);
    let _ = j;
    let out = add(
        SRC,
        "section",
        None,
        vec![("label", s("Break")), ("index", PropValue::Int(1))],
    );
    assert_eq!(
        out,
        SRC.replace("    section Home\n", "    section Break\n    section Home\n")
    );
    let out = add(SRC, "section", None, vec![("label", s("End"))]);
    assert_eq!(out, format!("{SRC}    section End\n"));
}

#[test]
fn add_a_task_at_an_index_or_at_the_end_of_a_section() {
    let (j, _) = parse(SRC);
    let work = section(&j, "Work");
    let props = |i: i64| {
        vec![
            ("label", s("New")),
            ("score", PropValue::Int(4)),
            ("actors", s("Me")),
            ("index", PropValue::Int(i)),
        ]
    };
    let out = add(SRC, "task", Some(work), props(1));
    assert_eq!(
        out,
        SRC.replace(
            "        Go up:",
            "        New: 4: Me\n        Go up:"
        )
    );
    let out = add(SRC, "task", Some(work), props(9));
    assert_eq!(
        out,
        SRC.replace(
            "        Do work: 1: Cat # hard\n",
            "        Do work: 1: Cat # hard\n        New: 4: Me\n"
        )
    );
    let home = section(&j, "Home");
    let out = add(SRC, "task", Some(home), props(9));
    assert_eq!(out, format!("{SRC}        New: 4: Me\n"));
}

#[test]
fn add_a_task_to_an_empty_section_and_to_the_lead() {
    let src = "journey\n  section A\n  section B\n    x: 3: Me\n";
    let (j, _) = parse(src);
    let out = add(src, "task", Some(section(&j, "A")), vec![("label", s("T"))]);
    assert_eq!(out, "journey\n  section A\n    T: 3\n  section B\n    x: 3: Me\n");
    let out = add(
        src,
        "task",
        None,
        vec![("label", s("T")), ("lead", PropValue::Bool(true))],
    );
    assert_eq!(out, "journey\n  T: 3\n  section A\n  section B\n    x: 3: Me\n");
}

#[test]
fn delete_tasks_and_sections() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::RemoveElements {
            ids: vec![task(&j, "Go up")],
            keep_children: false,
        },
    );
    assert_eq!(out, SRC.replace("        Go up: 3: Me, Cat\n", ""));
    let out = run(
        SRC,
        ModelCommand::RemoveElements {
            ids: vec![section(&j, "Work")],
            keep_children: false,
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Home\n        Sit: 5: Me\n"
    );
    let out = run(
        SRC,
        ModelCommand::RemoveElements {
            ids: vec![task(&j, "Sit")],
            keep_children: false,
        },
    );
    assert_eq!(out, SRC.replace("        Sit: 5: Me\n", ""));
}

#[test]
fn reorder_a_task_within_and_across_sections() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::Reorder {
            id: task(&j, "Do work"),
            before: Some(task(&j, "Make tea")),
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Work\n        Do work: 1: Cat # hard\n        Make tea: 5: Me\n        Go up: 3: Me, Cat\n    section Home\n        Sit: 5: Me\n"
    );
    let out = run(
        SRC,
        ModelCommand::Reorder {
            id: task(&j, "Make tea"),
            before: None,
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Work\n        Go up: 3: Me, Cat\n        Do work: 1: Cat # hard\n        Make tea: 5: Me\n    section Home\n        Sit: 5: Me\n"
    );
    let out = run(
        SRC,
        ModelCommand::Reorder {
            id: task(&j, "Go up"),
            before: Some(task(&j, "Sit")),
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Work\n        Make tea: 5: Me\n        Do work: 1: Cat # hard\n    section Home\n        Go up: 3: Me, Cat\n        Sit: 5: Me\n"
    );
}

#[test]
fn reparent_to_the_end_of_a_section_or_to_the_lead() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::Reparent {
            ids: vec![task(&j, "Make tea")],
            parent: Some(section(&j, "Home")),
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Work\n        Go up: 3: Me, Cat\n        Do work: 1: Cat # hard\n    section Home\n        Sit: 5: Me\n        Make tea: 5: Me\n"
    );
    let out = run(
        SRC,
        ModelCommand::Reparent {
            ids: vec![task(&j, "Sit")],
            parent: None,
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    Sit: 5: Me\n    section Work\n        Make tea: 5: Me\n        Go up: 3: Me, Cat\n        Do work: 1: Cat # hard\n    section Home\n"
    );
}

#[test]
fn reorder_a_section_moves_its_block() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::Reorder {
            id: section(&j, "Home"),
            before: Some(section(&j, "Work")),
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Home\n        Sit: 5: Me\n    section Work\n        Make tea: 5: Me\n        Go up: 3: Me, Cat\n        Do work: 1: Cat # hard\n"
    );
    let out = run(
        SRC,
        ModelCommand::Reorder {
            id: section(&j, "Work"),
            before: None,
        },
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Home\n        Sit: 5: Me\n    section Work\n        Make tea: 5: Me\n        Go up: 3: Me, Cat\n        Do work: 1: Cat # hard\n"
    );
}

#[test]
fn a_move_with_a_score_change_is_one_edit_set() {
    let (j, _) = parse(SRC);
    let out = run(
        SRC,
        ModelCommand::Batch(vec![
            ModelCommand::Reorder {
                id: task(&j, "Do work"),
                before: Some(task(&j, "Make tea")),
            },
            ModelCommand::SetProperty {
                ids: vec![task(&j, "Do work")],
                key: "score".into(),
                value: PropValue::Int(4),
            },
        ]),
    );
    assert_eq!(
        out,
        "journey\n    title My day\n    section Work\n        Do work: 4: Cat # hard\n        Make tea: 5: Me\n        Go up: 3: Me, Cat\n    section Home\n        Sit: 5: Me\n"
    );
}

#[test]
fn the_title_is_changed_added_and_removed() {
    let (j, _) = parse(SRC);
    let _ = j;
    let out = run(
        SRC,
        ModelCommand::SetDiagramProperty {
            key: "title".into(),
            value: s("Other"),
        },
    );
    assert_eq!(out, SRC.replace("My day", "Other"));
    let out = run(
        SRC,
        ModelCommand::SetDiagramProperty {
            key: "title".into(),
            value: PropValue::None,
        },
    );
    assert_eq!(out, SRC.replace("    title My day\n", ""));
    let out = run(
        "journey\n  section S\n    A: 3: Me\n",
        ModelCommand::SetDiagramProperty {
            key: "title".into(),
            value: s("New"),
        },
    );
    assert_eq!(out, "journey\n  title New\n  section S\n    A: 3: Me\n");
}

#[test]
fn comments_blank_lines_and_crlf_survive_edits() {
    let src = "journey\r\n  # c\r\n  section S\r\n\r\n    A: 3: Me\r\n    # between\r\n    B: 4: Me\r\n";
    let out = set(src, "A", "label", s("Alpha"));
    assert_eq!(out, src.replace("A: 3", "Alpha: 3"));
    let (j, _) = parse(src);
    let out = run(
        src,
        ModelCommand::RemoveElements {
            ids: vec![task(&j, "B")],
            keep_children: false,
        },
    );
    assert_eq!(out, src.replace("    B: 4: Me\r\n", ""));
    let out = add(
        src,
        "task",
        Some(section(&j, "S")),
        vec![("label", s("C"))],
    );
    assert!(out.ends_with("    B: 4: Me\r\n    C: 3\r\n"), "{out:?}");
}

#[test]
fn a_last_line_without_a_newline_is_handled() {
    let src = "journey\n  section S\n    A: 3: Me\n    B: 4: Me";
    let (j, _) = parse(src);
    let out = add(src, "task", Some(section(&j, "S")), vec![("label", s("C"))]);
    assert_eq!(out, "journey\n  section S\n    A: 3: Me\n    B: 4: Me\n    C: 3");
    let out = run(
        src,
        ModelCommand::RemoveElements {
            ids: vec![task(&j, "B")],
            keep_children: false,
        },
    );
    assert_eq!(out, "journey\n  section S\n    A: 3: Me");
}

#[test]
fn commands_without_a_plan_return_none() {
    let (j, _) = parse(SRC);
    let cst = cst_of(SRC);
    let two_moves = ModelCommand::Batch(vec![
        ModelCommand::Reorder {
            id: task(&j, "Sit"),
            before: Some(task(&j, "Make tea")),
        },
        ModelCommand::Reorder {
            id: task(&j, "Go up"),
            before: None,
        },
    ]);
    assert!(plan(&j, &cst, &two_moves).is_none());
    let connect = ModelCommand::Connect {
        from: task(&j, "Sit"),
        to: task(&j, "Go up"),
        props: Vec::new(),
    };
    assert!(plan(&j, &cst, &connect).is_none());
}

#[test]
fn accessibility_text_is_edited_as_diagram_properties() {
    use alp_core::model::{DiagramModel, SerializeStyle};
    let (mut j, _) = parse("journey\n  title T\n  accTitle: Old\n  section S\n    A: 3: Me\n");
    let d = |k: &str, v: PropValue| ModelCommand::SetDiagramProperty { key: k.into(), value: v };
    assert_eq!(j.diagram_property("accTitle"), Some(s("Old")));
    j.apply(&d("accTitle", s("New"))).unwrap();
    j.apply(&d("accDescr", s("line one\nline two"))).unwrap();
    let out = j.serialize(&SerializeStyle::default());
    assert!(out.contains("accTitle: New\n"), "{out}");
    assert!(out.contains("accDescr {\n    line one\n    line two\n}") || out.contains("accDescr {\n  line one"), "{out}");
    let (again, _) = parse(&out);
    assert_eq!(again.diagram_property("accDescr"), Some(s("line one\nline two")));
    j.apply(&d("accTitle", PropValue::None)).unwrap();
    assert_eq!(j.diagram_property("accTitle"), None);
    assert!(j.apply(&d("accTitle", s("a\nb"))).is_err());
}

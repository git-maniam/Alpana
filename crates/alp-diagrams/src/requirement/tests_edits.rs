//! Minimal-edit tests of the Requirement planner: each canvas command rewrites only the lines it
//! names.

use super::model::Requirement;
use super::plan;
use super::tests::parse;
use alp_core::ElementId;
use alp_core::model::{DiagramModel, EdgeEnd, ElementKind, ModelCommand, PropValue, SerializeStyle};

const SRC: &str = "requirementDiagram\n    requirement r1 {\n        id: 1\n        text: First one\n        risk: high\n    }\n    functionalRequirement r2 {\n        id: 2\n    }\n    element e1 {\n        type: svc\n    }\n    e1 - satisfies -> r1\n    r2 <- contains - r1\n";

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn eid(m: &Requirement, name: &str) -> ElementId {
    m.nodes.get(name).map(|n| n.eid).expect(name)
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.into(), value: v }
}

/// Apply the planned edits of `cmd` to `src`; panics when the planner declines.
fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let edits = plan::plan(&p.m, &p.cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    let mut out = src.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.clone(), &e.new_text);
    }
    let mut want = p.m.clone();
    want.apply(cmd).unwrap();
    let got = parse(&out);
    assert!(got.errors.is_empty(), "{out}");
    assert_eq!(got.m.serialize(&SerializeStyle::default()), want.serialize(&SerializeStyle::default()));
    out
}

fn declines(src: &str, cmd: &ModelCommand) -> bool {
    let p = parse(src);
    plan::plan(&p.m, &p.cst, cmd).is_none()
}

#[test]
fn changing_the_type_changes_one_token() {
    let m = parse(SRC).m;
    let out = run(SRC, &set(eid(&m, "r1"), "type", s("designConstraint")));
    assert_eq!(out, SRC.replacen("    requirement r1", "    designConstraint r1", 1));
    let out = run(SRC, &set(eid(&m, "r2"), "type", s("requirement")));
    assert_eq!(out, SRC.replacen("functionalRequirement r2", "requirement r2", 1));
}

#[test]
fn fields_are_replaced_inserted_and_removed() {
    let m = parse(SRC).m;
    let r1 = eid(&m, "r1");
    assert_eq!(run(SRC, &set(r1, "text", s("Second"))), SRC.replace("First one", "Second"));
    assert_eq!(run(SRC, &set(r1, "id", s("1.1"))), SRC.replacen("id: 1\n", "id: 1.1\n", 1));
    // A value the grammar cannot hold bare is quoted.
    assert_eq!(run(SRC, &set(r1, "text", s("a - b"))), SRC.replace("First one", "\"a - b\""));
    assert_eq!(run(SRC, &set(r1, "risk", s("low"))), SRC.replace("risk: high", "risk: low"));
    assert_eq!(run(SRC, &set(r1, "risk", s(""))), SRC.replace("        risk: high\n", ""));
    assert_eq!(
        run(SRC, &set(r1, "verifymethod", s("test"))),
        SRC.replace("        risk: high\n", "        risk: high\n        verifymethod: test\n")
    );
    assert_eq!(
        run(SRC, &set(eid(&m, "r2"), "text", s("Second one"))),
        SRC.replace("        id: 2\n", "        id: 2\n        text: Second one\n")
    );
    assert_eq!(
        run(SRC, &set(eid(&m, "e1"), "docref", s("docs/e1"))),
        SRC.replace("        type: svc\n", "        type: svc\n        docref: docs/e1\n")
    );
    // The source's spelling of an unchanged enum is kept, so there is nothing to write.
    assert!(declines(SRC, &set(r1, "risk", s("high"))));
}

#[test]
fn a_field_in_an_empty_block_goes_after_the_brace() {
    let src = "requirementDiagram\n  element e1 {\n  }\n";
    let m = parse(src).m;
    assert_eq!(run(src, &set(eid(&m, "e1"), "type", s("api"))), "requirementDiagram\n  element e1 {\n    type: api\n  }\n");
}

#[test]
fn rename_changes_every_mention() {
    let m = parse(SRC).m;
    let out = run(SRC, &set(eid(&m, "r1"), "name", s("req_one")));
    assert_eq!(out, SRC.replace("r1", "req_one"));
    let out = run(SRC, &set(eid(&m, "e1"), "label", s("web-app")));
    assert_eq!(out, SRC.replace("element e1", "element \"web-app\"").replace("e1 - sat", "\"web-app\" - sat"));
}

#[test]
fn relation_type_direction_and_ends() {
    let m = parse(SRC).m;
    let (a, b) = (m.relations[0].eid, m.relations[1].eid);
    assert_eq!(run(SRC, &set(a, "type", s("verifies"))), SRC.replace("satisfies", "verifies"));
    assert_eq!(run(SRC, &set(b, "direction", s("forward"))), SRC.replace("r2 <- contains - r1", "r1 - contains -> r2"));
    assert_eq!(run(SRC, &set(a, "direction", s("backward"))), SRC.replace("e1 - satisfies -> r1", "r1 <- satisfies - e1"));
    let re = ModelCommand::Reconnect { edge: a, end: EdgeEnd::To, to: eid(&m, "r2") };
    assert_eq!(run(SRC, &re), SRC.replace("e1 - satisfies -> r1", "e1 - satisfies -> r2"));
    // A backward relation's "from" end is the second name in the text.
    let re = ModelCommand::Reconnect { edge: b, end: EdgeEnd::From, to: eid(&m, "e1") };
    assert_eq!(run(SRC, &re), SRC.replace("r2 <- contains - r1", "r2 <- contains - e1"));
}

#[test]
fn add_connect_and_remove() {
    let m = parse(SRC).m;
    let add = ModelCommand::AddElement {
        kind: ElementKind::new("requirement"),
        id_hint: None,
        props: vec![("type".into(), s("interfaceRequirement")), ("text".into(), s("Describe the requirement"))],
        parent: None,
    };
    let out = run(SRC, &add);
    assert_eq!(out, format!("{SRC}    interfaceRequirement req1 {{\n        text: Describe the requirement\n    }}\n"));
    let el = ModelCommand::AddElement { kind: ElementKind::new("element"), id_hint: Some("api".into()), props: vec![], parent: None };
    assert_eq!(run(SRC, &el), format!("{SRC}    element api {{\n    }}\n"));
    let connect = ModelCommand::Connect {
        from: eid(&m, "e1"),
        to: eid(&m, "r2"),
        props: vec![("type".into(), s("refines"))],
    };
    assert_eq!(run(SRC, &connect), format!("{SRC}    e1 - refines -> r2\n"));
    let default = ModelCommand::Connect { from: eid(&m, "r2"), to: eid(&m, "r1"), props: vec![] };
    assert_eq!(run(SRC, &default), format!("{SRC}    r2 - traces -> r1\n"));
    let rm = ModelCommand::RemoveElements { ids: vec![m.relations[0].eid], keep_children: false };
    assert_eq!(run(SRC, &rm), SRC.replace("    e1 - satisfies -> r1\n", ""));
    let rm = ModelCommand::RemoveElements { ids: vec![eid(&m, "e1")], keep_children: false };
    assert_eq!(
        run(SRC, &rm),
        SRC.replace("    element e1 {\n        type: svc\n    }\n", "").replace("    e1 - satisfies -> r1\n", "")
    );
}

#[test]
fn direction_is_added_changed_and_cleared() {
    let dir = |v: &str| ModelCommand::SetDiagramProperty { key: "direction".into(), value: s(v) };
    let out = run(SRC, &dir("LR"));
    assert_eq!(out, SRC.replacen("requirementDiagram\n", "requirementDiagram\n    direction LR\n", 1));
    assert_eq!(run(&out, &dir("BT")), out.replace("LR", "BT"));
    assert_eq!(run(&out, &dir("")), SRC);
}

#[test]
fn commands_with_no_minimal_form_fall_back() {
    let m = parse(SRC).m;
    let r = m.relations[0].eid;
    assert!(declines(SRC, &ModelCommand::Batch(vec![set(r, "type", s("traces")), set(r, "type", s("copies"))])));
    assert!(declines(SRC, &set(eid(&m, "r1"), "classes", s("hot"))));
}

#[test]
fn the_label_edit_of_the_canvas_renames() {
    let m = parse(SRC).m;
    let out = run(SRC, &set(eid(&m, "r2"), "label", s("r2b")));
    assert_eq!(out, SRC.replace("r2", "r2b"));
}

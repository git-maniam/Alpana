//! Minimal-edit tests: one exact-output test per planned command, plus the cases where the
//! planner must decline.

use super::doc::Usecase;
use super::plan;
use super::tests::parse_full;
use alp_core::model::{EdgeEnd, ModelCommand, PropValue};
use alp_core::{ElementId, ElementKind};
use alp_mermaid_common::apply_edits;

fn id(u: &Usecase, name: &str) -> ElementId {
    u.eid_of(name).expect(name)
}

fn text(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

fn set(u: &Usecase, name: &str, key: &str, v: &str) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id(u, name)],
        key: key.to_string(),
        value: text(v),
    }
}

/// The text after the planned edits, `None` when the planner declines.
fn run(src: &str, cmd: impl FnOnce(&Usecase) -> ModelCommand) -> Option<String> {
    let (u, cst, _) = parse_full(src);
    let cmd = cmd(&u);
    let edits = plan::plan(&u, &cst, &cmd)?;
    Some(apply_edits(src, &edits).expect("edits apply"))
}

fn add(kind: &str, hint: Option<&str>, props: &[(&str, &str)], parent: Option<ElementId>) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: hint.map(str::to_string),
        props: props.iter().map(|(k, v)| ((*k).to_string(), text(v))).collect(),
        parent,
    }
}

const SHOP: &str = "usecase-beta\n%% the shop\n    actor Customer\n    Login(\"Log in\")\n    Pay(\"Pay\")\n    Customer   -->   Login\n    Customer -- \"buys\" --> Pay\n";

#[test]
fn a_label_edit_changes_one_line_and_keeps_the_rest_byte_identical() {
    let out = run(SHOP, |u| set(u, "Login", "label", "Sign in")).unwrap();
    assert_eq!(out, SHOP.replace("Login(\"Log in\")", "Login(\"Sign in\")"));
}

#[test]
fn setting_a_property_to_its_current_value_edits_nothing() {
    let (u, cst, _) = parse_full(SHOP);
    let cmd = set(&u, "Login", "label", "Log in");
    let edits = plan::plan(&u, &cst, &cmd).unwrap();
    assert_eq!(apply_edits(SHOP, &edits).unwrap(), SHOP);
}

#[test]
fn a_label_on_an_undeclared_entity_is_written_where_it_is_first_used() {
    let out = run("usecase-beta\nA --> B\nB --> C\n", |u| set(u, "A", "label", "Alice")).unwrap();
    assert_eq!(out, "usecase-beta\nA(\"Alice\") --> B\nB --> C\n");
}

#[test]
fn entity_properties_rewrite_only_the_name_group() {
    let src = "usecase-beta\nactor A(\"Ann\") <<role>>\nA --> U\n";
    let out = run(src, |u| set(u, "A", "variant", "hollow")).unwrap();
    assert_eq!(out, "usecase-beta\nactor A(\"Ann\")@{ type: hollow } <<role>>\nA --> U\n");
    let out = run(src, |u| set(u, "A", "stereotype", "")).unwrap();
    assert_eq!(out, "usecase-beta\nactor A(\"Ann\")\nA --> U\n");
    let out = run("usecase-beta\nU(\"x\")\n", |u| set(u, "U", "shape", "rect")).unwrap();
    assert_eq!(out, "usecase-beta\nU[\"x\"]\n");
}

#[test]
fn renaming_an_id_rewrites_every_use_and_the_styling_statements() {
    let src = "usecase-beta\nactor C\nLogin(\"Log in\")\nC --> Login\nnote for Login \"hi\"\nclass Login hot\nstyle Login stroke-width:2px\nclassDef hot stroke-width:1px\n";
    let out = run(src, |u| set(u, "Login", "id", "Auth")).unwrap();
    assert_eq!(
        out,
        "usecase-beta\nactor C\nAuth(\"Log in\")\nC --> Auth\nnote for Auth \"hi\"\nclass Auth hot\nstyle Auth stroke-width:2px\nclassDef hot stroke-width:1px\n"
    );
}

#[test]
fn renaming_a_string_named_entity_keeps_its_label() {
    let out = run("usecase-beta\n\"Reset password\"\nA --> \"Reset password\"\n", |u| {
        set(u, "Reset_password", "id", "Reset")
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nReset(\"Reset password\")\nA --> Reset\n");
}

#[test]
fn an_entity_with_two_declarations_has_no_minimal_edit() {
    let src = "usecase-beta\nactor A\nactor A@{ type: hollow }\n";
    assert_eq!(run(src, |u| set(u, "A", "label", "Ann")), None);
}

#[test]
fn adding_an_element_appends_one_line() {
    let src = "usecase-beta\nactor A\n";
    let out = run(src, |_| add("actor", Some("Bob"), &[], None)).unwrap();
    assert_eq!(out, "usecase-beta\nactor A\nactor Bob\n");
    let out = run(src, |_| add("usecase", Some("Go"), &[("label", "Go now"), ("shape", "rect")], None)).unwrap();
    assert_eq!(out, "usecase-beta\nactor A\nGo[\"Go now\"]\n");
    let out = run(src, |_| add("boundary", Some("Sys"), &[("label", "System")], None)).unwrap();
    assert_eq!(out, "usecase-beta\nactor A\nsystemBoundary Sys[\"System\"]\nend\n");
    let out = run(src, |_| add("note", None, &[("label", "Hello"), ("target", "A")], None)).unwrap();
    assert_eq!(out, "usecase-beta\nactor A\nnote for A \"Hello\"\n");
    let out = run(src, |_| add("json", Some("T"), &[], None)).unwrap();
    assert_eq!(out, "usecase-beta\nactor A\njson T@{ \"key\": \"value\" }\n");
}

#[test]
fn adding_to_a_boundary_goes_before_its_end_with_the_members_indent() {
    let src = "usecase-beta\n  systemBoundary Box\n      One\n  end\nX\n";
    let out = run(src, |u| add("usecase", Some("Two"), &[], Some(id(u, "Box")))).unwrap();
    assert_eq!(out, "usecase-beta\n  systemBoundary Box\n      One\n      Two\n  end\nX\n");
    let src = "usecase-beta\nsystemBoundary Box\nend\n";
    let out = run(src, |u| add("usecase", Some("Two"), &[], Some(id(u, "Box")))).unwrap();
    assert_eq!(out, "usecase-beta\nsystemBoundary Box\n    Two\nend\n");
}

#[test]
fn adding_to_a_document_without_a_final_newline_and_crlf() {
    let out = run("usecase-beta\nactor A", |_| add("actor", Some("B"), &[], None)).unwrap();
    assert_eq!(out, "usecase-beta\nactor A\nactor B");
    let out = run("usecase-beta\r\nactor A\r\n", |_| add("actor", Some("B"), &[], None)).unwrap();
    assert_eq!(out, "usecase-beta\r\nactor A\r\nactor B\r\n");
}

#[test]
fn connecting_appends_the_relationship_line() {
    let src = "usecase-beta\nU\nV\nactor A\n";
    let out = run(src, |u| ModelCommand::Connect {
        from: id(u, "U"),
        to: id(u, "V"),
        props: vec![("kind".into(), text("include"))],
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nU\nV\nactor A\nU ..> : include V\n");
    let out = run(src, |u| ModelCommand::Connect {
        from: id(u, "A"),
        to: id(u, "U"),
        props: vec![("label".into(), text("uses")), ("id".into(), text("e1")), ("animation".into(), text("fast"))],
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nU\nV\nactor A\nA e1@-- \"uses\" --> U\ne1@{ animation: fast }\n");
}

#[test]
fn relationship_properties_rewrite_only_the_operator() {
    let out = run(SHOP, |u| ModelCommand::SetProperty {
        ids: vec![u.rels[1].eid],
        key: "label".into(),
        value: text("orders"),
    })
    .unwrap();
    assert_eq!(out, SHOP.replace("\"buys\"", "\"orders\""));
    let out = run(SHOP, |u| ModelCommand::SetProperty {
        ids: vec![u.rels[0].eid],
        key: "arrow".into(),
        value: text("circle"),
    })
    .unwrap();
    assert_eq!(out, SHOP.replace("Customer   -->   Login", "Customer --o Login"));
}

#[test]
fn animation_is_written_as_an_assignment_statement() {
    let src = "usecase-beta\nA e1@--> B\n";
    let out = run(src, |u| ModelCommand::SetProperty {
        ids: vec![u.rels[0].eid],
        key: "animation".into(),
        value: text("slow"),
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nA e1@--> B\ne1@{ animation: slow }\n");
    let src = "usecase-beta\nA e1@--> B\ne1@{ animation: slow }\n";
    let out = run(src, |u| ModelCommand::SetProperty {
        ids: vec![u.rels[0].eid],
        key: "animation".into(),
        value: text(""),
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nA e1@--> B\n");
}

#[test]
fn removing_a_relationship_deletes_its_line() {
    let out = run(SHOP, |u| ModelCommand::RemoveElements {
        ids: vec![u.rels[1].eid],
        keep_children: false,
    })
    .unwrap();
    assert_eq!(out, SHOP.replace("    Customer -- \"buys\" --> Pay\n", ""));
}

#[test]
fn removing_an_element_deletes_it_and_its_relationships() {
    let out = run(SHOP, |u| ModelCommand::RemoveElements {
        ids: vec![id(u, "Pay")],
        keep_children: false,
    })
    .unwrap();
    assert_eq!(
        out,
        "usecase-beta\n%% the shop\n    actor Customer\n    Login(\"Log in\")\n    Customer   -->   Login\n"
    );
}

#[test]
fn removing_a_boundary_deletes_the_block_and_what_touches_its_members() {
    let src = "usecase-beta\nactor A\nsystemBoundary Box\n    One\n    Two\nend\nA --> One\nA --> Two\nA --> Out\nnote for One \"n\"\n";
    let out = run(src, |u| ModelCommand::RemoveElements {
        ids: vec![id(u, "Box")],
        keep_children: false,
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nactor A\nA --> Out\n");
}

#[test]
fn removing_from_a_declaration_list_declines() {
    let src = "usecase-beta\nactor A, B\n";
    assert_eq!(
        run(src, |u| ModelCommand::RemoveElements {
            ids: vec![id(u, "A")],
            keep_children: false
        }),
        None
    );
}

#[test]
fn removing_the_class_target_rewrites_the_class_statement() {
    let src = "usecase-beta\nA\nB\nclass A,B hot\nclassDef hot stroke-width:1px\n";
    let out = run(src, |u| ModelCommand::RemoveElements {
        ids: vec![id(u, "A")],
        keep_children: false,
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nB\nclass B hot\nclassDef hot stroke-width:1px\n");
}

#[test]
fn the_direction_is_replaced_or_inserted() {
    let dir = |v: &str| ModelCommand::SetDiagramProperty {
        key: "direction".into(),
        value: text(v),
    };
    let out = run("usecase-beta\ndirection LR\nA\n", |_| dir("TB")).unwrap();
    assert_eq!(out, "usecase-beta\ndirection TB\nA\n");
    let out = run("usecase-beta\nA\n", |_| dir("TB")).unwrap();
    assert_eq!(out, "usecase-beta\ndirection TB\nA\n");
}

#[test]
fn reconnecting_swaps_the_endpoint_name() {
    let src = "usecase-beta\nB\nA --> B\nC\n";
    let out = run(src, |u| ModelCommand::Reconnect {
        edge: u.rels[0].eid,
        end: EdgeEnd::To,
        to: id(u, "C"),
    })
    .unwrap();
    assert_eq!(out, "usecase-beta\nB\nA --> C\nC\n");
}

#[test]
fn unsupported_commands_decline() {
    let src = "usecase-beta\nsystemBoundary Box\n    One\nend\nTwo\n";
    let out = run(src, |u| ModelCommand::Reparent {
        ids: vec![id(u, "Two")],
        parent: Some(id(u, "Box")),
    });
    assert_eq!(out, None);
    let out = run(src, |u| ModelCommand::Batch(vec![set(u, "One", "label", "x")]));
    assert_eq!(out, None);
}

//! Minimal-edit tests of the ER planner: each canvas command rewrites only the lines it names.

use super::model::Er;
use super::plan;
use super::tests::parse;
use alp_core::ElementId;
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue, SerializeStyle};

/// A document whose statement order is not the canonical one, to prove untouched lines stay put.
const SRC: &str = "erDiagram\n    CUSTOMER ||--o{ ORDER : places\n    ORDER ||--|{ LINE_ITEM : contains\n    CUSTOMER {\n        string name\n        string email PK\n    }\n";

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn eid(er: &Er, name: &str) -> ElementId {
    er.entities.get(name).map(|e| e.eid).or_else(|| er.subgraph(name).map(|g| g.eid)).expect(name)
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.into(), value: v }
}

/// Apply the planned edits of `cmd` to `src`; panics when the planner declines.
fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let edits = plan::plan(&p.er, &p.cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    let mut out = src.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.clone(), &e.new_text);
    }
    // The result parses to the same model as applying the command to the model.
    let mut want = p.er.clone();
    want.apply(cmd).unwrap();
    let got = parse(&out);
    assert!(got.errors.is_empty(), "{out}");
    assert_eq!(got.er.serialize(&SerializeStyle::default()), want.serialize(&SerializeStyle::default()));
    out
}

fn declines(src: &str, cmd: &ModelCommand) -> bool {
    let p = parse(src);
    plan::plan(&p.er, &p.cst, cmd).is_none()
}

#[test]
fn relationship_label_cardinality_and_line_style() {
    let er = parse(SRC).er;
    let rel = er.relationships[0].eid;
    assert_eq!(run(SRC, &set(rel, "label", s("orders"))), SRC.replace(": places", ": orders"));
    assert_eq!(
        run(SRC, &set(rel, "label", s("is placed by"))),
        SRC.replace(": places", ": \"is placed by\"")
    );
    assert_eq!(run(SRC, &set(rel, "right_card", s("one_or_more"))), SRC.replacen("||--o{", "||--|{", 1));
    assert_eq!(run(SRC, &set(rel, "left_card", s("zero_or_one"))), SRC.replacen("CUSTOMER ||--o{", "CUSTOMER |o--o{", 1));
    assert_eq!(run(SRC, &set(rel, "identifying", PropValue::Bool(false))), SRC.replacen("||--o{", "||..o{", 1));
}

#[test]
fn rename_changes_every_mention() {
    let er = parse(SRC).er;
    let out = run(SRC, &set(eid(&er, "CUSTOMER"), "id", s("CLIENT")));
    assert_eq!(out, SRC.replace("CUSTOMER", "CLIENT"));
}

#[test]
fn alias_set_change_and_clear() {
    let er = parse(SRC).er;
    let out = run(SRC, &set(eid(&er, "CUSTOMER"), "alias", s("Client")));
    assert_eq!(out, SRC.replace("    CUSTOMER {", "    CUSTOMER[Client] {"));
    let out2 = run(&out, &set(eid(&parse(&out).er, "CUSTOMER"), "alias", s("Buyer")));
    assert_eq!(out2, out.replace("Client", "Buyer"));
    let out3 = run(&out, &set(eid(&parse(&out).er, "CUSTOMER"), "alias", PropValue::None));
    assert_eq!(out3, SRC);
    // An entity without a declaration gets one, after its first mention.
    let out4 = run(SRC, &set(eid(&er, "LINE_ITEM"), "alias", s("Line")));
    assert!(out4.starts_with(SRC.lines().take(3).collect::<Vec<_>>().join("\n").as_str()), "{out4}");
    assert!(out4.contains("LINE_ITEM[Line]"), "{out4}");
}

#[test]
fn attributes_replace_the_block_or_make_one() {
    let er = parse(SRC).er;
    let out = run(SRC, &set(eid(&er, "CUSTOMER"), "attributes", s("string name\nstring email PK\nint age")));
    assert_eq!(out, SRC.replace("        string email PK\n", "        string email PK\n        int age\n"));
    let out = run(SRC, &set(eid(&er, "ORDER"), "attributes", s("int number PK")));
    assert!(out.contains("ORDER {\n        int number PK\n    }\n"), "{out}");
    assert!(out.starts_with("erDiagram\n    CUSTOMER ||--o{ ORDER : places\n"), "{out}");
}

#[test]
fn add_entity_and_connect_append_lines() {
    let er = parse(SRC).er;
    let add = ModelCommand::AddElement {
        kind: ElementKind::new("entity"),
        id_hint: Some("PRODUCT".into()),
        props: vec![("attributes".into(), s("int id PK"))],
        parent: None,
    };
    assert_eq!(run(SRC, &add), format!("{SRC}    PRODUCT {{\n        int id PK\n    }}\n"));
    let plain = ModelCommand::AddElement {
        kind: ElementKind::new("entity"),
        id_hint: Some("PRODUCT".into()),
        props: vec![],
        parent: None,
    };
    assert_eq!(run(SRC, &plain), format!("{SRC}    PRODUCT\n"));
    let connect = ModelCommand::Connect { from: eid(&er, "LINE_ITEM"), to: eid(&er, "CUSTOMER"), props: vec![] };
    let out = run(SRC, &connect);
    assert!(out.contains("    ORDER ||--|{ LINE_ITEM : contains\n    LINE_ITEM ||--o{ CUSTOMER : \"\"\n"), "{out}");
}

#[test]
fn remove_relationship_and_entity() {
    let er = parse(SRC).er;
    let out = run(SRC, &ModelCommand::RemoveElements { ids: vec![er.relationships[1].eid], keep_children: false });
    assert_eq!(out, SRC.replace("    ORDER ||--|{ LINE_ITEM : contains\n", "    LINE_ITEM\n"));
    // (The entity at the other end stays; it is declared on its own.) Removing an entity removes its relationships and its block; the others stay declared.
    let out = run(SRC, &ModelCommand::RemoveElements { ids: vec![eid(&er, "CUSTOMER")], keep_children: false });
    let got = parse(&out).er;
    assert!(got.entities.get("CUSTOMER").is_none());
    assert_eq!(got.relationships.len(), 1);
    assert!(out.contains("ORDER ||--|{ LINE_ITEM : contains"), "{out}");
}

#[test]
fn direction_and_subgraphs() {
    let er = parse(SRC).er;
    let out = run(SRC, &ModelCommand::SetDiagramProperty { key: "direction".into(), value: s("LR") });
    assert_eq!(out, SRC.replacen("erDiagram\n", "erDiagram\n    direction LR\n", 1));
    let sub = ModelCommand::AddElement {
        kind: ElementKind::new("subgraph"),
        id_hint: Some("shop".into()),
        props: vec![("title".into(), s("Shop"))],
        parent: None,
    };
    let out = run(SRC, &sub);
    assert!(out.contains("subgraph shop [Shop]\n    end\n"), "{out}");
    let _ = er;
}

#[test]
fn commands_with_no_minimal_form_fall_back() {
    let er = parse(SRC).er;
    let rel = er.relationships[0].eid;
    assert!(declines(SRC, &ModelCommand::Batch(vec![set(rel, "label", s("a")), set(rel, "label", s("b"))])));
    assert!(declines(SRC, &set(eid(&er, "ORDER"), "classes", s("hot"))));
}

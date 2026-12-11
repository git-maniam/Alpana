//! Minimal-edit tests: one canvas command, the exact text that comes out.

use super::model::ClassDiagram;
use super::plan;
use super::tests::parse;
use alp_core::model::{DiagramModel, EdgeEnd, ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;

const SRC: &str = "classDiagram
    direction LR
    class Animal {
        +String name
        +eat() void
    }
    class Dog
    Animal <|-- Dog : extends
    Dog \"1\" --> \"*\" Bone
    note for Dog \"Good boy\"
";

fn cid(m: &ClassDiagram, name: &str) -> ElementId {
    m.elements().into_iter().find(|e| e.mermaid_id.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}")).id
}

fn kind_nth(m: &ClassDiagram, kind: &str, n: usize) -> ElementId {
    m.elements().into_iter().filter(|e| e.kind.0 == kind).nth(n).expect(kind).id
}

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.into(), value: v }
}

/// The text after applying the minimal plan; panics when the planner falls back.
fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.errors());
    let edits = plan::plan(&p.m, &p.cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    alp_mermaid_common::diag::apply_edits(src, &edits).expect("edits apply")
}

fn model() -> ClassDiagram {
    parse(SRC).m
}

#[test]
fn class_label_and_generic() {
    let m = model();
    let out = run(SRC, &set(cid(&m, "Dog"), "label", s("Puppy")));
    assert_eq!(out, SRC.replace("class Dog\n", "class Dog[\"Puppy\"]\n"));
    let out = run(SRC, &set(cid(&m, "Dog"), "generic", s("T")));
    assert_eq!(out, SRC.replace("class Dog\n", "class Dog~T~\n"));
}

#[test]
fn rename_changes_every_mention() {
    let m = model();
    let out = run(SRC, &set(cid(&m, "Dog"), "id", s("Hound")));
    assert_eq!(out, SRC.replace("Dog", "Hound"));
}

#[test]
fn annotation_is_added_to_the_block() {
    let m = model();
    let out = run(SRC, &set(cid(&m, "Animal"), "annotation", s("abstract")));
    assert_eq!(out, SRC.replace("class Animal {\n", "class Animal {\n        <<abstract>>\n"));
}

#[test]
fn members_block_is_created_and_rewritten() {
    let m = model();
    let out = run(SRC, &set(cid(&m, "Dog"), "members", s("+bark() void")));
    assert_eq!(out, SRC.replace("class Dog\n", "class Dog {\n        +bark() void\n    }\n"));
    let out = run(SRC, &set(cid(&m, "Animal"), "members", s("+age int")));
    assert_eq!(out, SRC.replace("        +String name\n        +eat() void\n", "        +age int\n"));
}

#[test]
fn relation_kind_cardinalities_and_label() {
    let m = model();
    let rel = kind_nth(&m, "relation", 0);
    let out = run(SRC, &set(rel, "label", s("is a")));
    assert_eq!(out, SRC.replace(": extends", ": is a"));
    let out = run(SRC, &set(rel, "kind", s("composition")));
    assert_eq!(out, SRC.replace("Animal <|-- Dog", "Animal *-- Dog"));
    let rel2 = kind_nth(&m, "relation", 1);
    let out = run(SRC, &set(rel2, "card_to", s("many")));
    assert_eq!(out, SRC.replace("\"*\"", "\"many\""));
    let out = run(SRC, &set(rel2, "line", s("dashed")));
    assert_eq!(out, SRC.replace("Dog \"1\" --> ", "Dog \"1\" ..> "));
}

#[test]
fn direction_note_text_and_target() {
    let m = model();
    let out = run(SRC, &ModelCommand::SetDiagramProperty { key: "direction".into(), value: s("TB") });
    assert_eq!(out, SRC.replace("direction LR", "direction TB"));
    let note = kind_nth(&m, "note", 0);
    let out = run(SRC, &set(note, "label", s("Loyal")));
    assert_eq!(out, SRC.replace("Good boy", "Loyal"));
}

#[test]
fn add_class_namespace_and_note_append_lines() {
    let add = |kind: &str, props: Vec<(String, PropValue)>| ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props,
        parent: None,
    };
    let out = run(SRC, &add("class", vec![("label".into(), s("Cat"))]));
    assert_eq!(out, format!("{SRC}    class Class1[\"Cat\"]\n"));
    let out = run(SRC, &add("note", vec![("label".into(), s("Hi"))]));
    assert!(out.starts_with(SRC) && out.ends_with("note \"Hi\"\n"), "{out}");
    let out = run(SRC, &add("namespace", vec![]));
    assert!(out.starts_with(SRC) && out.contains("namespace ns1 {"), "{out}");
}

#[test]
fn connect_reconnect_and_remove() {
    let m = model();
    let (animal, dog) = (cid(&m, "Animal"), cid(&m, "Dog"));
    let out = run(SRC, &ModelCommand::Connect { from: dog, to: animal, props: vec![] });
    assert_eq!(out, SRC.replace("    note for", "    Dog --> Animal\n    note for"));
    let rel = kind_nth(&m, "relation", 1);
    let out = run(SRC, &ModelCommand::Reconnect { edge: rel, end: EdgeEnd::From, to: animal });
    assert_eq!(out, SRC.replace("Dog \"1\" --> \"*\" Bone", "Animal \"1\" --> \"*\" Bone"));
    let out = run(SRC, &ModelCommand::RemoveElements { ids: vec![rel], keep_children: false });
    assert_eq!(out, SRC.replace("    Dog \"1\" --> \"*\" Bone\n", ""));
    let out = run(SRC, &ModelCommand::RemoveElements { ids: vec![dog], keep_children: false });
    assert_eq!(out, "classDiagram\n    direction LR\n    class Animal {\n        +String name\n        +eat() void\n    }\n");
}

#[test]
fn unusual_cases_fall_back_to_regeneration() {
    let m = model();
    let p = parse(SRC);
    let cmd = ModelCommand::Reparent { ids: vec![cid(&m, "Dog")], parent: None };
    assert!(plan::plan(&p.m, &p.cst, &cmd).is_none());
}

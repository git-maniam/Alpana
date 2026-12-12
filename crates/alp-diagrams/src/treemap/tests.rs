use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

fn ids(src: &str) -> Vec<alp_core::ElementId> {
    parse_doc(KIND, src).0.elements().iter().map(|e| e.id).collect()
}

const SRC: &str = "treemap-beta\n    \"Main\"\n        \"A\": 20\n        \"B\":::important\n            \"B1\": 10\n    \"C\": 5\n    classDef important fill:#f96;\n";

#[test]
fn round_trips_classes_and_classdef() {
    let (m, _) = parse_doc(KIND, SRC);
    assert_eq!(m.elements().len(), 5);
    assert_eq!(canonical(KIND, SRC), SRC);
}

#[test]
fn value_edit_one_line() {
    let id = ids(SRC)[1];
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![id],
            key: "value".into(),
            value: PropValue::Num(25.0),
        },
    );
    assert_eq!(out, SRC.replace("\"A\": 20", "\"A\": 25"));
}

#[test]
fn new_top_level_tile_goes_before_classdef() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("leaf"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert_eq!(out, SRC.replace("    classDef", "    \"Leaf\": 10\n    classDef"));
}

#[test]
fn leaf_cannot_become_a_parent() {
    let e = ids(SRC);
    let (mut m, _) = parse_doc(KIND, SRC);
    let r = m.apply(&ModelCommand::Reparent {
        ids: vec![e[0]],
        parent: Some(e[1]),
    });
    assert!(r.is_err());
}

#[test]
fn negative_value_is_refused() {
    let (mut m, _) = parse_doc(KIND, SRC);
    let id = m.elements()[1].id;
    assert!(m
        .apply(&ModelCommand::SetProperty {
            ids: vec![id],
            key: "value".into(),
            value: PropValue::Num(-1.0),
        })
        .is_err());
}

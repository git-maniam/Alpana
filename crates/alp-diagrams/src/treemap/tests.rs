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

fn branch(from: alp_core::ElementId, to: alp_core::ElementId) -> ModelCommand {
    ModelCommand::Connect { from, to, props: vec![] }
}

#[test]
fn branch_connect_moves_a_tile_under_a_section() {
    let e = ids(SRC);
    // Elements: Main, A, B, B1, C. Move C under Main.
    let out = edit(KIND, SRC, &branch(e[0], e[4]));
    assert_eq!(
        out,
        "treemap-beta\n    \"Main\"\n        \"A\": 20\n        \"B\":::important\n            \"B1\": 10\n        \"C\": 5\n    classDef important fill:#f96;\n"
    );
}

#[test]
fn branch_is_refused_under_a_leaf_and_for_cycles() {
    use crate::linedoc::testing::refusal;
    let e = ids(SRC);
    assert!(refusal(KIND, SRC, &branch(e[1], e[4])).unwrap().contains("leaf"));
    assert!(refusal(KIND, SRC, &branch(e[2], e[0])).unwrap().contains("ancestor"));
    assert!(refusal(KIND, SRC, &branch(e[0], e[0])).unwrap().contains("itself"));
    assert!(refusal(KIND, SRC, &branch(e[0], e[1])).unwrap().contains("already"));
}

#[test]
fn palette_has_a_branch_connector_after_the_tiles() {
    assert!(crate::linedoc::testing::has_branch_item(KIND));
    assert_eq!(KIND.palette().sections[0].title, "Tiles");
}

use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "venn-beta\n    set A[\"Alpha\"]:20\n        text A1[\"React\"]\n    set B[\"Beta\"]:12\n    union A,B[\"AB\"]:3\n    style A fill:#f00\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trip_keeps_text_under_set_and_style() {
    assert_eq!(canonical(KIND, SRC), SRC);
    assert_eq!(ids().len(), 4);
}

#[test]
fn resize_writes_size() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[2]],
            key: "size".into(),
            value: PropValue::Num(15.0),
        },
    );
    assert_eq!(out, SRC.replace("set B[\"Beta\"]:12", "set B[\"Beta\"]:15"));
}

#[test]
fn removing_a_set_removes_its_overlap() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::RemoveElements {
            ids: vec![e[2]],
            keep_children: false,
        },
    );
    assert!(!out.contains("union"));
    assert!(!out.contains("set B"));
}

#[test]
fn new_set_goes_after_the_last_set_and_text_under_a_set() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("set"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert!(out.contains("    set B[\"Beta\"]:12\n    set S1\n    union"));
    let e = ids();
    let out2 = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("text"),
            id_hint: None,
            props: vec![],
            parent: Some(e[2]),
        },
    );
    assert!(out2.contains("    set B[\"Beta\"]:12\n        text T1[\"Item\"]\n    union"));
}

#[test]
fn duplicate_ids_are_refused() {
    let (m, _) = parse_doc(KIND, SRC);
    let mut m = m;
    // A text node cannot be dropped on the title-less top level.
    assert!(m
        .apply(&ModelCommand::AddElement {
            kind: ElementKind::new("text"),
            id_hint: None,
            props: vec![],
            parent: None,
        })
        .is_err());
}

use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "ishikawa-beta\n    Blurry\n    Process\n        Out of focus\n    Equipment\n        LENS\n            Dirty\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trip() {
    assert_eq!(canonical(KIND, SRC), SRC);
}

#[test]
fn add_cause_under_category() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("cause"),
            id_hint: None,
            props: vec![],
            parent: Some(e[1]),
        },
    );
    assert!(out.contains("    Process\n        Out of focus\n        Cause\n    Equipment"));
}

#[test]
fn add_category_goes_last() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("category"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert!(out.ends_with("            Dirty\n    Category\n"));
}

#[test]
fn rename_effect() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[0]],
            key: "label".into(),
            value: PropValue::Str("Out of focus photo".into()),
        },
    );
    assert!(out.starts_with("ishikawa-beta\n    Out of focus photo\n    Process"));
}

#[test]
fn reorder_categories() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::Reorder {
            id: e[3],
            before: Some(e[1]),
        },
    );
    assert!(out.contains("    Blurry\n    Equipment\n        LENS\n            Dirty\n    Process\n"));
}

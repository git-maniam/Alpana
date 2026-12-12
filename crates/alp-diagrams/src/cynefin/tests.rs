use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "cynefin-beta\n    title T\n    complex\n        \"A\"\n    complicated\n        \"B\"\n    clear\n    complex --> complicated : \"found\"\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trip_and_transition_ends() {
    assert_eq!(canonical(KIND, SRC), SRC);
    let (m, _) = parse_doc(KIND, SRC);
    let t = m.elements().into_iter().find(|e| e.kind.0 == "transition").unwrap();
    assert!(t.ends.is_some());
}

#[test]
fn moving_an_item_to_another_domain() {
    let e = ids();
    // title, complex, A, complicated, B, clear, transition
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::Reparent {
            ids: vec![e[2]],
            parent: Some(e[5]),
        },
    );
    assert_eq!(
        out,
        "cynefin-beta\n    title T\n    complex\n    complicated\n        \"B\"\n    clear\n        \"A\"\n    complex --> complicated : \"found\"\n"
    );
}

#[test]
fn add_item_under_a_domain_and_domain_at_the_right_place() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("item"),
            id_hint: None,
            props: vec![("label".into(), PropValue::Str("C".into()))],
            parent: Some(e[5]),
        },
    );
    assert!(out.contains("    clear\n        \"C\"\n    complex -->"));
    let out2 = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("domain"),
            id_hint: None,
            props: vec![("name".into(), PropValue::Str("chaotic".into()))],
            parent: None,
        },
    );
    assert!(out2.contains("    clear\n    chaotic\n    complex -->"));
}

#[test]
fn removing_a_domain_removes_its_transitions() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::RemoveElements {
            ids: vec![e[3]],
            keep_children: false,
        },
    );
    assert!(!out.contains("-->"));
    assert!(!out.contains("complicated"));
}

#[test]
fn item_needs_a_domain() {
    let (mut m, _) = parse_doc(KIND, SRC);
    assert!(m
        .apply(&ModelCommand::AddElement {
            kind: ElementKind::new("item"),
            id_hint: None,
            props: vec![],
            parent: None,
        })
        .is_err());
}

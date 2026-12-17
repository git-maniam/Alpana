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

fn branch(from: alp_core::ElementId, to: alp_core::ElementId) -> ModelCommand {
    ModelCommand::Connect { from, to, props: vec![] }
}

#[test]
fn branch_connect_moves_a_cause_under_another_category() {
    let e = ids();
    // Elements: Blurry, Process, Out of focus, Equipment, LENS, Dirty. Move "Out of focus".
    let out = edit(KIND, SRC, &branch(e[3], e[2]));
    assert_eq!(
        out,
        "ishikawa-beta\n    Blurry\n    Process\n    Equipment\n        LENS\n            Dirty\n        Out of focus\n"
    );
}

#[test]
fn branch_is_refused_under_the_effect_and_for_categories() {
    use crate::linedoc::testing::refusal;
    let e = ids();
    assert!(refusal(KIND, SRC, &branch(e[0], e[2])).unwrap().contains("effect"));
    assert!(refusal(KIND, SRC, &branch(e[3], e[1])).unwrap().contains("category"));
    assert!(refusal(KIND, SRC, &branch(e[4], e[3])).unwrap().contains("ancestor"));
    assert!(refusal(KIND, SRC, &branch(e[1], e[2])).unwrap().contains("already"));
}

#[test]
fn nothing_may_nest_under_the_effect() {
    let (mut m, _) = parse_doc(KIND, SRC);
    let e: Vec<_> = m.elements().iter().map(|x| x.id).collect();
    let r = m.apply(&ModelCommand::Reparent { ids: vec![e[2]], parent: Some(e[0]) });
    assert!(r.is_err());
}

#[test]
fn palette_has_a_branch_connector_after_the_fishbone() {
    assert!(crate::linedoc::testing::has_branch_item(KIND));
    assert_eq!(KIND.palette().sections[0].title, "Fishbone");
}

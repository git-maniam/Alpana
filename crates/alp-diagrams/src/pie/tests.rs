use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

fn set(id: alp_core::ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id],
        key: key.into(),
        value: v,
    }
}

#[test]
fn parses_and_prints() {
    let src = "pie showData title T\n    \"A\" : 1\n    \"B\" : 2.5\n";
    assert_eq!(canonical(KIND, src), src);
    assert_eq!(parse_doc(KIND, src).0.elements().len(), 2);
}

#[test]
fn accepts_title_line_and_comments() {
    let src = "%% c\npie\n    title Hi\n    %% note\n    \"A\" : 1\n";
    assert_eq!(canonical(KIND, src), "pie\n    title Hi\n    \"A\" : 1\n");
}

#[test]
fn value_edit_changes_only_its_line() {
    let src = "pie\n    title Hi\n    %% keep\n    \"A\" : 1\n    \"B\" :   2\n";
    let (m, _) = parse_doc(KIND, src);
    let id = m.elements()[2].id;
    let out = edit(KIND, src, &set(id, "value", PropValue::Num(7.0)));
    assert_eq!(out, "pie\n    title Hi\n    %% keep\n    \"A\" : 1\n    \"B\" : 7\n");
}

#[test]
fn title_label_edit() {
    let src = "pie\n    title Hi\n    \"A\" : 1\n";
    let (m, _) = parse_doc(KIND, src);
    let id = m.elements()[0].id;
    let out = edit(KIND, src, &set(id, "label", PropValue::Str("Yo".into())));
    assert_eq!(out, "pie\n    title Yo\n    \"A\" : 1\n");
}

#[test]
fn add_slice_after_last_and_without_trailing_newline() {
    let add = ModelCommand::AddElement {
        kind: ElementKind::new("slice"),
        id_hint: None,
        props: vec![],
        parent: None,
    };
    assert_eq!(
        edit(KIND, "pie\n    \"A\" : 1\n", &add),
        "pie\n    \"A\" : 1\n    \"Slice 2\" : 10\n"
    );
    assert_eq!(
        edit(KIND, "pie\n    \"A\" : 1", &add),
        "pie\n    \"A\" : 1\n    \"Slice 2\" : 10"
    );
}

#[test]
fn remove_and_reorder() {
    let src = "pie\n    \"A\" : 1\n    \"B\" : 2\n    \"C\" : 3\n";
    let (m, _) = parse_doc(KIND, src);
    let e = m.elements();
    let rm = ModelCommand::RemoveElements {
        ids: vec![e[1].id],
        keep_children: false,
    };
    assert_eq!(edit(KIND, src, &rm), "pie\n    \"A\" : 1\n    \"C\" : 3\n");
    let mv = ModelCommand::Reorder {
        id: e[2].id,
        before: Some(e[0].id),
    };
    assert_eq!(
        edit(KIND, src, &mv),
        "pie\n    \"C\" : 3\n    \"A\" : 1\n    \"B\" : 2\n"
    );
}

#[test]
fn header_property_edit() {
    let src = "pie\n    \"A\" : 1\n";
    let out = edit(
        KIND,
        src,
        &ModelCommand::SetDiagramProperty {
            key: "showData".into(),
            value: PropValue::Bool(true),
        },
    );
    assert_eq!(out, "pie showData\n    \"A\" : 1\n");
}

#[test]
fn refuses_negative_value_and_second_title() {
    let src = "pie\n    title Hi\n    \"A\" : 1\n";
    let (mut m, _) = parse_doc(KIND, src);
    let id = m.elements()[1].id;
    assert!(m.apply(&set(id, "value", PropValue::Num(-1.0))).is_err());
    let add = ModelCommand::AddElement {
        kind: ElementKind::new("title"),
        id_hint: None,
        props: vec![],
        parent: None,
    };
    assert!(m.apply(&add).is_err());
}

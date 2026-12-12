use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "C4Container\n    title Banking\n    Person(customer, \"Customer\", \"A customer\", $tags=\"v1\")\n    Container_Boundary(c1, \"Internet Banking\") {\n        Container(spa, \"SPA\", \"Angular\", \"The UI\")\n        ContainerDb(db, \"Database\", \"SQL\")\n    }\n    Rel(customer, spa, \"Uses\", \"HTTPS\")\n    UpdateRelStyle(customer, spa, $offsetY=\"-40\")\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trip_keeps_named_arguments_and_nesting() {
    assert_eq!(canonical(KIND, SRC), SRC);
}

#[test]
fn label_edit_changes_one_line_and_keeps_named_args() {
    let e = ids();
    // title, customer, boundary, spa, db, rel
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty { ids: vec![e[1]], key: "label".into(), value: PropValue::Str("Client".into()) },
    );
    assert_eq!(out, SRC.replace("\"Customer\"", "\"Client\""));
}

#[test]
fn add_element_into_boundary_goes_before_the_closing_brace() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("element"),
            id_hint: None,
            props: vec![("func".into(), PropValue::Str("Component".into()))],
            parent: Some(e[2]),
        },
    );
    assert!(out.contains("ContainerDb(db, \"Database\", \"SQL\")\n        Component(e1, \"Component\")\n    }"));
}

#[test]
fn top_level_element_goes_before_the_relationships() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("element"),
            id_hint: None,
            props: vec![("func".into(), PropValue::Str("System_Ext".into()))],
            parent: None,
        },
    );
    assert!(out.contains("    }\n    System_Ext(e1, \"System Ext\")\n    Rel(customer"));
}

#[test]
fn alias_rename_rewrites_relationships_and_styles() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty { ids: vec![e[3]], key: "alias".into(), value: PropValue::Str("web".into()) },
    );
    assert!(out.contains("Container(web, \"SPA\""));
    assert!(out.contains("Rel(customer, web,"));
    assert!(out.contains("UpdateRelStyle(customer, web,"));
}

#[test]
fn removing_an_element_removes_its_relationships_and_styles() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::RemoveElements { ids: vec![e[3]], keep_children: false },
    );
    assert!(!out.contains("Rel("));
    assert!(!out.contains("UpdateRelStyle"));
}

#[test]
fn connect_two_elements() {
    let e = ids();
    let out = edit(KIND, SRC, &ModelCommand::Connect { from: e[3], to: e[4], props: vec![] });
    assert!(out.ends_with("Rel(spa, db, \"Uses\")\n"));
}

#[test]
fn moving_an_element_out_of_a_boundary() {
    let e = ids();
    let out = edit(KIND, SRC, &ModelCommand::Reparent { ids: vec![e[4]], parent: None });
    assert!(out.ends_with("    UpdateRelStyle(customer, spa, $offsetY=\"-40\")\n    ContainerDb(db, \"Database\", \"SQL\")\n"), "{out}");
}

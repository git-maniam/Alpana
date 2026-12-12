use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "sankey\n\nA,B,10\nA,C,5\nB,\"D, E\",10\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn csv_quoting_round_trips() {
    let c = canonical(KIND, SRC);
    assert!(c.contains("B,\"D, E\",10"));
    let q = canonical(KIND, "sankey\nA,\"x \"\"y\"\"\",3\n");
    assert!(q.contains("A,\"x \"\"y\"\"\",3"));
}

#[test]
fn flow_value_edit_one_line_keeps_blank_line() {
    let e = ids();
    // link A,B then its two node parts, link A,C ...
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[0]],
            key: "value".into(),
            value: PropValue::Num(12.5),
        },
    );
    assert_eq!(out, SRC.replace("A,B,10", "A,B,12.5"));
}

#[test]
fn renaming_a_node_renames_every_row() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[1]],
            key: "label".into(),
            value: PropValue::Str("Alpha".into()),
        },
    );
    assert_eq!(out, SRC.replace("A,B,10", "Alpha,B,10").replace("A,C,5", "Alpha,C,5"));
}

#[test]
fn new_flow_and_remove_flow() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("link"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert!(out.ends_with("Source,Target,10\n"));
    let e = ids();
    let out2 = edit(
        KIND,
        SRC,
        &ModelCommand::RemoveElements {
            ids: vec![e[3]],
            keep_children: false,
        },
    );
    assert_eq!(out2, SRC.replace("A,C,5\n", ""));
}

#[test]
fn a_flow_between_a_node_and_itself_is_refused() {
    let (mut m, _) = parse_doc(KIND, SRC);
    let id = m.elements()[0].id;
    assert!(m
        .apply(&ModelCommand::SetProperty {
            ids: vec![id],
            key: "target".into(),
            value: PropValue::Str("A".into()),
        })
        .is_err());
}

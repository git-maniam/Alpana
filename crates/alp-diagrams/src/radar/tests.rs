use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "radar-beta\n    title Grades\n    axis m[\"Math\"], s[\"Science\"], e[\"English\"]\n    curve a[\"Alice\"]{85, 90, 80}\n    curve b[\"Bob\"]{ m: 70, s: 75, e: 85 }\n    max 100\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn parses_both_value_forms() {
    let c = canonical(KIND, SRC);
    assert!(c.contains("curve a[\"Alice\"]{85, 90, 80}"));
    assert!(c.contains("curve b[\"Bob\"]{m: 70, s: 75, e: 85}"));
    // title, axes + 3 axis parts, 2 curves + 6 values, option
    assert_eq!(ids().len(), 1 + 1 + 3 + 2 + 6 + 1);
}

#[test]
fn vertex_edit_changes_only_its_curve_line() {
    let e = ids();
    // Alice's second value: ids are title, axes, 3 axis parts, curve a, then its parts.
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[7]],
            key: "value".into(),
            value: PropValue::Num(95.0),
        },
    );
    assert_eq!(out, SRC.replace("{85, 90, 80}", "{85, 95, 80}"));
}

#[test]
fn rename_axis_label() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[3]],
            key: "label".into(),
            value: PropValue::Str("Science!".into()),
        },
    );
    assert!(out.contains("s[\"Science!\"]"));
}

#[test]
fn new_axis_pads_list_curves() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("axes"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert!(out.contains("axis ax1[\"Axis 4\"]"));
    assert!(out.contains("{85, 90, 80, 0}"));
}

#[test]
fn new_curve_and_option() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("curve"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert!(out.contains("curve c1[\"Series\"]{0, 0, 0}"));
    let out2 = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("option"),
            id_hint: None,
            props: vec![("key".into(), PropValue::Str("ticks".into()))],
            parent: None,
        },
    );
    assert!(out2.ends_with("    max 100\n    ticks 5\n"));
}

use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "xychart-beta\n    title \"Sales\"\n    x-axis [jan, feb, mar]\n    y-axis \"Revenue\" 0 --> 100\n    bar [10, 20, 30]\n    line \"avg\" [5, 15 \"mid\", 25]\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trip_and_elements() {
    assert_eq!(canonical(KIND, SRC), SRC);
    // title, x, y, bar + 3 points, line + 3 points
    assert_eq!(ids().len(), 3 + 1 + 3 + 1 + 3);
}

#[test]
fn editing_one_point_changes_one_line() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[5]],
            key: "value".into(),
            value: PropValue::Num(22.5),
        },
    );
    assert_eq!(out, SRC.replace("bar [10, 20, 30]", "bar [10, 22.5, 30]"));
}

#[test]
fn point_label_is_kept() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[9]],
            key: "value".into(),
            value: PropValue::Num(16.0),
        },
    );
    assert!(out.contains("line \"avg\" [5, 16 \"mid\", 25]"));
}

#[test]
fn add_series_and_remove_point() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("series"),
            id_hint: None,
            props: vec![],
            parent: None,
        },
    );
    assert!(out.ends_with("    bar [2, 4, 6]\n"));
    let out2 = edit(
        KIND,
        SRC,
        &ModelCommand::RemoveElements {
            ids: vec![e[6]],
            keep_children: false,
        },
    );
    assert!(out2.contains("bar [10, 20]"));
}

#[test]
fn add_value_to_series() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("point"),
            id_hint: None,
            props: vec![],
            parent: Some(e[3]),
        },
    );
    assert!(out.contains("bar [10, 20, 30, 30]"));
}

#[test]
fn categories_edit_through_the_axis() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty {
            ids: vec![e[1]],
            key: "categories".into(),
            value: PropValue::Str("Jan 1, Feb, Mar".into()),
        },
    );
    assert!(out.contains("x-axis [\"Jan 1\", Feb, Mar]"));
}

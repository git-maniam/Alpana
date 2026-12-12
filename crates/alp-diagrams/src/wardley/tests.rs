use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

const SRC: &str = "wardley-beta\n    title Tea\n    anchor Business [0.95, 0.63]\n    component Cup of Tea [0.79, 0.61] (buy) %% main\n    component Kettle [0.43, 0.35] label [-50, 10]\n    Business -> Cup of Tea\n    Cup of Tea +> Kettle\n    evolve Kettle 0.62\n    pipeline Kettle {\n        component \"Gas\" [0.25]\n    }\n";

fn ids() -> Vec<alp_core::ElementId> {
    parse_doc(KIND, SRC).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trip_keeps_decorators_comments_and_pipelines() {
    let c = canonical(KIND, SRC);
    assert!(c.contains("component Cup of Tea [0.79, 0.61] (buy)  %% main"));
    assert!(c.contains("component Kettle [0.43, 0.35] label [-50, 10]"));
    assert!(c.contains("pipeline Kettle {\n        component \"Gas\" [0.25]\n        }"));
}

#[test]
fn dragging_writes_coordinates_on_one_line() {
    let e = ids();
    // title, Business, Cup of Tea, Kettle, ...
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::Batch(vec![
            ModelCommand::SetProperty { ids: vec![e[2]], key: "vis".into(), value: PropValue::Num(0.7) },
            ModelCommand::SetProperty { ids: vec![e[2]], key: "evo".into(), value: PropValue::Num(0.66) },
        ]),
    );
    assert_eq!(out, SRC.replace("[0.79, 0.61] (buy) %% main", "[0.7, 0.66] (buy)  %% main"));
}

#[test]
fn rename_updates_links_evolve_and_pipeline() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::SetProperty { ids: vec![e[3]], key: "label".into(), value: PropValue::Str("Boiler".into()) },
    );
    assert!(out.contains("component Boiler [0.43, 0.35]"));
    assert!(out.contains("Cup of Tea +> Boiler"));
    assert!(out.contains("evolve Boiler 0.62"));
    assert!(out.contains("pipeline Boiler {"));
}

#[test]
fn removing_a_component_removes_its_links() {
    let e = ids();
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::RemoveElements { ids: vec![e[3]], keep_children: false },
    );
    assert!(!out.contains("Kettle"), "{out}");
    assert!(out.contains("Business -> Cup of Tea"));
}

#[test]
fn add_component_and_link_by_connect() {
    let out = edit(
        KIND,
        SRC,
        &ModelCommand::AddElement {
            kind: ElementKind::new("component"),
            id_hint: None,
            props: vec![("vis".into(), PropValue::Num(0.2)), ("evo".into(), PropValue::Num(0.3))],
            parent: None,
        },
    );
    assert!(out.contains("component Component [0.2, 0.3]\n    Business ->"));
    let e = ids();
    let linked = edit(KIND, SRC, &ModelCommand::Connect { from: e[1], to: e[3], props: vec![] });
    assert!(linked.ends_with("    }\n    Business -> Kettle\n"));
}

#[test]
fn out_of_range_coordinates_are_refused() {
    let (mut m, _) = parse_doc(KIND, SRC);
    let id = m.elements()[2].id;
    assert!(m
        .apply(&ModelCommand::SetProperty { ids: vec![id], key: "vis".into(), value: PropValue::Num(1.5) })
        .is_err());
}

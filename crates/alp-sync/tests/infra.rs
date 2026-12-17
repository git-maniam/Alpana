//! The infrastructure view of an Architecture diagram (CR-010): its keys are the sidecar's keys.

use alp_core::InfraGraph;
use alp_sync::{DocumentEngine, EngineSettings};
use std::collections::BTreeSet;

const STARTER: &str = include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd");

fn graph(text: &str, preset: Option<&str>) -> Option<InfraGraph> {
    let e = DocumentEngine::from_registry(text, EngineSettings::default());
    e.kind()?.infra_graph(&**e.model()?, preset)
}

#[test]
fn every_key_is_a_layout_key_of_the_engine() {
    let e = DocumentEngine::from_registry(STARTER, EngineSettings::default());
    let g = graph(STARTER, None).expect("an Architecture diagram");
    let layout: BTreeSet<&str> = e.elements().iter().map(|x| x.layout_key.as_str()).collect();
    let ours: BTreeSet<&str> = g
        .nodes
        .iter()
        .map(|n| n.key.as_str())
        .chain(g.edges.iter().map(|e| e.key.as_str()))
        .collect();
    assert_eq!(ours, layout);
    assert!(g
        .nodes
        .iter()
        .filter_map(|n| n.parent.as_deref())
        .all(|p| g.nodes.iter().any(|n| n.key == p && n.group)));
}

#[test]
fn nodes_keep_source_order_and_the_preset_follows_the_icons() {
    let g = graph(STARTER, None).expect("graph");
    assert_eq!(g.cloud.as_deref(), Some("aws"));
    let first: Vec<&str> = g.nodes.iter().take(3).map(|n| n.key.as_str()).collect();
    assert_eq!(first, ["users", "cloud", "dns"]);
    assert_eq!(
        graph(STARTER, Some("gcp")).expect("graph").cloud.as_deref(),
        Some("gcp")
    );
}

#[test]
fn junction_and_group_boundary_edges_are_indirect() {
    let g = graph(
        "architecture-beta\n    group g[G]\n    service a(cloud)[A] in g\n    service b(cloud)[B]\n    junction j\n    a:R -- L:j\n    a{group}:B -- T:b\n    a:L -- R:b\n",
        None,
    )
    .expect("graph");
    let indirect: Vec<bool> = g.edges.iter().map(|e| e.indirect).collect();
    assert_eq!(indirect, [true, true, false]);
    assert_eq!(g.cloud, None, "no vendor icons");
}

#[test]
fn other_diagram_types_have_no_infrastructure_view() {
    assert_eq!(graph("flowchart LR\n    A --> B\n", None), None);
}

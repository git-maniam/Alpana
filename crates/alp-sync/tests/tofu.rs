//! OpenTofu data in the layout block (CR-010, `docs/OPENTOFU.md` §7, cases A2, A13, A17).

use alp_core::{
    EdgeEnd, ElementId, ModelCommand, TofuData, TofuLink, TofuResource, TofuSidecar, TofuValue,
};
use alp_io::layout_block::{self, LayoutBlock};
use alp_render::text::ApproxMeasurer;
use alp_sync::{DocumentEngine, EngineSettings, SourceChange};

const DOC: &str = "architecture-beta\n    service a(cloud)[A]\n    service db(database)[DB]\n    a:R -- L:db\n    a:R -- L:db\n";
const M: ApproxMeasurer = ApproxMeasurer;
const AB0: &str = "a\u{2192}db#0";
const AB1: &str = "a\u{2192}db#1";

fn open(text: &str) -> DocumentEngine {
    DocumentEngine::from_registry(text, EngineSettings::default())
}

fn link(relation: &str) -> TofuLink {
    TofuLink {
        relation: relation.to_owned(),
        source: "a".to_owned(),
        target: "db".to_owned(),
        ..TofuLink::default()
    }
}

fn data() -> TofuData {
    let mut d = TofuData {
        cloud: Some("aws".to_owned()),
        ..TofuData::default()
    };
    let mut db = TofuResource {
        resource_type: "aws_db_instance".to_owned(),
        name: "db".to_owned(),
        ..TofuResource::default()
    };
    db.args.insert(
        "instance_class".to_owned(),
        TofuValue::String {
            value: "db.t3.micro".to_owned(),
        },
    );
    d.resources.insert("db".to_owned(), db);
    d.links.insert(AB0.to_owned(), link("network"));
    d.links.insert(AB1.to_owned(), link("iam"));
    d
}

fn stored(e: &DocumentEngine) -> &TofuData {
    match e.tofu() {
        Some(TofuSidecar::V1(d)) => d,
        other => panic!("expected version 1 data, got {other:?}"),
    }
}

fn edges(e: &DocumentEngine) -> Vec<ElementId> {
    e.elements()
        .iter()
        .filter(|x| x.ends.is_some())
        .map(|x| x.id)
        .collect()
}

/// The decoded layout block of a saved file.
fn block(saved: &str) -> LayoutBlock {
    let raw = layout_block::split_layout_block(saved)
        .1
        .expect("a layout block");
    layout_block::decode_block_text(raw.text).expect("a readable block")
}

#[test]
fn a17_properties_survive_save_reopen_and_leave_the_text_alone() {
    let mut e = open(DOC);
    let body = e.body().to_owned();
    e.set_tofu(data());
    assert_eq!(e.body(), body);
    let saved = e.save_text();
    assert!(saved.starts_with(&body));
    let again = open(&saved);
    assert_eq!(stored(&again), &data());
    assert_eq!(again.save_text(), saved, "an unchanged reopen is stable");
}

#[test]
fn a_document_without_opentofu_data_gets_no_member_and_defaults_are_not_stored() {
    let mut e = open(DOC);
    e.set_tofu(TofuData {
        cloud: Some("aws".to_owned()),
        ..TofuData::default()
    });
    assert!(e.tofu().is_none());
    assert_eq!(e.save_text(), DOC, "viewing defaults leaves the file clean");
    e.set_preset(Some("aws"));
    assert!(block(&e.save_text()).tofu.is_none());
}

#[test]
fn undo_and_redo_restore_the_data() {
    let mut e = open(DOC);
    e.set_tofu(data());
    e.undo();
    assert!(e.tofu().is_none());
    e.redo();
    assert_eq!(stored(&e), &data());
}

#[test]
fn a2_deleting_the_first_parallel_edge_keeps_the_survivors_relation() {
    let mut e = open(DOC);
    e.set_tofu(data());
    let first = edges(&e)[0];
    e.apply_command(
        ModelCommand::RemoveElements {
            ids: vec![first],
            keep_children: false,
        },
        &M,
    )
    .expect("delete the edge");
    let links = &stored(&e).links;
    assert_eq!(links.len(), 1);
    assert_eq!(links[AB0].relation, "iam", "the survivor is re-keyed");
    e.undo();
    assert_eq!(stored(&e), &data());
    e.redo();
    let again = open(&e.save_text());
    assert_eq!(stored(&again).links[AB0].relation, "iam");
}

#[test]
fn a_text_edit_that_makes_parallel_relations_ambiguous_parks_them() {
    let mut e = open(DOC);
    e.set_tofu(data());
    let one_edge = DOC.replacen("    a:R -- L:db\n", "", 1);
    e.replace_source(one_edge, SourceChange::Paste);
    assert!(stored(&e).links.is_empty());
    assert_eq!(stored(&e).unresolved_links.len(), 2);
    e.undo();
    assert_eq!(stored(&e), &data());
}

#[test]
fn connecting_a_third_parallel_edge_moves_no_relation() {
    let mut e = open(DOC);
    e.set_tofu(data());
    let three = format!("{DOC}    a:R -- L:db\n");
    let ends = e.elements().iter().find_map(|x| x.ends).expect("an edge");
    e.apply_command(
        ModelCommand::Connect {
            from: ends.0,
            to: ends.1,
            props: Vec::new(),
        },
        &M,
    )
    .unwrap_or_else(|_| panic!("connect; expected something like {three}"));
    assert_eq!(edges(&e).len(), 3);
    assert_eq!(stored(&e).links, data().links);
    assert!(stored(&e).unresolved_links.is_empty());
}

#[test]
fn reconnecting_one_of_two_parallel_edges_never_swaps_relations() {
    let doc = format!("{DOC}    service c(cloud)[C]\n");
    let mut e = open(&doc);
    e.set_tofu(data());
    let c = e
        .elements()
        .iter()
        .find(|x| x.mermaid_id.as_deref() == Some("c"))
        .expect("c")
        .id;
    let first = edges(&e)[0];
    e.apply_command(
        ModelCommand::Reconnect {
            edge: first,
            end: EdgeEnd::To,
            to: c,
        },
        &M,
    )
    .expect("reconnect");
    // The edge that stayed on a-db was the `iam` one: it keeps that relation or none.
    if let Some(TofuSidecar::V1(d)) = e.tofu() {
        assert!(
            d.links.get(AB0).is_none_or(|l| l.relation == "iam"),
            "{d:?}"
        );
        assert!(d.links.keys().all(|k| !k.ends_with("c#0")), "{d:?}");
    }
}

#[test]
fn renaming_a_node_beyond_recognition_does_not_hand_over_its_resource() {
    let mut e = open(DOC);
    e.set_tofu(data());
    let renamed = DOC
        .replace("service db(database)[DB]", "service cache(database)[Cache]")
        .replace("L:db", "L:cache");
    e.replace_source(renamed, SourceChange::Paste);
    assert!(e.tofu().is_none(), "{:?}", e.tofu());
}

#[test]
fn renaming_only_the_label_or_only_the_id_keeps_the_resource() {
    for renamed in [
        DOC.replace("[DB]", "[Main DB]"),
        DOC.replace("service db(", "service store(")
            .replace("L:db", "L:store"),
    ] {
        let mut e = open(DOC);
        e.set_tofu(data());
        e.replace_source(renamed.clone(), SourceChange::Paste);
        assert_eq!(stored(&e).resources.len(), 1, "{renamed}");
    }
}

#[test]
fn a17_with_layout_storage_off_the_engine_says_the_data_is_not_saved() {
    let settings = EngineSettings {
        store_layout_in_file: false,
        ..EngineSettings::default()
    };
    let mut e = DocumentEngine::from_registry(DOC, settings);
    assert!(!e.tofu_not_persisted());
    e.set_tofu(data());
    assert!(e.tofu_not_persisted());
    assert_eq!(e.save_text(), DOC);
}

#[test]
fn removing_a_node_drops_its_entry_and_relations() {
    let mut e = open(DOC);
    e.set_tofu(data());
    let db = e
        .elements()
        .iter()
        .find(|x| x.mermaid_id.as_deref() == Some("db"))
        .expect("db")
        .id;
    e.apply_command(
        ModelCommand::RemoveElements {
            ids: vec![db],
            keep_children: false,
        },
        &M,
    )
    .expect("delete the node");
    assert!(e.tofu().is_none(), "nothing is left to store");
}

#[test]
fn a13_a_newer_version_is_kept_unchanged_and_read_only() {
    let mut e = open(DOC);
    e.set_preset(Some("aws"));
    let mut b = block(&e.save_text());
    let future: serde_json::Value =
        serde_json::from_str(r#"{"version":2,"zeta":1,"alpha":{"b":2,"a":[1,2]}}"#).unwrap();
    b.tofu = Some(future.clone());
    b.stamp(e.body());
    let saved = layout_block::join(e.body(), &b);

    let mut e = open(&saved);
    assert_eq!(e.tofu(), Some(&TofuSidecar::Opaque(future.clone())));
    e.set_tofu(data());
    assert_eq!(e.tofu(), Some(&TofuSidecar::Opaque(future.clone())));
    e.set_preset(Some("gcp"));
    let kept = block(&e.save_text()).tofu.expect("still there");
    assert_eq!(
        serde_json::to_string(&kept).unwrap(),
        serde_json::to_string(&future).unwrap()
    );
}

#[test]
fn unknown_members_inside_version_1_survive() {
    let v: serde_json::Value = serde_json::from_str(
        r#"{"version":1,"strict":true,"later":{"x":1},"resources":{"a":{"type":"t","name":"a","soon":2}}}"#,
    )
    .unwrap();
    let t = TofuSidecar::from(v);
    let TofuSidecar::V1(_) = &t else {
        panic!("version 1 is understood");
    };
    let back: serde_json::Value = t.into();
    assert_eq!(back["later"]["x"], 1);
    assert_eq!(back["resources"]["a"]["soon"], 2);
}

#[test]
fn data_on_a_diagram_with_nothing_else_to_store_is_still_written() {
    let mut e = open("architecture-beta\n");
    e.set_tofu(TofuData {
        strict: true,
        ..TofuData::default()
    });
    let again = open(&e.save_text());
    assert!(stored(&again).strict);
}

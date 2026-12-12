//! Proposed TDD contract for the managed `.alpdiag` document boundary.
//!
//! INTEGRATION STATUS: this file is deliberately outside the Cargo workspace. The application
//! currently has no `alp_dac_contract` crate or managed-document API, so this test module cannot
//! compile yet. It describes a concrete candidate public contract for E1/P1/F1; it is not a
//! substitute implementation and must be reconciled with an approved ADR before integration.
//!
//! Candidate contract types are named in the imports below. Keep the observable guarantees if
//! names/signatures change. Tests use in-memory fixtures and fault injection; OS crash/power-loss,
//! sandbox, renderer and signed-distribution properties require separate live tests.

use alp_dac_contract::{
    decode_document, encode_document, Asset, AssetId, AssetStore, AtomicDocumentStore,
    Cluster, DocumentEnvelope, DocumentError, Edge, EdgeDirection, EdgeId, GraphLimits,
    GraphNode, LayoutHint, LoadOutcome, NodeId, NodeKind, PropertyValue, SaveFault,
    SchemaVersion, StoreError,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAX_BYTES: usize = 10 * 1024 * 1024;
const MAGIC: &str = "alpana.managed-diagram";

fn digest(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

fn node(id: &str, label: &str) -> GraphNode {
    GraphNode {
        id: NodeId(id.into()),
        kind: NodeKind {
            provider: "generic".into(),
            resource: "service".into(),
        },
        label: label.into(),
        properties: BTreeMap::new(),
        parent: None,
        layout: LayoutHint::at(10.0, 20.0, 160.0, 80.0),
    }
}

fn valid_document() -> DocumentEnvelope {
    let bytes = b"approved synthetic fixture";
    let asset = Asset {
        id: AssetId(digest(bytes)),
        mime: "text/plain".into(),
        license: "fixture-only".into(),
        bytes: bytes.to_vec(),
    };
    DocumentEnvelope::new(
        "test-document-0001",
        SchemaVersion::new(1, 0),
        "diagrams_python_managed",
        "catalog-fixture-1",
        vec![node("node-a", "API"), node("node-b", "Store")],
        vec![],
        vec![Edge {
            id: EdgeId("edge-a".into()),
            from: NodeId("node-a".into()),
            to: NodeId("node-b".into()),
            direction: EdgeDirection::Directed,
            label: Some("writes".into()),
            style: None,
        }],
        AssetStore::from_assets(vec![asset]),
    )
}

fn limits() -> GraphLimits {
    GraphLimits {
        max_document_bytes: MAX_BYTES,
        max_nodes: 2_000,
        max_edges: 5_000,
        max_cluster_depth: 32,
        max_assets_bytes: 16 * 1024 * 1024,
        max_property_bytes: 64 * 1024,
    }
}

#[test]
fn encoded_envelope_has_explicit_magic_schema_engine_and_model() {
    let bytes = encode_document(&valid_document(), &limits()).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(json["magic"], MAGIC);
    assert_eq!(json["schema_version"]["major"], 1);
    assert_eq!(json["engine"], "diagrams_python_managed");
    assert!(json["generator_catalog_version"].is_string());
    assert!(json["model"]["nodes"].is_array());
    assert!(bytes.len() <= MAX_BYTES);
}

#[test]
fn save_reopen_preserves_ids_engine_versions_graph_assets_and_semantics() {
    let original = valid_document();
    let encoded = encode_document(&original, &limits()).unwrap();
    let reopened = match decode_document(&encoded, &limits()).unwrap() {
        LoadOutcome::Editable(doc) => doc,
        other => panic!("valid current-schema file must be editable: {other:?}"),
    };

    assert_eq!(reopened.document_id, original.document_id);
    assert_eq!(reopened.engine, original.engine);
    assert_eq!(reopened.schema_version, original.schema_version);
    assert_eq!(reopened.generator_catalog_version, original.generator_catalog_version);
    assert_eq!(reopened.model.nodes, original.model.nodes);
    assert_eq!(reopened.model.clusters, original.model.clusters);
    assert_eq!(reopened.model.edges, original.model.edges);
    assert_eq!(reopened.assets, original.assets);
}

#[test]
fn valid_empty_document_round_trips_without_renderer_or_selection_state() {
    let empty = DocumentEnvelope::empty(
        "empty-document",
        SchemaVersion::new(1, 0),
        "catalog-fixture-1",
    );
    let reopened = decode_document(&encode_document(&empty, &limits()).unwrap(), &limits())
        .unwrap()
        .into_editable()
        .unwrap();

    assert!(reopened.model.nodes.is_empty());
    assert!(reopened.model.edges.is_empty());
    assert!(reopened.model.clusters.is_empty());
    assert_eq!(reopened.document_id, "empty-document");
}

#[test]
fn future_major_schema_is_read_only_and_retains_original_bytes_exactly() {
    let mut json: serde_json::Value =
        serde_json::from_slice(&encode_document(&valid_document(), &limits()).unwrap()).unwrap();
    json["schema_version"]["major"] = 99.into();
    json["future_required_field"] = serde_json::json!({"must": "survive"});
    let raw = serde_json::to_vec(&json).unwrap();

    let outcome = decode_document(&raw, &limits()).unwrap();
    let preserved = match outcome {
        LoadOutcome::ReadOnly(doc) => doc,
        other => panic!("future major schema must open read-only: {other:?}"),
    };
    assert_eq!(preserved.original_bytes(), raw.as_slice());
    assert!(matches!(preserved.begin_edit(), Err(DocumentError::ReadOnlyVersion { .. })));
    assert!(matches!(preserved.encode(), Err(DocumentError::ReadOnlyVersion { .. })));
}

#[test]
fn wrong_magic_and_unknown_engine_are_rejected_without_guessing_format() {
    for (field, value) in [("magic", "not-alpana"), ("engine", "unknown-engine")] {
        let mut json: serde_json::Value =
            serde_json::from_slice(&encode_document(&valid_document(), &limits()).unwrap()).unwrap();
        json[field] = value.into();
        let raw = serde_json::to_vec(&json).unwrap();
        assert!(matches!(
            decode_document(&raw, &limits()),
            Err(DocumentError::InvalidMagic | DocumentError::UnknownEngine(_))
        ));
    }
}

#[test]
fn input_size_boundary_accepts_exact_limit_and_rejects_one_byte_over() {
    let mut exact_limits = limits();
    exact_limits.max_document_bytes = MAX_BYTES;
    let valid = encode_document(&valid_document(), &exact_limits).unwrap();
    let exact = vec![b' '; MAX_BYTES - valid.len()]
        .into_iter()
        .chain(valid)
        .collect::<Vec<_>>();
    assert_eq!(exact.len(), MAX_BYTES);
    assert!(decode_document(&exact, &exact_limits).is_ok());

    let oversized = vec![b' '; MAX_BYTES + 1];
    assert!(matches!(
        decode_document(&oversized, &exact_limits),
        Err(DocumentError::TooLarge { limit: MAX_BYTES, .. })
    ));
}

#[test]
fn malformed_utf8_and_json_are_diagnostics_and_never_reach_a_generator() {
    for raw in [&[0xff, 0xfe, 0x00][..], b"{ truncated".as_slice(), b"null".as_slice()] {
        assert!(matches!(
            decode_document(raw, &limits()),
            Err(DocumentError::InvalidUtf8 | DocumentError::InvalidJson(_))
        ));
    }
}

#[test]
fn duplicate_ids_missing_endpoints_and_invalid_parent_refs_fail_validation() {
    let mut duplicate = valid_document();
    duplicate.model.nodes.push(node("node-a", "duplicate"));
    assert!(matches!(
        encode_document(&duplicate, &limits()),
        Err(DocumentError::DuplicateId(_))
    ));

    let mut dangling = valid_document();
    dangling.model.edges[0].to = NodeId("missing-node".into());
    assert!(matches!(
        encode_document(&dangling, &limits()),
        Err(DocumentError::MissingEndpoint(_))
    ));

    let mut missing_parent = valid_document();
    missing_parent.model.nodes[0].parent = Some("missing-cluster".into());
    assert!(matches!(
        encode_document(&missing_parent, &limits()),
        Err(DocumentError::MissingParent(_))
    ));
}

#[test]
fn cluster_cycles_and_depth_above_limit_are_rejected() {
    let mut cyclic = valid_document();
    cyclic.model.clusters = vec![
        Cluster::new("cluster-a", "A", Some("cluster-b".into())),
        Cluster::new("cluster-b", "B", Some("cluster-a".into())),
    ];
    assert!(matches!(
        encode_document(&cyclic, &limits()),
        Err(DocumentError::ClusterCycle(_))
    ));

    let mut deep = valid_document();
    deep.model.clusters = (0..=32)
        .map(|index| {
            Cluster::new(
                format!("cluster-{index}"),
                "nested",
                (index > 0).then(|| format!("cluster-{}", index - 1)),
            )
        })
        .collect();
    assert!(matches!(
        encode_document(&deep, &limits()),
        Err(DocumentError::ClusterDepthExceeded { limit: 32, .. })
    ));
}

#[test]
fn node_edge_and_asset_count_boundaries_are_enforced_on_read_and_write() {
    let mut count_limits = limits();
    count_limits.max_nodes = 1;
    let doc = valid_document();
    assert!(matches!(
        encode_document(&doc, &count_limits),
        Err(DocumentError::NodeLimitExceeded { limit: 1, .. })
    ));

    let mut edge_limits = limits();
    edge_limits.max_edges = 0;
    assert!(matches!(
        encode_document(&doc, &edge_limits),
        Err(DocumentError::EdgeLimitExceeded { limit: 0, .. })
    ));

    let bytes = encode_document(&doc, &limits()).unwrap();
    assert!(matches!(
        decode_document(&bytes, &count_limits),
        Err(DocumentError::NodeLimitExceeded { limit: 1, .. })
    ));
}

#[test]
fn non_finite_or_negative_geometry_and_oversized_properties_are_rejected() {
    let mut non_finite = valid_document();
    non_finite.model.nodes[0].layout.width = f64::NAN;
    assert!(matches!(
        encode_document(&non_finite, &limits()),
        Err(DocumentError::InvalidGeometry(_))
    ));

    let mut negative = valid_document();
    negative.model.nodes[0].layout.height = -1.0;
    assert!(matches!(
        encode_document(&negative, &limits()),
        Err(DocumentError::InvalidGeometry(_))
    ));

    let mut oversized_property = valid_document();
    oversized_property.model.nodes[0].properties.insert(
        "metadata".into(),
        PropertyValue::String("x".repeat(limits().max_property_bytes + 1)),
    );
    assert!(matches!(
        encode_document(&oversized_property, &limits()),
        Err(DocumentError::PropertyLimitExceeded { .. })
    ));
}

#[test]
fn asset_hash_mime_license_and_aggregate_size_are_validated() {
    let mut wrong_hash = valid_document();
    wrong_hash.assets.assets[0].id = AssetId("sha256:00".into());
    assert!(matches!(
        encode_document(&wrong_hash, &limits()),
        Err(DocumentError::AssetHashMismatch(_))
    ));

    let mut missing_license = valid_document();
    missing_license.assets.assets[0].license.clear();
    assert!(matches!(
        encode_document(&missing_license, &limits()),
        Err(DocumentError::MissingAssetLicense(_))
    ));

    let mut aggregate_limit = limits();
    aggregate_limit.max_assets_bytes = 4;
    assert!(matches!(
        encode_document(&valid_document(), &aggregate_limit),
        Err(DocumentError::AssetLimitExceeded { limit: 4, .. })
    ));
}

#[test]
fn deterministic_encoding_is_stable_for_identical_canonical_documents() {
    let first = encode_document(&valid_document(), &limits()).unwrap();
    let second = encode_document(&valid_document(), &limits()).unwrap();
    assert_eq!(first, second);
}

#[test]
fn atomic_store_failure_at_each_stage_preserves_old_document_and_cleans_temp_files() {
    let store = AtomicDocumentStore::in_memory_with_faults();
    let path = "diagram.alpdiag";
    let old = encode_document(&valid_document(), &limits()).unwrap();
    store.write(path, &old).unwrap();

    for fault in [
        SaveFault::BeforeTemporaryWrite,
        SaveFault::DuringTemporaryWrite,
        SaveFault::AfterFlush,
        SaveFault::BeforeReplace,
    ] {
        store.inject_once(fault);
        assert!(matches!(store.save(path, &valid_document(), &limits()), Err(StoreError::Injected(_))));
        assert_eq!(store.read(path).unwrap(), old);
        assert_eq!(store.temporary_file_count(path), 0);
    }

    store.save(path, &valid_document(), &limits()).unwrap();
    let saved = store.read(path).unwrap();
    assert_eq!(decode_document(&saved, &limits()).unwrap().into_editable().unwrap(), valid_document());
}

#[test]
fn save_detects_external_revision_change_without_overwriting_it() {
    let store = AtomicDocumentStore::in_memory_with_faults();
    let path = "diagram.alpdiag";
    let original = encode_document(&valid_document(), &limits()).unwrap();
    store.write(path, &original).unwrap();
    let expected_hash = digest(&original);
    let external = b"external writer content".to_vec();
    store.external_replace(path, external.clone()).unwrap();

    assert!(matches!(
        store.save_if_unchanged(path, &valid_document(), &limits(), &expected_hash),
        Err(StoreError::DiskConflict { .. })
    ));
    assert_eq!(store.read(path).unwrap(), external);
}

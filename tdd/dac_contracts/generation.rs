//! Proposed TDD contracts for managed Python generation.
//!
//! CONTRACT ONLY: this file is intentionally outside the Cargo workspace because
//! alp_dac_contract and the APIs below do not exist. Move/adapt these behavioral cases into
//! the implementation when the interfaces are approved. These tests do not prove OS isolation.
//!
//! Assumptions from ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md §§9, 16, 17:
//! generation is a pure transformation of a validated ordered graph and immutable catalog;
//! only allowlisted resources and typed properties are emitted; labels are encoded as Python
//! literals; bounds are enforced before generation; cache keys cover every rendering input;
//! asynchronous preview results carry document/revision/job provenance.

use alp_dac_contract::generation::{
    generate_python, validate_graph, AcceptResult, ArchitectureGraphV1, AssetRef, CacheKey,
    Catalog, CatalogEntry, Edge, EdgeId, GenerationError, GenerationLimits, Generator,
    GraphNode, NodeId, NodeKind, PreviewArtifact, PreviewCoordinator, PreviewRequest,
    PreviewResult, Provider, ResourceKey, Revision, Style, Value,
};
use std::collections::BTreeMap;

fn catalog() -> Catalog {
    Catalog::new("catalog-test-7", vec![CatalogEntry {
        provider: Provider::Aws,
        resource: ResourceKey::new("ec2"),
        python_module: "diagrams.aws.compute".into(),
        python_class: "EC2".into(),
        asset: AssetRef {
            sha256: "a".repeat(64),
            mime: "image/svg+xml".into(),
            license_id: "approved-fixture-license".into(),
        },
        allowed_properties: BTreeMap::from([("label".into(), Value::String)]),
    }]).expect("fixture catalog is valid")
}

fn node(id: u128, label: &str) -> GraphNode {
    GraphNode {
        id: NodeId::from_u128(id),
        kind: NodeKind::Resource { provider: Provider::Aws, key: ResourceKey::new("ec2") },
        label: label.into(),
        properties: BTreeMap::new(),
        cluster: None,
        geometry: None,
    }
}

fn graph(nodes: Vec<GraphNode>, edges: Vec<Edge>) -> ArchitectureGraphV1 {
    ArchitectureGraphV1 {
        document_id: "test-document".into(),
        revision: Revision(1),
        nodes,
        clusters: vec![],
        edges,
        assets: vec![],
        extensions: BTreeMap::new(),
    }
}

fn limits() -> GenerationLimits {
    GenerationLimits {
        max_input_bytes: 10 * 1024 * 1024,
        max_nodes: 2_000,
        max_edges: 5_000,
        max_cluster_depth: 32,
        max_assets_bytes: 16 * 1024 * 1024,
        max_generated_bytes: 2 * 1024 * 1024,
    }
}

#[test]
fn same_canonical_model_and_versions_generate_identical_source_and_digest() {
    let generator = Generator::new("generator-test-3");
    let input = graph(vec![node(1, "web"), node(2, "database")], vec![]);
    let first = generate_python(&generator, &input, &catalog(), &limits()).unwrap();
    let second = generate_python(&generator, &input, &catalog(), &limits()).unwrap();

    assert_eq!(first.source, second.source);
    assert_eq!(first.model_digest, second.model_digest);
    assert_eq!(first.generator_digest, second.generator_digest);
    assert!(!first.source.is_empty());
}

#[test]
fn generated_code_uses_only_catalogued_imports_and_classes() {
    let result = generate_python(
        &Generator::new("generator-test-3"),
        &graph(vec![node(1, "web")], vec![]),
        &catalog(),
        &limits(),
    ).unwrap();

    assert!(result.source.contains("from diagrams.aws.compute import EC2"));
    assert!(result.source.contains("EC2("));
    for forbidden in ["import os", "import subprocess", "__import__", "eval(", "exec("] {
        assert!(!result.source.contains(forbidden), "unexpected generated code: {forbidden}");
    }
}

#[test]
fn hostile_label_is_data_encoded_as_a_literal() {
    let hostile = "x')\nimport os\nos.system('echo injected') #\\\"";
    let result = generate_python(
        &Generator::new("generator-test-3"),
        &graph(vec![node(1, hostile)], vec![]),
        &catalog(),
        &limits(),
    ).unwrap();

    assert!(result.source.contains("echo injected"));
    assert!(!result.source.contains("\nimport os\n"));
    assert!(!result.source.contains("os.system("));
    assert!(!result.source.contains("__import__"));
    assert!(result.source.contains("\\n"), "newline must be escaped in the literal");
    assert!(result.source.contains("\\\""), "quote must be escaped in the literal");
}

#[test]
fn unmapped_resource_fails_closed_without_fallback_class() {
    let mut unknown = node(1, "unknown");
    unknown.kind = NodeKind::Resource {
        provider: Provider::Aws,
        key: ResourceKey::new("not-in-catalog"),
    };
    assert!(matches!(
        generate_python(&Generator::new("generator-test-3"), &graph(vec![unknown], vec![]), &catalog(), &limits()),
        Err(GenerationError::UnmappedResource { .. })
    ));
}

#[test]
fn unapproved_properties_cannot_inject_imports_paths_or_dot_attributes() {
    let mut resource = node(1, "web");
    resource.properties.insert("label".into(), Value::String("safe\nfrom pathlib import Path".into()));
    resource.properties.insert("URL".into(), Value::String("file:///synthetic/private".into()));
    resource.properties.insert("graph_attr".into(), Value::String("image=\\"/tmp/payload\\"".into()));

    assert!(matches!(
        generate_python(&Generator::new("generator-test-3"), &graph(vec![resource], vec![]), &catalog(), &limits()),
        Err(GenerationError::UnsupportedProperty { .. })
    ));
}

#[test]
fn output_over_limit_is_rejected_without_truncation() {
    let mut bounded = limits();
    bounded.max_generated_bytes = 32;
    assert!(matches!(
        generate_python(&Generator::new("generator-test-3"), &graph(vec![node(1, &"L".repeat(256))], vec![]), &catalog(), &bounded),
        Err(GenerationError::OutputTooLarge { .. })
    ));
}

#[test]
fn graph_boundary_is_accepted_and_one_node_over_is_rejected() {
    let mut at_limit = graph((0..2_000).map(|id| node(id, "n")).collect(), vec![]);
    validate_graph(&at_limit, &catalog(), &limits()).unwrap();
    at_limit.nodes.push(node(2_000, "over"));
    assert!(matches!(
        validate_graph(&at_limit, &catalog(), &limits()),
        Err(GenerationError::NodeLimitExceeded { limit: 2_000, .. })
    ));
}

#[test]
fn duplicate_ids_and_missing_edge_endpoints_are_rejected() {
    assert!(matches!(
        validate_graph(&graph(vec![node(1, "a"), node(1, "b")], vec![]), &catalog(), &limits()),
        Err(GenerationError::DuplicateNodeId(_))
    ));
    let dangling = graph(vec![node(1, "a")], vec![Edge {
        id: EdgeId::from_u128(9),
        source: NodeId::from_u128(1),
        target: NodeId::from_u128(99),
        label: Some("edge".into()),
        style: Style::default(),
    }]);
    assert!(matches!(
        validate_graph(&dangling, &catalog(), &limits()),
        Err(GenerationError::MissingEndpoint(_))
    ));
}

#[test]
fn each_render_relevant_cache_input_invalidates_cache_identity() {
    let base = CacheKey::new(
        "model", "generator", "catalog", "runtime", "graphviz",
        "font-set", "assets", "render-settings", "platform",
    );
    let variants = [
        base.with_model_hash("model-2"),
        base.with_generator_hash("generator-2"),
        base.with_catalog_hash("catalog-2"),
        base.with_runtime_hash("runtime-2"),
        base.with_graphviz_hash("graphviz-2"),
        base.with_font_set_hash("fonts-2"),
        base.with_asset_set_hash("assets-2"),
        base.with_render_settings_hash("settings-2"),
        base.with_platform_hash("platform-2"),
    ];
    for variant in variants {
        assert_ne!(base, variant, "every rendered input must participate in cache identity");
    }
}

#[test]
fn stale_and_wrong_document_preview_results_are_discarded() {
    let mut coordinator = PreviewCoordinator::default();
    let old = PreviewRequest::new("doc-a", Revision(4), "job-1", "generator-3", "runtime-8");
    let current = PreviewRequest::new("doc-a", Revision(5), "job-2", "generator-3", "runtime-8");
    coordinator.mark_current(&current);
    let stale = PreviewResult::success(&old, PreviewArtifact::png(vec![0x89, b'P', b'N', b'G']));
    assert_eq!(coordinator.accept(stale), AcceptResult::DiscardStale);

    let other_document = PreviewRequest::new("doc-b", Revision(5), "job-2", "generator-3", "runtime-8");
    let wrong = PreviewResult::success(&other_document, PreviewArtifact::png(vec![0x89, b'P', b'N', b'G']));
    assert_eq!(coordinator.accept(wrong), AcceptResult::DiscardWrongDocument);
}

#[test]
fn renderer_failure_preserves_previous_preview_and_has_no_execution_fallback() {
    let mut coordinator = PreviewCoordinator::default();
    let request = PreviewRequest::new("doc-a", Revision(1), "job-1", "generator-3", "runtime-8");
    coordinator.mark_current(&request);
    let previous = PreviewArtifact::png(vec![0x89, b'P', b'N', b'G']);
    coordinator.set_last_good("doc-a", previous.clone());
    coordinator.accept(PreviewResult::failure(&request, GenerationError::RendererUnavailable));

    assert_eq!(coordinator.last_good("doc-a"), Some(&previous));
    assert!(!coordinator.has_pending_fallback("doc-a"));
}

#[test]
fn asset_must_match_approved_hash_and_license_metadata() {
    let mut document = graph(vec![node(1, "web")], vec![]);
    document.assets.push(AssetRef {
        sha256: "b".repeat(64),
        mime: "image/svg+xml".into(),
        license_id: "approved-fixture-license".into(),
    });
    assert!(matches!(
        validate_graph(&document, &catalog(), &limits()),
        Err(GenerationError::AssetNotApproved { .. })
    ));
}

//! Proposed contract tests for design-spec requirements C1-C4.
//!
//! Integration status: this file is deliberately outside every Cargo workspace target. The
//! `alp_dac_contract` crate and APIs below do not exist yet, so these tests are a concrete target
//! for the future conversion/mapping implementation, not executable or passing tests today.
//! Once the ADR defines those APIs, move/adapt these cases into the owning integration test crate
//! without dropping their observable assertions. No test here exercises Python or a sandbox.
//!
//! Minimum proposed test surface:
//! - versioned mapping catalog and table-queryable mapping records;
//! - immutable capability/conversion planning with typed diagnostics and source byte spans;
//! - a document host with complete observable snapshots and one atomic commit boundary;
//! - deterministic failure injection at planning/commit stages for transaction tests.

use alp_dac_contract::{
    Capability, CapabilityContext, CapabilityQuery, ConversionError, ConversionPlanner,
    ConversionRequest, ConversionStage, DiagnosticCode, DocumentHost, DocumentSnapshot,
    EngineId, ElementId, GraphFixture, MappingCatalog, MappingKey, MappingOutcome,
    PendingOperation, SourceFixture, Span, UserDecision,
};

fn catalog() -> MappingCatalog {
    // Expected to be replaced by the approved, versioned and licensed catalog fixture. Each
    // record carries the supported properties and endpoint semantics; a generic wildcard mapping
    // would make the negative cases meaningless.
    MappingCatalog::fixture("dac-test-catalog-v1")
}

fn request(source: SourceFixture, target: EngineId) -> ConversionRequest {
    ConversionRequest {
        source,
        target,
        pending_operation: None,
        decision: UserDecision::NotRequested,
    }
}

fn full_snapshot(host: &DocumentHost) -> DocumentSnapshot {
    // Contract: snapshot equality includes active engine, raw source and opaque tail, normalized
    // graph/geometry, selection, dirty flag, document/source/layout revisions, undo/redo stacks,
    // active tab identity, and persisted bytes/hash. Exclude timestamps and other nondeterminism.
    host.snapshot_for_test()
}

#[test]
fn every_approved_mapping_accepts_its_declared_properties_and_endpoint_semantics() {
    let catalog = catalog();
    assert!(!catalog.mappings().is_empty(), "fixture must contain approved mappings");

    for mapping in catalog.mappings() {
        let candidate = GraphFixture::for_mapping(mapping);
        let result = catalog.validate_element(&candidate);
        assert_eq!(
            result,
            MappingOutcome::Supported,
            "approved mapping {:?} rejected its declared fixture",
            mapping.key()
        );
        assert!(catalog.catalog_version() == "dac-test-catalog-v1");
    }
}

#[test]
fn every_approved_mapping_rejects_each_undeclared_property_and_endpoint() {
    let catalog = catalog();
    for mapping in catalog.mappings() {
        for invalid in GraphFixture::invalid_property_and_endpoint_variants(mapping) {
            let outcome = catalog.validate_element(&invalid);
            assert!(
                matches!(outcome, MappingOutcome::Unsupported { .. }),
                "mapping {:?} accepted undeclared property/endpoint variant {:?}",
                mapping.key(),
                invalid
            );
        }
    }
}

#[test]
fn unknown_class_vendor_icon_version_and_unlicensed_asset_fail_closed() {
    let catalog = catalog();
    let cases = [
        GraphFixture::unknown_class("acme.random.Widget"),
        GraphFixture::unknown_vendor_icon("unknown-vendor", "unreviewed-resource"),
        GraphFixture::mapping_version("future-catalog-v999"),
        GraphFixture::asset_without_approved_license("asset-test-digest"),
    ];

    for candidate in cases {
        assert!(
            matches!(catalog.validate_graph(&candidate), Err(ConversionError::MappingUnverified { .. } | ConversionError::UnsafeAsset { .. } | ConversionError::UnsupportedVersion { .. })),
            "unverified input must be rejected with a typed error: {:?}",
            candidate
        );
    }
}

#[test]
fn invalid_cluster_hierarchy_and_unsupported_ports_are_not_silently_flattened() {
    let catalog = catalog();
    for graph in [
        GraphFixture::cluster_cycle(),
        GraphFixture::missing_cluster_parent(),
        GraphFixture::excessive_cluster_depth(catalog.limits().max_cluster_depth + 1),
        GraphFixture::unsupported_named_port("left:custom"),
    ] {
        assert!(
            matches!(catalog.validate_graph(&graph), Err(ConversionError::InvalidGraph { .. } | ConversionError::UnsupportedOperation { .. })),
            "invalid hierarchy/port should fail closed: {:?}",
            graph
        );
    }
}

#[test]
fn capability_query_distinguishes_allowed_switchable_and_unsupported_targets() {
    let planner = ConversionPlanner::new(catalog());
    let context = CapabilityContext::fixture();

    let compatible = planner.capabilities(&context, &PendingOperation::Move(ElementId(1)));
    assert_eq!(compatible, CapabilityQuery::Allowed);

    let switchable = planner.capabilities(
        &context,
        &PendingOperation::AddApprovedArchitectureNode { key: MappingKey::fixture("aws.ec2") },
    );
    assert!(matches!(switchable, CapabilityQuery::NeedsConversion(report) if report.can_convert()));

    let unsupported = planner.capabilities(
        &context,
        &PendingOperation::AddUnsupportedShape("custom-executable-widget".into()),
    );
    assert!(matches!(unsupported, CapabilityQuery::Unsupported(_)));
    assert!(!unsupported.should_offer_engine_switch());
}

#[test]
fn compatible_operation_commits_once_without_switch_or_unrelated_state_changes() {
    let mut host = DocumentHost::fixture_mermaid(SourceFixture::architecture_example());
    let before = full_snapshot(&host);
    let plan = ConversionPlanner::new(catalog())
        .plan(request(
            SourceFixture::architecture_example(),
            EngineId::DiagramsPythonManaged,
        ).with_pending(PendingOperation::Move(ElementId(1))))
        .expect("compatible operation plan");

    host.apply_compatible_operation(plan).unwrap();
    let after = full_snapshot(&host);
    assert_eq!(after.history.undo_depth(), before.history.undo_depth() + 1);
    assert_eq!(after.document_revision, before.document_revision + 1);
    assert_eq!(after.active_engine, before.active_engine);
    assert_eq!(after.selection, before.selection);
    assert_eq!(after.persisted_bytes, before.persisted_bytes);
}

#[test]
fn target_unsupported_operation_does_not_produce_a_switch_plan() {
    let planner = ConversionPlanner::new(catalog());
    let result = planner.plan(request(
        SourceFixture::architecture_example(),
        EngineId::DiagramsPythonManaged,
    ).with_pending(PendingOperation::AddUnsupportedShape("custom widget".into())));

    assert!(matches!(result, Err(ConversionError::UnsupportedOperation { .. })));
    assert!(!planner.last_report().is_some_and(|report| report.offers_switch()));
}

#[test]
fn declined_cancelled_or_escaped_conversion_preserves_complete_document_snapshot() {
    for decision in [UserDecision::Reject, UserDecision::Cancel, UserDecision::Escape] {
        let mut host = DocumentHost::fixture_mermaid(SourceFixture::architecture_example());
        let before = full_snapshot(&host);
        let planner = ConversionPlanner::new(catalog());
        let plan = planner
            .plan(request(
                SourceFixture::architecture_example(),
                EngineId::DiagramsPythonManaged,
            ).with_pending(PendingOperation::AddApprovedArchitectureNode {
                key: MappingKey::fixture("aws.ec2"),
            }))
            .expect("supported target should produce a preview plan");

        assert!(matches!(host.accept_plan(plan, decision), Err(ConversionError::UserDeclined)));
        assert_eq!(full_snapshot(&host), before, "decision {:?} mutated state", decision);
    }
}

#[test]
fn accepted_conversion_and_pending_gesture_are_one_undoable_transaction() {
    let mut host = DocumentHost::fixture_mermaid(SourceFixture::architecture_with_opaque_tail());
    let before = full_snapshot(&host);
    let plan = ConversionPlanner::new(catalog())
        .plan(request(
            SourceFixture::architecture_with_opaque_tail(),
            EngineId::DiagramsPythonManaged,
        ).with_pending(PendingOperation::AddApprovedArchitectureNode {
            key: MappingKey::fixture("aws.ec2"),
        }))
        .expect("conversion should be supported by fixture catalog");

    host.accept_plan(plan, UserDecision::AcceptLosses).unwrap();
    let converted = full_snapshot(&host);
    assert_eq!(converted.active_engine, EngineId::DiagramsPythonManaged);
    assert_eq!(converted.history.undo_depth(), before.history.undo_depth() + 1);
    assert_eq!(converted.graph.node_count(), before.graph.node_count() + 1);
    assert!(converted.original_source_snapshot.is_some());
    assert_eq!(converted.opaque_source_tail, before.opaque_source_tail);

    assert!(host.undo());
    assert_eq!(full_snapshot(&host), before);
    assert!(host.redo());
    assert_eq!(full_snapshot(&host), converted);
}

#[test]
fn each_conversion_failure_stage_rolls_back_full_state_and_keeps_previous_disk_bytes() {
    for stage in [
        ConversionStage::Parse,
        ConversionStage::Map,
        ConversionStage::Validate,
        ConversionStage::Generate,
        ConversionStage::Render,
        ConversionStage::Persist,
    ] {
        let mut host = DocumentHost::fixture_mermaid(SourceFixture::architecture_with_opaque_tail());
        let before = full_snapshot(&host);
        let plan = ConversionPlanner::new(catalog())
            .plan(request(
                SourceFixture::architecture_with_opaque_tail(),
                EngineId::DiagramsPythonManaged,
            ).with_pending(PendingOperation::AddApprovedArchitectureNode {
                key: MappingKey::fixture("aws.ec2"),
            }))
            .expect("valid fixture plan");
        host.fail_at(stage);

        assert!(host.accept_plan(plan, UserDecision::AcceptLosses).is_err());
        assert_eq!(full_snapshot(&host), before, "partial commit at {:?}", stage);
    }
}

#[test]
fn revision_race_rejects_stale_plan_without_overwriting_newer_edits() {
    let mut host = DocumentHost::fixture_mermaid(SourceFixture::architecture_example());
    let plan = ConversionPlanner::new(catalog())
        .plan(request(
            SourceFixture::architecture_example(),
            EngineId::DiagramsPythonManaged,
        ).with_pending(PendingOperation::AddApprovedArchitectureNode {
            key: MappingKey::fixture("aws.ec2"),
        }))
        .unwrap();
    host.apply_mermaid_edit(SourceFixture::append_comment("newer user edit"));
    let newest = full_snapshot(&host);

    assert!(matches!(
        host.accept_plan(plan, UserDecision::AcceptLosses),
        Err(ConversionError::StaleRevision { .. })
    ));
    assert_eq!(full_snapshot(&host), newest);
}

#[test]
fn loss_report_has_stable_categories_and_exact_source_byte_spans() {
    let source = SourceFixture::with_text(concat!(
        "flowchart TD\n",
        "  %% comment retained in original snapshot\n",
        "  A[Accessible label] -->|unusual \"quote\" label| B\n",
        "  click A \"https://example.invalid\" \"open\"\n",
    ));
    let planner = ConversionPlanner::new(catalog());
    let report = planner
        .plan(request(source.clone(), EngineId::DiagramsPythonManaged))
        .expect("fixture has a reportable conversion plan")
        .loss_report();

    for (code, excerpt) in [
        (DiagnosticCode::CommentNotRepresented, "%% comment retained"),
        (DiagnosticCode::AccessibilityNotRepresented, "Accessible label"),
        (DiagnosticCode::UnsupportedDirective, "click A"),
    ] {
        let item = report.items().iter().find(|item| item.code == code)
            .unwrap_or_else(|| panic!("missing loss category {:?}: {:?}", code, report.items()));
        let span: Span = item.source_span.expect("loss must point to source bytes");
        assert!(span.start < span.end);
        assert_eq!(&source.as_bytes()[span.start..span.end], item.source_excerpt.as_bytes());
        assert!(item.source_excerpt.contains(excerpt));
    }
}

#[test]
fn semantic_loss_blocks_conversion_and_original_bytes_are_recoverable() {
    let source = SourceFixture::with_text("flowchart TD\n A -->|meaningful state transition| B\n");
    let before_bytes = source.as_bytes().to_vec();
    let result = ConversionPlanner::new(catalog()).plan(request(
        source.clone(),
        EngineId::DiagramsPythonManaged,
    ));

    assert!(matches!(result, Err(ConversionError::SemanticLossBlocks { .. })));
    assert_eq!(source.as_bytes(), before_bytes);
}

#[test]
fn reverse_conversion_is_unavailable_for_managed_engine_in_mvp() {
    let planner = ConversionPlanner::new(catalog());
    let result = planner.plan(request(
        SourceFixture::managed_architecture_graph(),
        EngineId::Mermaid,
    ));

    assert!(matches!(result, Err(ConversionError::UnsupportedOperation { .. })));
}

// Compile-time contract note: `MappingKey` rows in the approved catalog should be exhaustive,
// versioned and tied to asset provenance. This test becomes meaningful only after fixture catalog
// contents are reviewed; the fixture constructor must fail if an empty/default catalog is used.
#[test]
fn catalog_fixture_contains_distinct_versions_and_reviewed_provider_assets() {
    let catalog = catalog();
    assert!(!catalog.catalog_version().is_empty());
    assert!(catalog.mappings().iter().any(|m| m.key().provider() == "generic"));
    for mapping in catalog.mappings().iter().filter(|m| m.has_icon_asset()) {
        assert!(mapping.asset_digest().is_some());
        assert!(mapping.license_provenance().is_some());
        assert!(mapping.asset_reviewed());
    }
}

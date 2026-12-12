//! PROPOSED TDD CONTRACT — not compiled or executed: `alp_dac_contract` and its API do not exist.
//! Integrate with the actual document host and UI harness after the managed-engine ADR is approved.
//! Requirement IDs: R1, E1, C2, U1. Synthetic harness methods below describe user-visible behavior.

use alp_dac_contract::testing::{EditorHarness, Engine, Gesture, SaveFault};

#[test]
fn new_managed_graph_survives_save_close_and_reopen_without_renderer() {
    let mut app = EditorHarness::new_without_renderer();
    let tab = app.new_managed_architecture();
    let a = app.add_node(tab, "generic.service", "API");
    let b = app.add_node(tab, "generic.database", "Store");
    app.connect(tab, a, b, "reads");
    let before = app.semantic_snapshot(tab);
    let file = app.save_as_memory(tab, "architecture.alpdiag").unwrap();
    app.close(tab).unwrap();
    let reopened = app.open_memory(file).unwrap();
    assert_eq!(app.engine(reopened), Engine::ManagedArchitecture);
    assert_eq!(app.semantic_snapshot(reopened), before);
    assert!(!app.is_dirty(reopened));
    assert!(!app.preview_available(reopened));
}

#[test]
fn mermaid_and_managed_tabs_have_separate_state_and_history() {
    let mut app = EditorHarness::new_without_renderer();
    let original = b"flowchart TD\n  A --> B\n%% keep this comment\n";
    let mermaid = app.open_mermaid_bytes(original).unwrap();
    let managed = app.new_managed_architecture();
    let mermaid_before = app.complete_snapshot(mermaid);
    app.add_node(managed, "generic.service", "API");
    assert_eq!(app.complete_snapshot(mermaid), mermaid_before);
    app.undo(managed).unwrap();
    assert_eq!(app.complete_snapshot(mermaid), mermaid_before);
    assert_eq!(app.save_bytes(mermaid).unwrap(), original);
}

#[test]
fn generated_python_is_read_only_and_edit_attempt_preserves_graph() {
    let mut app = EditorHarness::new_without_renderer();
    let tab = app.new_managed_architecture();
    app.add_node(tab, "generic.service", "API");
    let before = app.complete_snapshot(tab);
    let code = app.generated_code(tab).unwrap();
    assert!(!code.is_empty());
    assert!(app.try_edit_generated_code(tab, "__import__('os')").is_err());
    assert_eq!(app.complete_snapshot(tab), before);
    assert_eq!(app.generated_code(tab).unwrap(), code);
}

#[test]
fn unsupported_drop_is_explained_without_switch_prompt_or_mutation() {
    let mut app = EditorHarness::new_without_renderer();
    let tab = app.new_managed_architecture();
    let before = app.complete_snapshot(tab);
    let outcome = app.gesture(tab, Gesture::drop_resource("not.in.approved.catalog"));
    assert!(outcome.is_unsupported());
    assert!(!outcome.offers_engine_switch());
    assert_eq!(app.complete_snapshot(tab), before);
}

#[test]
fn cancelled_edit_and_failed_save_preserve_document_and_existing_file() {
    let mut app = EditorHarness::new_without_renderer();
    let tab = app.new_managed_architecture();
    app.add_node(tab, "generic.service", "API");
    let saved = app.save_as_memory(tab, "graph.alpdiag").unwrap();
    app.add_node(tab, "generic.database", "Store");
    let before = app.complete_snapshot(tab);
    app.cancel_current_gesture(tab);
    assert_eq!(app.complete_snapshot(tab), before);
    app.inject_save_fault(SaveFault::BeforeAtomicReplace);
    assert!(app.save(tab).is_err());
    assert_eq!(app.complete_snapshot(tab), before);
    assert_eq!(app.read_saved_memory("graph.alpdiag"), saved.bytes());
    assert!(app.is_dirty(tab));
}

#[test]
fn unavailable_preview_is_explained_without_losing_editability() {
    let mut app = EditorHarness::new_without_renderer();
    let tab = app.new_managed_architecture();
    assert!(app.preview_unavailable_reason(tab).is_some());
    app.add_node(tab, "generic.service", "Still editable");
    assert_eq!(app.node_count(tab), 1);
    assert!(app.save_as_memory(tab, "graph.alpdiag").is_ok());
}

//! Mermaid compatibility guards for the multi-engine Diagram as Code work.
//!
//! Managed-document tests belong beside the future managed engine once its API exists. These
//! tests pin the existing production registry and source/history boundary in the meantime.

use alp_sync::{DocumentEngine, EngineSettings, SourceChange};

const ARCHITECTURE: &str = include_str!("../../../corpus/architecture/001-example.mmd");

#[test]
fn registered_architecture_document_saves_untouched_source_byte_for_byte() {
    let engine = DocumentEngine::from_registry(ARCHITECTURE, EngineSettings::default());

    assert!(
        !engine.has_errors(),
        "fixture must remain supported Mermaid"
    );
    assert_eq!(engine.save_text().as_bytes(), ARCHITECTURE.as_bytes());
    assert!(!engine.dirty());
}

#[test]
fn architecture_source_edit_undo_and_redo_preserve_document_bytes() {
    let mut engine = DocumentEngine::from_registry(ARCHITECTURE, EngineSettings::default());
    assert!(
        !engine.has_errors(),
        "fixture must remain supported Mermaid"
    );

    let original = engine.save_text();
    let original_sidecar = engine.sidecar().clone();
    let edited = format!("{}%% DAC compatibility regression\n", engine.body());
    engine.replace_source(edited.clone(), SourceChange::Paste);

    assert!(engine.dirty());
    assert_eq!(engine.body(), edited);
    assert!(engine.undo().is_some());
    assert_eq!(engine.save_text(), original);
    assert_eq!(engine.sidecar(), &original_sidecar);
    assert!(!engine.dirty(), "undo to the opened source is clean");

    assert!(engine.redo().is_some());
    assert_eq!(engine.body(), edited);
    assert!(engine.dirty());
}

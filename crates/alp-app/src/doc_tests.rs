//! The Code tab's path from buffer to document: worker analysis, stale results and the shared
//! undo history.

use super::*;

const START: &str = "flowchart TD\n    A --> B\n";

fn doc() -> Doc {
    let ctx = egui::Context::default();
    Doc::new(Editor::with_context(&ctx, START), FileInfo::untitled(), 0)
}

/// Type `text` into the buffer the way the Code tab does.
fn type_buffer(d: &mut Doc, text: &str) {
    d.buffer = text.to_owned();
    d.code_changed = true;
}

fn finish(d: &mut Doc) {
    assert!(d.analysis.as_ref().is_some_and(AnalysisWorker::wait_idle));
    assert!(d.take_analysis().is_none());
}

#[test]
fn debounced_typing_is_analysed_on_the_worker_and_applied() {
    let ctx = egui::Context::default();
    let mut d = doc();
    type_buffer(&mut d, "flowchart TD\n    A --> B\n    B --> C\n");
    d.submit_analysis(&ctx);
    // Nothing reaches the document until the result is taken.
    assert_eq!(d.editor.source(), START);
    assert!(d.analysis_pending());
    finish(&mut d);
    assert_eq!(
        d.editor.source(),
        "flowchart TD\n    A --> B\n    B --> C\n"
    );
    assert_eq!(d.buffer, d.editor.source());
    assert!(!d.code_changed && !d.analysis_pending());
}

#[test]
fn a_result_for_text_typed_over_since_is_discarded() {
    let ctx = egui::Context::default();
    let mut d = doc();
    type_buffer(&mut d, "flowchart TD\n    A --> C\n");
    d.submit_analysis(&ctx);
    type_buffer(&mut d, "flowchart TD\n    A --> D\n");
    finish(&mut d);
    assert_eq!(d.editor.source(), START, "stale analysis not applied");
    assert_eq!(d.buffer, "flowchart TD\n    A --> D\n", "typing is kept");
}

#[test]
fn a_flush_overtakes_the_job_in_flight() {
    let ctx = egui::Context::default();
    let mut d = doc();
    type_buffer(&mut d, "flowchart TD\n    A --> C\n");
    d.submit_analysis(&ctx);
    d.flush_code();
    assert!(!d.analysis_pending());
    assert_eq!(d.editor.source(), "flowchart TD\n    A --> C\n");
    finish(&mut d);
    assert_eq!(d.editor.source(), "flowchart TD\n    A --> C\n");
}

#[test]
fn a_canvas_edit_during_analysis_still_keeps_the_typing() {
    let ctx = egui::Context::default();
    let mut d = doc();
    type_buffer(&mut d, "flowchart TD\n    A --> B\n    B --> C\n");
    d.submit_analysis(&ctx);
    // The document changes under the job (revision moves on).
    d.editor
        .set_source("flowchart TD\n    A --> B\n", SourceChange::External);
    d.editor
        .set_source("flowchart TD\n    A --> B\n    X\n", SourceChange::External);
    finish(&mut d);
    assert_eq!(
        d.editor.source(),
        "flowchart TD\n    A --> B\n    B --> C\n"
    );
}

#[test]
fn code_undo_and_redo_step_the_document_history() {
    let ctx = egui::Context::default();
    let mut d = doc();
    type_buffer(&mut d, "flowchart TD\n    A --> B\n    B --> C\n");
    d.submit_analysis(&ctx);
    finish(&mut d);
    // A second pause is a second undo step.
    type_buffer(
        &mut d,
        "flowchart TD\n    A --> B\n    B --> C\n    C --> D\n",
    );
    d.submit_analysis(&ctx);
    finish(&mut d);
    assert!(d.editor.step_code_history(true).is_ok());
    assert_eq!(
        d.editor.source(),
        "flowchart TD\n    A --> B\n    B --> C\n"
    );
    assert!(d.editor.step_code_history(true).is_ok());
    assert_eq!(d.editor.source(), START);
    assert!(d.editor.step_code_history(true).is_err(), "nothing left");
    assert!(d.editor.step_code_history(false).is_ok());
    assert_eq!(
        d.editor.source(),
        "flowchart TD\n    A --> B\n    B --> C\n"
    );
}

#[test]
fn code_undo_works_while_the_code_has_errors() {
    let ctx = egui::Context::default();
    let mut d = doc();
    type_buffer(&mut d, "flowchart TD\n    A --> B\n    B -->\n");
    d.submit_analysis(&ctx);
    finish(&mut d);
    assert!(d.editor.has_errors());
    assert!(d.editor.step_code_history(true).is_ok());
    assert_eq!(d.editor.source(), START);
    assert!(!d.editor.has_errors());
}

#[test]
fn format_document_is_one_undo_step_and_refuses_to_drop_comments() {
    let ctx = egui::Context::default();
    let mut d = Doc::new(
        Editor::with_context(&ctx, "flowchart TD\nA-->B\n"),
        FileInfo::untitled(),
        0,
    );
    assert!(d.editor.format_document().is_ok());
    assert_eq!(d.editor.source(), "flowchart TD\n    A --> B\n");
    assert!(d.editor.step_code_history(true).is_ok());
    assert_eq!(d.editor.source(), "flowchart TD\nA-->B\n");

    let mut c = Doc::new(
        Editor::with_context(&ctx, "flowchart TD\n%% note\nA-->B\n"),
        FileInfo::untitled(),
        1,
    );
    let err = c.editor.format_document().unwrap_err();
    assert!(err.to_string().contains("comment"), "{err}");
    assert_eq!(c.editor.source(), "flowchart TD\n%% note\nA-->B\n");
}

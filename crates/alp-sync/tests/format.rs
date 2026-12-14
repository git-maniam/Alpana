//! Format Document (spec §9.7): canonical rewrite as one undo step, refused when it would lose
//! comments.

use alp_sync::{DocumentEngine, EngineError, EngineSettings};

fn engine(text: &str) -> DocumentEngine {
    DocumentEngine::from_registry(text, EngineSettings::default())
}

#[test]
fn formats_to_canonical_style_in_one_undo_step() {
    let src = "flowchart TD\nA[Start]-->B[End]\n   B --> C\n";
    let mut e = engine(src);
    let r = e.format_document().expect("formats");
    assert!(!r.is_noop(), "text changed");
    assert_eq!(
        e.body(),
        "flowchart TD\n    A[Start]\n    B[End]\n    A --> B\n    B --> C\n"
    );
    assert!(!e.has_errors());
    e.undo().expect("one step");
    assert_eq!(e.body(), src);
    assert!(!e.can_undo(), "formatting was a single undo step");
    e.redo().expect("redo");
    assert!(e.body().contains("    A --> B\n"));
}

#[test]
fn already_canonical_is_a_no_op() {
    let mut e = engine("flowchart TD\n    A --> B\n");
    let r = e.format_document().expect("ok");
    assert!(r.is_noop());
    assert!(!e.can_undo());
}

#[test]
fn refuses_when_comments_would_be_lost() {
    let src = "flowchart TD\n%% keep me\nA-->B\n";
    let mut e = engine(src);
    let err = e.format_document().unwrap_err();
    assert_eq!(err, EngineError::FormatWouldDropComments { lost: 1 });
    assert_eq!(e.body(), src, "document unchanged");
    assert!(!e.can_undo());
}

#[test]
fn refuses_with_errors_or_without_model() {
    let mut bad = engine("flowchart TD\nA[unclosed --> B\n");
    if bad.has_errors() {
        assert_eq!(bad.format_document().unwrap_err(), EngineError::ReadOnly);
    }
    let mut none = engine("notadiagram\n");
    assert!(none.format_document().is_err());
}

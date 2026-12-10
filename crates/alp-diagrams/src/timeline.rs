//! Timeline: header `timeline`.
//!
//! Official docs: <https://mermaid.js.org/syntax/timeline.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Timeline diagram type.
struct Timeline;

impl DiagramKind for Timeline {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("timeline")
    }
    fn display_name(&self) -> &'static str {
        "Timeline"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::Planning
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["timeline"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "section"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["history", "chronology", "milestones"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "timeline",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/timeline.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Timeline;

//! User Journey: header `journey`.
//!
//! Official docs: <https://mermaid.js.org/syntax/userJourney.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The User Journey diagram type.
struct Journey;

impl DiagramKind for Journey {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("journey")
    }
    fn display_name(&self) -> &'static str {
        "User Journey"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["journey"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "section"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["customer journey", "user experience", "ux"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "journey",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/userJourney.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Journey;

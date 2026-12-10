//! Use Case: header `usecase-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/usecase.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Use Case diagram type.
struct Usecase;

impl DiagramKind for Usecase {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("usecase")
    }
    fn display_name(&self) -> &'static str {
        "Use Case"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::SoftwareDesign
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["usecase-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["use case", "actors", "uml"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "usecase",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::new(12, 0, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/usecase.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Usecase;

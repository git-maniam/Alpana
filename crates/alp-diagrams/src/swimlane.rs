//! Swimlanes: header `swimlane-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/swimlanes.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Swimlanes diagram type.
struct Swimlane;

impl DiagramKind for Swimlane {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("swimlane")
    }
    fn display_name(&self) -> &'static str {
        "Swimlanes"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["swimlane-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["swimlanes", "lanes", "swim lane"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "swimlane",
            theme: "redux-color",
            look: "neo",
            layout: "swimlane",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 16, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/swimlanes.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Swimlane;

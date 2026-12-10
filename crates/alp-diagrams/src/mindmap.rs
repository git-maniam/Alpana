//! Mindmap: header `mindmap`.
//!
//! Official docs: <https://mermaid.js.org/syntax/mindmap.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Mindmap diagram type.
struct Mindmap;

impl DiagramKind for Mindmap {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("mindmap")
    }
    fn display_name(&self) -> &'static str {
        "Mindmap"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Hierarchy
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["mindmap"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["mind map", "brainstorm", "outline"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "mindmap",
            theme: "default",
            look: "classic",
            layout: "cose-bilkent",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/mindmap.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Mindmap;

//! Architecture: header `architecture-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/architecture.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Architecture diagram type.
struct Architecture;

impl DiagramKind for Architecture {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("architecture")
    }
    fn display_name(&self) -> &'static str {
        "Architecture"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::Architecture
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["architecture-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["group", "service", "junction"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["cloud", "infrastructure", "services"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "architecture",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 1, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/architecture.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Architecture;

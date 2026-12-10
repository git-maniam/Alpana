//! Wardley Map: header `wardley-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/wardley.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Wardley Map diagram type.
struct Wardley;

impl DiagramKind for Wardley {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("wardley")
    }
    fn display_name(&self) -> &'static str {
        "Wardley Map"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["wardley-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["wardley", "value chain", "strategy map"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "wardley-beta",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 14, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/wardley.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Wardley;

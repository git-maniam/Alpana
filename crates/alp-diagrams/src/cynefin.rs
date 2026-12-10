//! Cynefin: header `cynefin-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/cynefin.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Cynefin diagram type.
struct Cynefin;

impl DiagramKind for Cynefin {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("cynefin")
    }
    fn display_name(&self) -> &'static str {
        "Cynefin"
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
        &["cynefin-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["complexity", "sense making", "domains"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "cynefin",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 16, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/cynefin.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Cynefin;

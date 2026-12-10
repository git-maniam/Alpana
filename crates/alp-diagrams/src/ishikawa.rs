//! Ishikawa: header `ishikawa-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/ishikawa.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Ishikawa diagram type.
struct Ishikawa;

impl DiagramKind for Ishikawa {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("ishikawa")
    }
    fn display_name(&self) -> &'static str {
        "Ishikawa"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Hierarchy
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["ishikawa-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["fishbone", "cause and effect", "root cause"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "ishikawa",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 12, 3)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/ishikawa.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Ishikawa;

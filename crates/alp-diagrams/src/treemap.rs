//! Treemap: header `treemap-beta`, `treemap`.
//!
//! Official docs: <https://mermaid.js.org/syntax/treemap.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Treemap diagram type.
struct Treemap;

impl DiagramKind for Treemap {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("treemap")
    }
    fn display_name(&self) -> &'static str {
        "Treemap"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Hierarchy
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["treemap-beta", "treemap"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["classDef"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["tree map", "hierarchy", "nested boxes"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "treemap",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/treemap.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Treemap;

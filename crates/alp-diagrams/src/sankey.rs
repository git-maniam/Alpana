//! Sankey: header `sankey`, `sankey-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/sankey.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Sankey diagram type.
struct Sankey;

impl DiagramKind for Sankey {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("sankey")
    }
    fn display_name(&self) -> &'static str {
        "Sankey"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["sankey", "sankey-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["flow", "flows"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "sankey",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(10, 3, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/sankey.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Sankey;

//! Venn: header `venn-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/venn.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Venn diagram type.
struct Venn;

impl DiagramKind for Venn {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("venn")
    }
    fn display_name(&self) -> &'static str {
        "Venn"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["venn-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["sets", "overlap", "intersection"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "venn",
            theme: "redux-color",
            look: "neo",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 12, 3)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/venn.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Venn;

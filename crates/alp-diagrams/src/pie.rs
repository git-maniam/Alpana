//! Pie: header `pie`.
//!
//! Official docs: <https://mermaid.js.org/syntax/pie.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Pie diagram type.
struct Pie;

impl DiagramKind for Pie {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("pie")
    }
    fn display_name(&self) -> &'static str {
        "Pie"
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
        &["pie"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["showData", "title"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["pie chart", "donut", "share"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "pie",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/pie.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Pie;

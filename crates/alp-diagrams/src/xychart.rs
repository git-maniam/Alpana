//! XY Chart: header `xychart`, `xychart-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/xyChart.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The XY Chart diagram type.
struct Xychart;

impl DiagramKind for Xychart {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("xychart")
    }
    fn display_name(&self) -> &'static str {
        "XY Chart"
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
        &["xychart", "xychart-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "x-axis", "y-axis", "line", "bar"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["xy", "bar chart", "line chart", "plot"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "xyChart",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/xyChart.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Xychart;

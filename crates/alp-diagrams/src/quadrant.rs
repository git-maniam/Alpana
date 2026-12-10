//! Quadrant Chart: header `quadrantChart`.
//!
//! Official docs: <https://mermaid.js.org/syntax/quadrantChart.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Quadrant Chart diagram type.
struct Quadrant;

impl DiagramKind for Quadrant {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("quadrant")
    }
    fn display_name(&self) -> &'static str {
        "Quadrant Chart"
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
        &["quadrantChart"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "x-axis", "y-axis", "quadrant-1", "quadrant-2", "quadrant-3", "quadrant-4", "classDef"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["quadrant", "matrix", "priority matrix"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "quadrantChart",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/quadrantChart.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Quadrant;

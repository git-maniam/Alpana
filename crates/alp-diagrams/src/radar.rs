//! Radar: header `radar-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/radar.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Radar diagram type.
struct Radar;

impl DiagramKind for Radar {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("radar")
    }
    fn display_name(&self) -> &'static str {
        "Radar"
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
        &["radar-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["axis", "curve", "max", "min", "showLegend", "ticks", "graticule", "title"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["spider", "web chart", "star chart"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "radar",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 6, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/radar.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Radar;

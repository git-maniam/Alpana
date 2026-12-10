//! Gantt: header `gantt`.
//!
//! Official docs: <https://mermaid.js.org/syntax/gantt.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Gantt diagram type.
struct Gantt;

impl DiagramKind for Gantt {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("gantt")
    }
    fn display_name(&self) -> &'static str {
        "Gantt"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::Planning
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["gantt"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "dateFormat", "axisFormat", "tickInterval", "excludes", "includes", "todayMarker", "section", "weekday", "weekend", "inclusiveEndDates", "topAxis", "click"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["schedule", "project plan", "timeline"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "gantt",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/gantt.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Gantt;

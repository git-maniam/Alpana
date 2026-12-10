//! Event Modeling: header `eventmodeling`.
//!
//! Official docs: <https://mermaid.js.org/syntax/eventmodeling.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Event Modeling diagram type.
struct EventModeling;

impl DiagramKind for EventModeling {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("eventmodeling")
    }
    fn display_name(&self) -> &'static str {
        "Event Modeling"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["eventmodeling"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["event storming", "event sourcing"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "eventmodeling",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 15, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/eventmodeling.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &EventModeling;

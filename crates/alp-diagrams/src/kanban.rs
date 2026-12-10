//! Kanban: header `kanban`.
//!
//! Official docs: <https://mermaid.js.org/syntax/kanban.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Kanban diagram type.
struct Kanban;

impl DiagramKind for Kanban {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("kanban")
    }
    fn display_name(&self) -> &'static str {
        "Kanban"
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
        &["kanban"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["board", "tickets", "columns"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "kanban",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/kanban.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Kanban;

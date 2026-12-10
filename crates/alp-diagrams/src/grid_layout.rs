//! Grid Layout: header none (selected by `layout: grid`, see the registry).
//!
//! Official docs: <https://mermaid.js.org/syntax/grid-layout.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Grid Layout diagram type.
struct GridLayout;

impl DiagramKind for GridLayout {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("grid_layout")
    }
    fn display_name(&self) -> &'static str {
        "Grid Layout"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &[]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["grid", "rows", "columns"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "grid",
            theme: "redux-color",
            look: "neo",
            layout: "grid",
        }
    }
    fn since(&self) -> Since {
        Since::new(12, 3, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/grid-layout.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &GridLayout;

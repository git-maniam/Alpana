//! TreeView: header `treeView-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/treeView.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The TreeView diagram type.
struct Treeview;

impl DiagramKind for Treeview {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("treeview")
    }
    fn display_name(&self) -> &'static str {
        "TreeView"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Hierarchy
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["treeView-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["folder tree", "file tree", "directory"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "treeView",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 14, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/treeView.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Treeview;

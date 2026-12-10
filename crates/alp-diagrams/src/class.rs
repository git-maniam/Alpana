//! Class: header `classDiagram`, `classDiagram-v2`.
//!
//! Official docs: <https://mermaid.js.org/syntax/classDiagram.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Class diagram type.
struct Class;

impl DiagramKind for Class {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("class")
    }
    fn display_name(&self) -> &'static str {
        "Class"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::SoftwareDesign
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["classDiagram", "classDiagram-v2"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["class", "namespace", "note", "direction", "classDef", "cssClass", "click", "link", "callback", "style"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["uml", "class diagram", "objects"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "class",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/classDiagram.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Class;

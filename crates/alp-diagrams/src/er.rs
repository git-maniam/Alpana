//! Entity Relationship: header `erDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/entityRelationshipDiagram.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Entity Relationship diagram type.
struct Er;

impl DiagramKind for Er {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("er")
    }
    fn display_name(&self) -> &'static str {
        "Entity Relationship"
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
        &["erDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["classDef", "class", "style", "direction"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["erd", "database", "schema", "entities"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "er",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/entityRelationshipDiagram.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Er;

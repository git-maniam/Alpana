//! Requirement: header `requirementDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/requirementDiagram.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Requirement diagram type.
struct Requirement;

impl DiagramKind for Requirement {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("requirement")
    }
    fn display_name(&self) -> &'static str {
        "Requirement"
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
        &["requirementDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["requirement", "functionalRequirement", "interfaceRequirement", "performanceRequirement", "physicalRequirement", "designConstraint", "element", "id", "text", "risk", "verifymethod", "type", "docref"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["requirements", "sysml"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "requirement",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/requirementDiagram.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Requirement;

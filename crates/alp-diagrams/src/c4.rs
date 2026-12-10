//! C4: header `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment`.
//!
//! Official docs: <https://mermaid.js.org/syntax/c4.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The C4 diagram type.
struct C4;

impl DiagramKind for C4 {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("c4")
    }
    fn display_name(&self) -> &'static str {
        "C4"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::Architecture
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["Person", "Person_Ext", "System", "System_Ext", "SystemDb", "SystemDb_Ext", "SystemQueue", "Container", "ContainerDb", "ContainerQueue", "Component", "ComponentDb", "ComponentQueue", "Boundary", "Enterprise_Boundary", "System_Boundary", "Container_Boundary", "Deployment_Node", "Node", "Rel", "BiRel", "Rel_U", "Rel_D", "Rel_L", "Rel_R", "Rel_Back", "RelIndex", "UpdateElementStyle", "UpdateRelStyle", "UpdateLayoutConfig", "title"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["c4 model", "context", "container", "component", "deployment", "system context"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "c4",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/c4.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &C4;

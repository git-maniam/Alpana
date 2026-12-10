//! Agentflow: header `agentflow`, `agentflow-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/agentflow.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Agentflow diagram type.
struct Agentflow;

impl DiagramKind for Agentflow {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("agentflow")
    }
    fn display_name(&self) -> &'static str {
        "Agentflow"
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
        &["agentflow", "agentflow-beta"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["agent", "ai agent", "llm", "workflow"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "agentflow",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::new(12, 0, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/agentflow.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Agentflow;

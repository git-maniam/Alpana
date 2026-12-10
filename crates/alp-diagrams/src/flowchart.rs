//! Flowchart: header `flowchart`, `graph`.
//!
//! Official docs: <https://mermaid.js.org/syntax/flowchart.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Flowchart diagram type.
struct Flowchart;

impl DiagramKind for Flowchart {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("flowchart")
    }
    fn display_name(&self) -> &'static str {
        "Flowchart"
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
        &["flowchart", "graph"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["process", "flow"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "flowchart",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/flowchart.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Flowchart;

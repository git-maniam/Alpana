//! State: header `stateDiagram-v2`, `stateDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/stateDiagram.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The State diagram type.
struct State;

impl DiagramKind for State {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("state")
    }
    fn display_name(&self) -> &'static str {
        "State"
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
        &["stateDiagram-v2", "stateDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["state", "note", "direction", "classDef", "class", "style", "click", "end"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["state machine", "fsm", "statechart"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "state",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/stateDiagram.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &State;

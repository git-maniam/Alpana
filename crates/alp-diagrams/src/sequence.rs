//! Sequence: header `sequenceDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/sequenceDiagram.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Sequence diagram type.
struct Sequence;

impl DiagramKind for Sequence {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("sequence")
    }
    fn display_name(&self) -> &'static str {
        "Sequence"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::SoftwareDesign
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["sequenceDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["participant", "actor", "create", "destroy", "autonumber", "activate", "deactivate", "Note", "loop", "alt", "else", "opt", "par", "and", "critical", "option", "break", "rect", "box", "end", "links", "link"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["sequence diagram", "interaction", "messages"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "sequence",
            theme: "redux-color",
            look: "neo",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/sequenceDiagram.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Sequence;

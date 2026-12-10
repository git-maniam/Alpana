//! Block: header `block`, `block-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/block.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Block diagram type.
struct Block;

impl DiagramKind for Block {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("block")
    }
    fn display_name(&self) -> &'static str {
        "Block"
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
        &["block", "block-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["columns", "space", "block", "end", "style", "classDef", "class"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["blocks", "column layout"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "block",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/block.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Block;

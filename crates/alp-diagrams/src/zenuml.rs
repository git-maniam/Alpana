//! ZenUML: header `zenuml`.
//!
//! Official docs: <https://mermaid.js.org/syntax/zenuml.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The ZenUML diagram type.
struct Zenuml;

impl DiagramKind for Zenuml {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("zenuml")
    }
    fn display_name(&self) -> &'static str {
        "ZenUML"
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
        &["zenuml"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["zen uml", "sequence"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "zenuml",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/zenuml.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Zenuml;

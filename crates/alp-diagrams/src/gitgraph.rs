//! GitGraph: header `gitGraph`.
//!
//! Official docs: <https://mermaid.js.org/syntax/gitgraph.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The GitGraph diagram type.
struct Gitgraph;

impl DiagramKind for Gitgraph {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("gitgraph")
    }
    fn display_name(&self) -> &'static str {
        "GitGraph"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::Planning
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["gitGraph"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["commit", "branch", "checkout", "switch", "merge", "cherry-pick", "id", "msg", "tag", "type"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["git", "branches", "commits"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "gitGraph",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/gitgraph.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Gitgraph;

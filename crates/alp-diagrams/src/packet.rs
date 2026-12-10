//! Packet: header `packet`, `packet-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/packet.html>
//!
//! Supported: none yet (M2 stub: detection and metadata only)
//! Unsupported: everything else
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus,
};
use alp_mermaid_common::KindDefaults;

/// The Packet diagram type.
struct Packet;

impl DiagramKind for Packet {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("packet")
    }
    fn display_name(&self) -> &'static str {
        "Packet"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["packet", "packet-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["network packet", "bit layout", "protocol"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "packet",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 0, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/packet.html"
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Packet;

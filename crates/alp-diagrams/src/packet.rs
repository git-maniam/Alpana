//! Packet: header `packet`, `packet-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/packet.html>
//!
//! Code lives in `packet/`: `parser` (lossless CST plus the model with every span), `model`,
//! `serialize`, `edits` (model commands), `plan` (minimal text edits), `layout` (bit rows and the
//! canvas gestures), `scene` and `palette` (palette, inspector, templates, icons). The kind is a
//! folder because tests and planner pushed it past ADR-0007's single-file mark.
//!
//! Supported: both header words (kept as written, also `packet title X`), `title` anywhere (the
//! last one counts), fields `n`, `a-b` and `+n` with blanks between tokens, single or double
//! quoted names with Mermaid's escapes, `%%` comments after any statement, `accTitle` and
//! `accDescr` (kept verbatim), and the config keys `bitsPerRow`, `showBits` and `bitOrder`
//! (read from the effective config, edited in the frontmatter). The checks of the pinned `mmdc`
//! are parse errors: `not-contiguous` (a gap, an overlap or a first field not at bit 0),
//! `bad-range` (`7-0`), `zero-bits` (`+0`); plus `bit-too-large` (more than 65,536 bits, an
//! Alpana limit that bounds the layout) and `bad-statement` for anything the lexer rejects
//! (note that `mmdc` draws a syntax-error diagram instead of failing for those, so the oracle
//! cannot list them).
//! Canvas (Structured, derived geometry): rows of `bitsPerRow` cells with bit numbers. Drop a
//! palette field on a row to insert it before the field whose middle follows that bit; drag a
//! field to reorder (Mermaid needs contiguous bits, so the bits of every field after the move
//! are rewritten); drag the end-bit edge (east, or west for descending order) to change the
//! width. Resizing shifts the fields after it: `+n` lines keep their text, absolute ranges are
//! rewritten. In place: rename. Inspector: name, bits, end bit, notation (`0-7` or `+8`), and
//! bits per row, show bits and bit order for the diagram. Delete closes the gap.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): batches, and diagram settings when the frontmatter cannot be edited.
//! Unsupported: `#` comments (Mermaid rejects them), semicolons, several fields on a line,
//! leading zeros, theme variables beyond the built-in packet colours.
//! Deferred UI: a wrapped field is one box per row but only its last box (where its end bit is)
//! is a hit target, because `Geometry::rects` holds one rectangle per element; gaps and
//! overlaps cannot be shown because Mermaid rejects them.
//! Limits: input of at most 10 MB, 65,536 bits, 1,024 bits per row.
use alp_core::kind::Template;
use alp_core::layout::ElementBehaviour;
use alp_core::model::{DiagramModel, ModelCommand};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, ElementId, GalleryCategory, Geometry,
    InspectorSchema, LayoutOptions, Palette, ParseInput, ParseOutcome, SceneContext, Since,
    SyntaxStatus, TextMeasurerRef,
};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};

mod edits;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod scene;
mod serialize;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

/// The Packet diagram type.
struct Packet;

fn packet_of(m: &dyn DiagramModel) -> Option<&model::Packet> {
    m.as_any().downcast_ref::<model::Packet>()
}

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
        &["title", "accTitle", "accDescr"]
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
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        parser::parse(input)
    }
    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        plan::plan(before, cst, cmd)
    }
    fn templates(&self) -> &'static [Template] {
        palette::templates()
    }
    fn palette(&self) -> Palette {
        palette::palette()
    }
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        palette::icon_scene(icon_shape)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        palette::inspector_schema()
    }
    fn derived_geometry(&self) -> bool {
        true
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        packet_of(model).map_or_else(Geometry::default, |m| layout::auto_layout(m, opts))
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(m) = packet_of(model) {
            layout::reroute(m, geometry, measurer);
        }
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        layout::placement(packet_of(model)?, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        layout::slot_command(packet_of(model)?, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        layout::slot_indicator(packet_of(model)?, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, _id: ElementId) -> ElementBehaviour {
        packet_of(model).map_or(ElementBehaviour::NODE, layout::behaviour)
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        packet_of(model).map_or_else(Scene::new, |m| scene::build_scene(m, geometry, cx))
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Packet;

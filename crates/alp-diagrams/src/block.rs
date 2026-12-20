//! Block: header `block`, `block-beta` (kept as written).
//!
//! Official docs: <https://mermaid.js.org/syntax/block.html>
//!
//! Code lives in `block/`: `parser` (lossless CST plus the model with every span), `stmt` and
//! `syntax` (statement and lexical grammar, checked against Mermaid 12.3's lexer), `model` and
//! `model_impl`, `serialize`, `edits` (model commands), `plan` (minimal text edits), `layout`
//! (the column flow), `place` (drag and resize to model changes), `scene`, `palette` and `icons`.
//!
//! Supported: `columns n` and `columns auto` (per container, the last one wins); blocks in
//! reading order, several per line; `id:n` column spans; quoted labels with every classic shape
//! (`("round")`, `(["stadium"])`, `[["subroutine"]]`, `[("cylinder")]`, `(("circle"))`,
//! `>"asymmetric"]`, `{"rhombus"}`, `{{"hexagon"}}`, the two parallelograms and trapezoids,
//! `((("double circle")))`); composite blocks `block:id[:n] ... end` and anonymous `block ... end`
//! with their own `columns`; `space` and `space:n`; block arrows `id<["label"]>(right|left|up|
//! down|x|y)` with several directions; links `-->`, `---`, `--o`, `--x`, `<-->`, the thick
//! (`==>`) and dotted (`-.->`) forms, labelled `-- "text" -->`, chained links; ids mentioned
//! more than once (the first mention declares the block); `classDef`, `class`, `style`;
//! `%%` comment lines. Geometry is derived: the canvas draws what Mermaid's reading-order
//! placement produces, and a drag only changes the model (statement order, `:n`, `columns`).
//! Canvas: add blocks, shapes, composites, spaces and arrows; connect; edit label, shape,
//! span, columns, arrow direction and link properties; drag to reorder or move between
//! containers (padding with `space` blocks up to an empty cell); resize to change a span or a
//! composite's `columns`; delete. Each of these rewrites only the affected tokens or lines.
//! Unsupported: `~~~` invisible links (Mermaid lexes them as ids), markdown labels and
//! `accTitle`/`accDescr` (Mermaid rejects both in this diagram), the `(-` `-)` cloud delimiters,
//! `linkStyle`, `default` and `interpolate` (kept as written), styling through the canvas.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): batches (so a drag that moves an item to another container), keeping the children
//! of a removed composite, moving or removing items declared inside a chained link, and
//! anything the post-edit check rejects. Regeneration writes one block per line and the links
//! at the end of the top level.
//! Dropping on a block puts the item before it (left half) or after it (right half); dropping on
//! an empty cell, in the grid or past the end of a row, puts it exactly there by inserting `space`
//! blocks for the empty cells before it.
//! Deferred: inserting `space` blocks to keep the other cells in place when an item leaves.
//! Limits: input of at most 10 MB, composite nesting of at most 1,000, spans above 64 columns
//! are drawn as 64.
use alp_core::kind::Template;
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
use kurbo::Rect;

mod edits;
mod icons;
mod layout;
mod model;
mod model_impl;
mod palette;
mod parser;
mod place;
mod plan;
mod scene;
mod serialize;
mod stmt;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

/// The Block diagram type.
struct BlockKind;

impl DiagramKind for BlockKind {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("block")
    }
    fn display_name(&self) -> &'static str {
        "Block"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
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
        icons::icon_scene(icon_shape)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        palette::inspector_schema()
    }
    fn derived_geometry(&self) -> bool {
        true
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<model::Block>() {
            Some(b) => layout::auto_layout(b, opts.measurer),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(b) = model.as_any().downcast_ref::<model::Block>() {
            layout::reroute(b, geometry, measurer);
        }
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let b = model.as_any().downcast_ref::<model::Block>()?;
        place::placement(b, geometry, moved, measurer)
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Block>() {
            Some(b) => scene::build_scene(b, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &BlockKind;

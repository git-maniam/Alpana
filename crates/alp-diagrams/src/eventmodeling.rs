//! Event Modeling: header `eventmodeling`.
//!
//! Official docs: <https://mermaid.js.org/syntax/eventmodeling.html>
//!
//! Code lives in `eventmodeling/`: `parser` and `blocks` (a token-level reader of Mermaid 12.3's
//! grammar: statements may span or share lines, and inline data and data blocks follow the
//! lexer's own rules), `check` (cross-statement diagnostics), `model`, `serialize`, `edits`
//! (model commands), `plan` and `plan_struct` (minimal text edits), `layout` (Mermaid's frame
//! flow on namespace x type lanes), `slot` (the structured-canvas hooks), `scene`, `palette`.
//!
//! Supported: `tf`/`timeframe` and `rf`/`resetframe` with a one to three digit number, the types
//! `ui`, `pcr`/`processor`, `cmd`/`command`, `rmo`/`readmodel`, `evt`/`event` (each statement
//! keeps its own spelling, a file may mix them), entities `Name` and `Namespace.Name`, explicit
//! relations `->> nn` (repeatable), `[[name]]` references, inline data `{ … }`, `"…"` and `'…'`
//! with a backtick type, `data Name [`type`] { … }` blocks, comments (`%%`, `//`, `/* */`).
//! `entity`, `note` and `gwt` are read and kept verbatim (Mermaid draws nothing for them).
//! Frames are laid out in source order, which is timeline order; the number is only an id.
//! Lanes are the three default ones (UI/Automation, Command/Read Model, Events) and one per
//! namespace and family. Relations Mermaid infers (a frame receives from the nearest earlier
//! frame of another lane, unless it is a reset frame or has a `->>`) are drawn dashed and are
//! not elements; explicit ones are edges that can be selected and deleted.
//! Canvas: a palette drop takes the next free frame number, lands in the slot under the drop
//! point (a new line before the frame to its right) and takes the namespace of the lane it is
//! dropped in; a frame drags horizontally to reorder; connecting two frames adds `->> nn` to the
//! later one; the inspector edits number, type, namespace, entity, reset, inline data and data
//! block; delete removes the line and every `->>` and `[[ref]]` that named it.
//! Unsupported: `title`, `accTitle` and `accDescr` in the body (Mermaid 12.3 rejects them), a
//! qualified entity spelled with blanks around the dots is accepted but written without them.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): batches, moving a relation's target, reordering data blocks, a statement that shares
//! its line with another, and anything the post-edit check rejects. Regeneration writes one
//! statement per line, entities first, then frames, data blocks, notes.
//! A frame can also be dragged into another lane of its own family; it takes that lane's
//! namespace (a lane of another family is ignored, because the type decides the family).
//! Deferred: a code editor for data blocks (the inspector edits the text), editing `entity`,
//! `note` and `gwt` on the canvas (Mermaid draws none of the three).
//! Limits: input of at most 10 MB, inline data of at most 1 MB, at most 999 frames (frame numbers
//! have three digits). A `data` or `note` block that never closes is searched for once.
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ModelCommand};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, ElementId, GalleryCategory, Geometry,
    InspectorSchema, LayoutOptions, Palette, ParseInput, ParseOutcome, SceneContext, Since,
    SyntaxStatus, TextMeasurerRef,
};
use alp_core::layout::ElementBehaviour;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};

mod blocks;
mod check;
mod edits;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod plan_struct;
mod scene;
mod serialize;
mod slot;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

/// The Event Modeling diagram type.
struct EventModeling;

impl DiagramKind for EventModeling {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("eventmodeling")
    }
    fn display_name(&self) -> &'static str {
        "Event Modeling"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["eventmodeling"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &[
            "tf",
            "timeframe",
            "rf",
            "resetframe",
            "data",
            "note",
            "entity",
            "gwt",
            "given",
            "when",
            "then",
        ]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["event storming", "event sourcing"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "eventmodeling",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 15, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/eventmodeling.html"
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
        match model.as_any().downcast_ref::<model::EventModeling>() {
            Some(m) => layout::auto_layout(m, opts.measurer),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        _measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(m) = model.as_any().downcast_ref::<model::EventModeling>() {
            layout::reroute(m, geometry);
        }
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let m = model.as_any().downcast_ref::<model::EventModeling>()?;
        slot::placement_command(m, geometry, moved, measurer)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let m = model.as_any().downcast_ref::<model::EventModeling>()?;
        slot::slot_command(m, cmd, at, measurer, geometry)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        let m = model.as_any().downcast_ref::<model::EventModeling>()?;
        slot::slot_indicator(m, geometry, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<model::EventModeling>() {
            Some(m) => slot::element_behaviour(m, id),
            None => ElementBehaviour::NODE,
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::EventModeling>() {
            Some(m) => scene::build_scene(m, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &EventModeling;

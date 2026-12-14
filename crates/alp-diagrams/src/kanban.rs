//! Kanban: header `kanban`.
//!
//! Official docs: <https://mermaid.js.org/syntax/kanban.html>
//!
//! Code lives in `kanban/`: `syntax` (lexical rules), `stmt` (one node statement) and `parser`
//! (outline of widths to board plus lossless CST), `model` and `model_impl`, `serialize`,
//! `edits` (model commands), `plan` and `plan_move` (minimal text edits), `layout` (columns),
//! `place` (drag, drop and slot gestures), `scene` and `palette`.
//!
//! Supported: columns and tasks as `id[Title]`, a bare `id`, and `[Title]` (the width of the first
//! node is the column width; any other node is a card of the last column, as in Mermaid); the
//! bracket styles `[ ]`, `( )`, `(( ))` and `{{ }}`; quoted titles (`["Fix (urgent)"]`); metadata
//! `@{ key: value, … }` in flow style (written straight after the closing bracket) and in the
//! multi-line block style, with `assigned`, `ticket`, `priority` and `label` understood and every
//! other key kept as written; `%%` comment lines and trailing comments; `ticketBaseUrl` and
//! `sectionWidth` from the config (the ticket link is drawn underlined and recorded only, it is
//! never opened). Geometry is derived: columns left to right, cards stacked, a priority stripe
//! (Very High, High, Low, Very Low; Medium none) and a "+ Add task" slot per column.
//! Canvas: add a column or a task by dropping a palette item (the slot under the pointer gives
//! the position); drag a card within or between columns, drag a column sideways (each is one
//! `Reorder` or `Reparent`); edit title, id, assignee, ticket and priority; delete. Each of these
//! rewrites only the affected lines.
//! Unsupported: `:::class` and `::icon(…)` lines (Mermaid accepts them; here they are errors),
//! the `)`, `))`, `-)` and `(-` node openers, markdown strings (`["`text`"]` is read as text),
//! titles spanning several lines, a node on the `kanban` line, block-style metadata with nested
//! values, styling through the canvas, `Connect` (a Kanban board has no links).
//! Edits that fall back to regenerating the body (the file stays correct, more lines change):
//! batches (a multi-card drag), `Reparent` of several cards at once, and anything the post-edit
//! check rejects. Regeneration writes four-space indentation and drops a bracket style or
//! quoting that is not needed.
//! Limits: input of at most 10 MB; no recursion on input.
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
mod model_impl;
mod palette;
mod parser;
mod place;
mod plan;
mod plan_move;
mod scene;
mod serialize;
mod stmt;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_canvas;
#[cfg(test)]
mod tests_edits;

/// The Kanban diagram type.
struct Kanban;

impl DiagramKind for Kanban {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("kanban")
    }
    fn display_name(&self) -> &'static str {
        "Kanban"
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
        &["kanban"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["kanban"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["board", "tickets", "columns"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "kanban",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/kanban.html"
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
        match model.as_any().downcast_ref::<model::Board>() {
            Some(b) => layout::layout(b, opts.measurer),
            None => Geometry::default(),
        }
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let b = model.as_any().downcast_ref::<model::Board>()?;
        place::placement(b, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let b = model.as_any().downcast_ref::<model::Board>()?;
        place::slot(b, geometry, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        let b = model.as_any().downcast_ref::<model::Board>()?;
        place::indicator(b, geometry, moving, at)
    }
    fn slot_button(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        at: Point,
    ) -> Option<&'static str> {
        place::slot_button(model.as_any().downcast_ref::<model::Board>()?, geometry, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<model::Board>() {
            Some(b) => place::behaviour(b, id),
            None => ElementBehaviour::NODE,
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Board>() {
            Some(b) => scene::build_scene(b, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Kanban;

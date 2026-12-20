//! User Journey: header `journey`.
//!
//! Official docs: <https://mermaid.js.org/syntax/userJourney.html>
//!
//! Code lives in `journey/`: `syntax` (lexical rules), `parser` (lossless CST), `model` and
//! `model_impl`, `serialize`, `edits` (model commands), `plan` and `plan_move` (minimal text
//! edits), `layout` (columns and the score lane), `place` (drag, drop and slot gestures),
//! `scene` and `palette`.
//!
//! Supported: `title`, `section`, tasks `Name: score: Actor, Actor`, tasks before the first
//! section, tasks without actors, the accessibility statements `accTitle`, `accDescr` and the
//! `accDescr { … }` block (kept as written), `#` comments anywhere and `%%` comment lines. As in
//! Mermaid, any number is a score (0, 7, 3.5 and -2 draw off the scale and warn), text after a
//! second colon is ignored (warning), and the last `title` wins. Geometry is derived: an actor
//! legend on the left, one column per task, sections as bands over their columns, a face in a
//! five-row score lane at the height of its score, the actor dots under it.
//! Canvas: add a section, a task or an actor by dropping a palette item (a task lands in the
//! section and at the score row under the pointer; an actor is dropped on a task). Drag a task
//! sideways to reorder it or move it to another section, and up or down to change its score
//! (snapped to 1..5); drag a section sideways; drag an actor chip onto a task to add the actor
//! to it. Edit name, score and actors in the inspector (the actors as a comma separated list);
//! rename an actor everywhere from its chip; delete. Each of these rewrites only the affected
//! lines.
//! A statement on the `journey` line (`journey title X`) is read; edits to such a file rewrite
//! the body with the title on its own line.
//! The inspector edits `accTitle` and `accDescr` (a multi-line description is written as an
//! `accDescr { … }` block; such an edit regenerates the body).
//! Unsupported: several statements on one line with `;` (Mermaid rejects them too) and styling
//! through the canvas.
//! Edits that fall back to regenerating the body (the file stays correct, more lines change):
//! multi-task moves (a batch of several drags), a score or place change that leaves the line in a
//! form the planner does not know, and anything the post-edit check rejects. Regeneration writes
//! four-space indentation, drops comments and blank lines, and writes `Name: 3` for a task
//! without actors.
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
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_canvas;
#[cfg(test)]
mod tests_edits;

/// The User Journey diagram type.
struct UserJourney;

impl DiagramKind for UserJourney {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("journey")
    }
    fn display_name(&self) -> &'static str {
        "User Journey"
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
        &["journey"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "section"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["customer journey", "user experience", "ux"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "journey",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/userJourney.html"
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
    fn auto_layout(&self, model: &dyn DiagramModel, _opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<model::Journey>() {
            Some(j) => layout::layout(j),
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
        let j = model.as_any().downcast_ref::<model::Journey>()?;
        place::placement(j, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let j = model.as_any().downcast_ref::<model::Journey>()?;
        place::slot(j, geometry, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        let j = model.as_any().downcast_ref::<model::Journey>()?;
        place::indicator(j, geometry, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<model::Journey>() {
            Some(j) => place::behaviour(j, id),
            None => ElementBehaviour::NODE,
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Journey>() {
            Some(j) => scene::build_scene(j, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &UserJourney;

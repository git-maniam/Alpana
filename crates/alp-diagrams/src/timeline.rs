//! Timeline: header `timeline` with an optional direction (`LR`, the default, or `TD`).
//!
//! Official docs: <https://mermaid.js.org/syntax/timeline.html>
//!
//! Code lives in `timeline/`: `syntax` (lexical rules, checked against the pinned `mmdc`),
//! `parser` (lossless CST plus the model with every span), `model` and `model_impl`, `serialize`,
//! `edits` (model commands), `plan` and `plan_struct` (minimal text edits), `layout` (columns or
//! rows), `place` (drag, drop and slot gestures), `scene` and `palette`.
//!
//! Supported: `timeline`, `timeline LR` and `timeline TD` (any case; kept as written); `title`;
//! `section <name>` (sections group the periods that follow); a period with its events
//! (`2004 : Facebook : Google`); continuation lines (`: Flickr`) that add events to the previous
//! period, also after comments; `<br>` line breaks in every text (drawn as breaks); `%%`, `%` and
//! `#` comment lines (a `#` after a period starts a comment, as in Mermaid); `accTitle`,
//! `accDescr` and `accDescr { … }` (kept verbatim, written after the title); the config key
//! `timeline.disableMulticolor` (read from the effective config, edited in the frontmatter).
//! Text is free-form: periods cannot hold `#` or `:`, section names cannot hold `:`, events cannot
//! hold a colon followed by a space; periods cannot start with `title`, `section`, `timeline` or
//! `acc…` (the lexer would read the line as that statement), and the editor refuses such text.
//! Canvas (Structured, derived geometry): sections as a strip of headers over their periods,
//! periods as columns (rows with `TD`), events stacked under (or beside) their period, the time
//! axis and dashed connectors, `cScale0…11` colours (one colour per period without sections unless
//! `disableMulticolor`). Drop a palette section, period or event where it should go (the group
//! and position under the pointer decide); drag a section or period along the time axis to
//! reorder it, a period into another section, an event within or between periods; edit text in
//! place; delete. Each of these rewrites only the affected lines or the affected text of a line.
//! Inspector: section name; period text and an events list; event text; title, direction and
//! disable multicolor for the diagram.
//! The inspector edits `accTitle` and `accDescr` (the body is regenerated).
//! A `title`, `section` or accessibility statement may follow `timeline` on the header line (edits
//! to such a file rewrite the body with the statement on its own line).
//! Differences from Mermaid: the header line takes otherwise only the direction (`timeline TB`, which
//! Mermaid reads as a period named `TB` on the header line, is an error here); a bare `title`,
//! an event line that has only blanks after the colon, and a `section` without a name are
//! errors here (Mermaid swallows the next line or draws an empty event); a time period before
//! the first section is kept and drawn dashed, with a warning, because Mermaid does not draw it
//! when the diagram has sections; sections with the same name get a warning (Mermaid draws every
//! period of both under each). Mermaid rejects an event line before any period and `timeline` at
//! the start of a period line; both are errors here too.
//! Unsupported: styling through the canvas, `Connect` (a timeline has no links).
//! Edits that fall back to regenerating the body (the file stays correct, more lines change):
//! batches (a multi-select drag), moving or deleting a period whose continuation lines are not
//! next to it, changing the number of events through the inspector's events list, and anything
//! the post-edit check rejects. Regeneration writes four-space indentation, the first event on
//! the period line and each further event on its own line, and drops comments.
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
mod plan_struct;
mod scene;
mod serialize;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_canvas;
#[cfg(test)]
mod tests_edits;

/// The Timeline diagram type.
struct Timeline;

impl DiagramKind for Timeline {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("timeline")
    }
    fn display_name(&self) -> &'static str {
        "Timeline"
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
        &["timeline"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "section"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["history", "chronology", "milestones"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "timeline",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/timeline.html"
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
        match model.as_any().downcast_ref::<model::Timeline>() {
            Some(t) => layout::layout(t, opts.measurer),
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
        let t = model.as_any().downcast_ref::<model::Timeline>()?;
        place::placement(t, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let t = model.as_any().downcast_ref::<model::Timeline>()?;
        place::slot(t, geometry, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        let t = model.as_any().downcast_ref::<model::Timeline>()?;
        place::indicator(t, geometry, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<model::Timeline>() {
            Some(t) => place::behaviour(t, id),
            None => ElementBehaviour::NODE,
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Timeline>() {
            Some(t) => scene::build_scene(t, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Timeline;

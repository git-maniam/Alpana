//! Gantt: header `gantt`.
//!
//! Official docs: <https://mermaid.js.org/syntax/gantt.html>
//!
//! Code lives in `gantt/`: `parser` (lossless CST plus the model with every span, following
//! Mermaid 12.3's lexer), `model`, `compile` (a port of `ganttDb.js`: start and end dates,
//! `after`/`until`, excludes), `dates`, `dayfmt` and `axis` (the date engine: a dayjs subset,
//! durations, d3 time format and ticks, all in UTC), `serialize`, `edits` and `props` (model
//! commands), `drag` (start and end by dragging), `plan` (minimal text edits), `layout`
//! (a time axis, one row per task), `place` (drops, drags, resizes), `scene`, `palette`.
//!
//! Supported: `title`, `dateFormat` (dayjs tokens `YYYY YY M MM MMM MMMM D DD Do H HH h hh m mm
//! s ss S SS SSS A a Z ZZ X x Q`), `axisFormat` (d3 `%` directives), `tickInterval` (`1millisecond`
//! to `1month`), `weekday`, `weekend`, `excludes` and `includes` (`weekends`, weekday names,
//! dates), `todayMarker` (kept), `inclusiveEndDates`, `accTitle`/`accDescr` and `click` (kept
//! verbatim, never run), `section`, tasks `name :[tags,] [id,] [start,] end` with tags `done
//! active crit milestone vert`, a start that is a date or `after a b` (latest end), an end that
//! is a date, a duration (`ms s m h d w M y`, decimals allowed) or `until a b` (earliest start),
//! a task without a start that follows the previous one, `%` comment lines, `displayMode:
//! compact`, `topAxis`/`barHeight`/... from the config. Dates follow Mermaid's rules (see
//! `compile`), computed in UTC, so a diagram looks the same on every machine.
//!
//! Canvas (structured, derived geometry): a palette drop lands in the row under the point with
//! a start from the time under it; a bar drags horizontally to a new start (refused with a
//! reason when the start is `after X` or follows the previous task), its east edge resizes the
//! duration (or the end date), a vertical drag reorders or moves it to another section, a
//! section drags vertically, connecting two bars writes `after`, and every inspector field
//! edits one token. Edits change only the affected field or line.
//!
//! Unsupported: the `topAxis` statement (Mermaid 12.3 itself fails with "yy.TopAxis is not a
//! function"; the config key works), a live today line (the `todayMarker` statement is kept),
//! a date picker, `click` through the canvas, several statements on one line (`; B : b, 3d`
//! parses but its edits regenerate the body), `until` and `after` ids with characters outside
//! `[\w-]`, dates only `new Date()` understands beyond ISO, `Y/M/D`, `M/D/Y` and `Jan 5, 2014`,
//! and the time zone: Mermaid uses the browser's zone, this kind UTC.
//! Edits that fall back to regenerating the body (the file stays correct, more lines change):
//! batches that add or move, a moved block at the end of a file without a final line break,
//! and anything the post-edit check rejects. Regeneration writes the settings first.
//! Limits: input of at most 10 MB; exclusion scans stop after 200,000 days per task; ticks
//! stop at 10,000.
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ModelCommand};
use alp_core::layout::ElementBehaviour;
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

mod axis;
mod compile;
mod dates;
mod dayfmt;
mod drag;
mod edits;
mod layout;
mod model;
mod palette;
mod parser;
mod place;
mod plan;
mod props;
mod scene;
mod serialize;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

/// The Gantt diagram type.
struct Gantt;

impl DiagramKind for Gantt {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("gantt")
    }
    fn display_name(&self) -> &'static str {
        "Gantt"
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
        &["gantt"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["title", "dateFormat", "axisFormat", "tickInterval", "excludes", "includes", "todayMarker", "section", "weekday", "weekend", "inclusiveEndDates", "topAxis", "click", "after", "until"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["schedule", "project plan", "timeline"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "gantt",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/gantt.html"
    }
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        parser::parse(input)
    }
    fn plan_edits(&self, before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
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
        match model.as_any().downcast_ref::<model::Gantt>() {
            Some(g) => layout::layout(g).geom,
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
        let g = model.as_any().downcast_ref::<model::Gantt>()?;
        place::placement(g, &layout::layout(g), geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let g = model.as_any().downcast_ref::<model::Gantt>()?;
        place::slot_command(g, &layout::layout(g), cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        let g = model.as_any().downcast_ref::<model::Gantt>()?;
        place::slot_indicator(g, &layout::layout(g), moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<model::Gantt>() {
            Some(g) => place::behaviour(g, id),
            None => ElementBehaviour::NODE,
        }
    }
    fn build_scene(&self, model: &dyn DiagramModel, geometry: &Geometry, cx: &SceneContext<'_>) -> Scene {
        match model.as_any().downcast_ref::<model::Gantt>() {
            Some(g) => scene::build_scene(g, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Gantt;

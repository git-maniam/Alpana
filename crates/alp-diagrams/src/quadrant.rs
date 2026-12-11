//! Quadrant Chart: header `quadrantChart`.
//!
//! Official docs: <https://mermaid.js.org/syntax/quadrantChart.html>
//!
//! Supported: `quadrantChart` header, `title`, `x-axis` / `y-axis` (single or `a --> b`,
//! quoted or unquoted), `quadrant-1`..`quadrant-4`, data points `Name[:::class]: [x, y]` with
//! inline `radius`, `color`, `stroke-color`, `stroke-width`, `classDef`, `%%` comments,
//! `accTitle`/`accDescr`, and `quadrantChart` config keys & `themeVariables`.
//! Canvas (DataChart, derived geometry): 2×2 square plot area. Drop Dots (plain, large,
//! highlighted), Labels (title, x-axis, y-axis, quadrant label), or 2×2 Grid from the Palette.
//! Drag Dots to update `[x, y]` live (clamped `0.00..=1.00`); drag Dot resize handles to change
//! `radius`; double-click any label or Dot to edit text in-place.
//! Unsupported: `#` comments.
//! Limits: input of at most 10 MB; point coordinates in `0.0..=1.0`.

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

/// The Quadrant Chart diagram type.
struct Quadrant;

fn quadrant_of(m: &dyn DiagramModel) -> Option<&model::QuadrantChart> {
    m.as_any().downcast_ref::<model::QuadrantChart>()
}

impl DiagramKind for Quadrant {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("quadrant")
    }
    fn display_name(&self) -> &'static str {
        "Quadrant Chart"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["quadrantChart"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &[
            "title",
            "x-axis",
            "y-axis",
            "quadrant-1",
            "quadrant-2",
            "quadrant-3",
            "quadrant-4",
            "classDef",
        ]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["quadrant", "matrix", "priority matrix"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "quadrantChart",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/quadrantChart.html"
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
        palette::icon(icon_shape)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        palette::inspector()
    }
    fn derived_geometry(&self) -> bool {
        true
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        let Some(m) = quadrant_of(model) else {
            return Geometry::default();
        };
        layout::auto_layout(m, opts)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        layout::element_behaviour(model, id)
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        layout::placement_command(model, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        layout::slot_command(model, geometry, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        layout::slot_indicator(model, geometry, moving, at)
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        let Some(m) = quadrant_of(model) else {
            return Scene::new();
        };
        scene::build_scene(m, geometry, cx)
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Quadrant;

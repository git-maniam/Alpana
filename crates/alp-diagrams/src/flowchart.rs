//! Flowchart: header `flowchart`, `graph`.
//!
//! Official docs: <https://mermaid.js.org/syntax/flowchart.html>
//!
//! Parsing (`parser/`): lossless CST plus the semantic model with every source span recorded.
//!
//! Supported: headers `flowchart`, `graph`, `flowchart-elk` (deprecated, warns) with an optional
//! direction; every shape of Appendix A as classic delimiters or `id@{ shape: x, label: "..." }`
//! (aliases included); all edge operators (line styles, `<`/`o`/`x` markers, length variants),
//! pipe and inline labels, edge ids (`e1@-->`) and edge metadata (`e1@{ animate: true }`); `&`
//! fans and chains; `:::class` marks; `subgraph ... end` (nested, id, `[title]`, quoted title,
//! `direction`, `id@{ view: collapsed }`, generated `subGraphN` ids); `classDef`, `class`,
//! `style`, `linkStyle` (default or indices, `interpolate`), `click` (recorded, never executed),
//! `accTitle`/`accDescr` (line and block form), `%%` comments and `;` terminators.
//! Unterminated subgraphs, quotes, brackets and `@{` blocks, stray `end` and unknown statements
//! are reported with a span and kept verbatim (`Passthrough`, an `ERROR` CST node).
//! Limits: input of at most 10 MB, subgraph nesting of at most 1,000.
//! Unsupported: `style`/`class` targets other than ids (no ranges), multi-line `click` forms.
use alp_core::kind::Template;
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, InspectorSchema,
    LayoutOptions, Palette, ParseInput, ParseOutcome, SceneContext, Since, SyntaxStatus,
    TextMeasurerRef,
};
use alp_core::model::{DiagramModel, ModelCommand};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_render::Scene;
use alp_mermaid_common::KindDefaults;

mod edge_draw;
mod edits;
mod icons;
mod labels;
mod layout;
mod lexer;
mod model;
mod palette;
mod parser;
mod plan;
mod scene;
mod serialize;
mod shape_paths;
mod shape_paths_extra;
mod shapes;
mod style;
#[cfg(test)]
mod tests;

/// The Flowchart diagram type.
struct Flowchart;

impl DiagramKind for Flowchart {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("flowchart")
    }
    fn display_name(&self) -> &'static str {
        "Flowchart"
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
        &["flowchart", "graph"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["process", "flow"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "flowchart",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/flowchart.html"
    }
    fn grid_capable(&self) -> bool {
        true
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
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<model::Flowchart>() {
            Some(f) => layout::auto_layout(f, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(f) = model.as_any().downcast_ref::<model::Flowchart>() {
            layout::reroute(f, geometry, measurer);
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Flowchart>() {
            Some(f) => scene::build_scene(f, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Flowchart;

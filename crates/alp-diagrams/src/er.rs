//! Entity Relationship: header `erDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/entityRelationshipDiagram.html>
//!
//! Code lives in `er/`: `parser` (lossless CST plus the model with every span), `stmt` and
//! `attr` (statement and attribute grammar), `serialize`, `edits` (model commands), `plan` and
//! `plan_props` (minimal text edits), `layout`, `scene`, `palette` and `icons`.
//!
//! Supported: entities (names, quoted names, `NAME["alias"]` display names, `:::class` marks),
//! attribute blocks (`type name PK, FK, UK "comment"`; generic types such as `List~int~`,
//! trailing `?`), relationships with every symbolic cardinality (`||`, `|o`, `o|`, `}|`, `|{`,
//! `}o`, `o{`) and both line styles (`--` identifying, `..` non-identifying), the word forms
//! (`one or zero`, `1+`, `many(0)`, `only one`, `to`, `optionally to`, ...) which are kept as
//! written, the mandatory relationship label (quoted or bare), `subgraph id [title] ... end`
//! (nested, with `direction`), relationships to a subgraph, `direction TB|BT|RL|LR`, `classDef`,
//! `class`, `style`, `accTitle`/`accDescr` (kept verbatim), `%%` comment lines.
//! Canvas: add and remove entities and subgraphs, rename, alias, edit attributes (one line per
//! attribute), connect with a chosen cardinality, change a relationship's label, cardinality
//! and line style, reconnect an end, direction of the diagram and of a subgraph. Each of these
//! rewrites only the affected lines.
//! Unsupported: the `u` (md-parent) cardinality (reported as an error), markdown or backtick
//! attribute names, `style` with several ids, trailing `%%` comments and `;` separators (Mermaid
//! itself rejects them), editing the classes of an element through the canvas.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): reparenting, removing a subgraph but keeping its members, batches, reordering,
//! class edits and attribute edits on an entity declared in two blocks.
//! Deferred UI: editing attribute rows in place on the canvas, clicking a marker to cycle the
//! cardinality, a modifier click to toggle identifying. The inspector covers all three.
//! Limits: input of at most 10 MB, subgraph nesting of at most 1,000, text of at most 4,096
//! bytes per name or label.
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ModelCommand};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, InspectorSchema,
    LayoutOptions, Palette, ParseInput, ParseOutcome, SceneContext, Since, SyntaxStatus,
    TextMeasurerRef,
};
use alp_mermaid_common::KindDefaults;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_render::Scene;

mod attr;
mod edits;
mod import;
mod icons;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod plan_props;
mod scene;
mod serialize;
mod stmt;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

/// The Entity Relationship diagram type.
struct ErKind;

impl DiagramKind for ErKind {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("er")
    }
    fn display_name(&self) -> &'static str {
        "Entity Relationship"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn import_graph(&self, g: &alp_core::ImportGraph) -> Option<String> {
        Some(import::er_text(g))
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::SoftwareDesign
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["erDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["classDef", "class", "style", "direction", "subgraph", "end"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["erd", "database", "schema", "entities"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "er",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/entityRelationshipDiagram.html"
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
        match model.as_any().downcast_ref::<model::Er>() {
            Some(er) => layout::auto_layout(er, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(er) = model.as_any().downcast_ref::<model::Er>() {
            layout::reroute(er, geometry, measurer);
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Er>() {
            Some(er) => scene::build_scene(er, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &ErKind;

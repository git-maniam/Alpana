//! Use Case: header `usecase-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/usecase.html>
//!
//! Supported: actors (`actor A`, lists `actor A, B`, `actor A --> B`; `@{ type: normal | hollow |
//! awesome, icon, business }`), use cases (`Id`, `Id("label")`, `Id["label"]` rectangle, string
//! ids such as `"Reset password"`, `<<stereotype>>`, `:::class`), system boundaries
//! (`systemBoundary Id["Title"]@{ type: rect | package }` ... `end`), every relationship
//! operator (`-->`, `--`, `--o`, `--x`, `o--`, `x--`, `<--`, labelled forms, `---->` lengths,
//! `--|>` generalization, `..> : include` and `: extend`), edge ids with `@{ animate | animation }`,
//! `note for`, `json Id@{ ... }` tables, `classDef`, `class`, `style`, `direction`,
//! `accTitle`/`accDescr`, and `Id@{ ... }` assignment statements. Repeated declarations of one
//! id merge, as in Mermaid.
//!
//! Parsing (`parser/`): lossless CST plus the semantic model; a statement that does not parse
//! becomes one `ERROR` node with a diagnostic. Limits: input of at most 10 MB.
//!
//! Actor looks: `normal`, `hollow`, `awesome` (solid body), `business` (slash through the head) and
//! `icon` (drawn from a bundled icon pack when the code resolves; Mermaid's Font Awesome codes
//! such as `fa:user` are not bundled, so those keep the stick figure).
//! Unsupported: edge
//! animation is kept as data and not drawn; `colorScheme: rotate` is not applied; `Reparent`
//! and removing a boundary but keeping its members fall back to canonical regeneration.
//! Deviation: a second `systemBoundary` with the same id is an error (Mermaid merges them).
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ModelCommand};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, InspectorSchema,
    LayoutOptions, Palette, ParseInput, ParseOutcome, SceneContext, Since, SyntaxStatus,
    TextMeasurerRef,
};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;

mod doc;
mod draw;
mod edits;
mod icons;
mod json;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod plan_remove;
mod scene;
mod serialize;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_model;
#[cfg(test)]
mod tests_plan;

/// The Use Case diagram type.
struct Usecase;

impl DiagramKind for Usecase {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("usecase")
    }
    fn display_name(&self) -> &'static str {
        "Use Case"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::SoftwareDesign
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["usecase-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &[
            "actor",
            "systemBoundary",
            "end",
            "direction",
            "note",
            "for",
            "json",
            "classDef",
            "class",
            "style",
            "include",
            "extend",
        ]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["use case", "actors", "uml"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "usecase",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::new(12, 0, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/usecase.html"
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
        match model.as_any().downcast_ref::<doc::Usecase>() {
            Some(u) => layout::auto_layout(u, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(u) = model.as_any().downcast_ref::<doc::Usecase>() {
            layout::reroute(u, geometry, measurer);
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<doc::Usecase>() {
            Some(u) => scene::build_scene(u, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Usecase;

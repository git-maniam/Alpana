//! Requirement: header `requirementDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/requirementDiagram.html>
//!
//! Code lives in `requirement/`: `syntax` (words and the value grammar), `parser` (lossless CST
//! plus the model with every span), `model`, `serialize`, `edits` (model commands), `plan`
//! (minimal text edits), `layout`, `scene` and `palette` (palette, inspector, templates, icons).
//! The kind is a folder, not one file, because it passed ADR-0007's 1,500-line mark.
//!
//! Supported: the six requirement blocks (`requirement`, `functionalRequirement`,
//! `interfaceRequirement`, `performanceRequirement`, `physicalRequirement`, `designConstraint`)
//! with `id`, `text` (bare, quoted or markdown), `risk` and `verifymethod`; `element` blocks with
//! `type` and `docref`; names bare or quoted; `:::class` marks; relations in both spellings
//! (`a - satisfies -> b`, `b <- satisfies - a`) with the seven relation words; `direction
//! TB|BT|LR|RL`; `classDef`, `class`, `style`; `accTitle`/`accDescr` (kept verbatim); `%%` and `#`
//! comment lines. Keywords and field names are case-insensitive and keep the source's spelling;
//! new values are written in lower case. The grammar is the one of the pinned `mmdc`: bare
//! values may not hold `{ < > - = , :` or start with a keyword, a field value runs to the end of
//! the line, a relation must name declared blocks (`undeclared-name`), and blanks after a `{`
//! are an error (`trailing-space`).
//! Canvas: add and remove requirements and elements, rename (every mention), change the type, id,
//! text, risk, verify method, docref, the relation word and its spelling (forward or backward),
//! connect, reconnect and change the diagram direction. Each of these rewrites only the affected
//! lines.
//! Unsupported: `style` and `class` with quoted names or several ids in `style`, the class mark
//! on relation ends (Mermaid rejects it), `cssClass`, one-line blocks (Mermaid rejects them), and
//! values with a `"` inside.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): class marks, batches, reordering, and renaming a block that `class` or `style`
//! statements name with a name that needs quotes.
//! Deferred UI: coloured risk badges (the risk is an outlined pill in the box text colour),
//! inline field editing in the box; the inspector covers every field.
//! Limits: input of at most 10 MB, 4,096 bytes per name or value.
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

mod edits;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod scene;
mod serialize;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

/// The Requirement diagram type.
struct Requirement;

impl DiagramKind for Requirement {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("requirement")
    }
    fn display_name(&self) -> &'static str {
        "Requirement"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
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
        &["requirementDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["requirement", "functionalRequirement", "interfaceRequirement", "performanceRequirement", "physicalRequirement", "designConstraint", "element", "id", "text", "risk", "verifymethod", "type", "docref"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["requirements", "sysml"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "requirement",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/requirementDiagram.html"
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
        palette::icon_scene(icon_shape)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        palette::inspector_schema()
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<model::Requirement>() {
            Some(m) => layout::auto_layout(m, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(m) = model.as_any().downcast_ref::<model::Requirement>() {
            layout::reroute(m, geometry, measurer);
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::Requirement>() {
            Some(m) => scene::build_scene(m, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Requirement;

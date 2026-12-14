//! State: header `stateDiagram-v2`, `stateDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/stateDiagram.html>
//!
//! Parsing (`state/`): a lossless CST plus a statement tree. Every statement keeps its source
//! span; the states, their homes and the elements are derived from the tree (`derive.rs`). The
//! canonical text keeps the statement order, because in Mermaid a state belongs to the last
//! composite that mentions it.
//!
//! Supported: both headers (keywords are case-insensitive); `[*]` as start (source) and end
//! (target), one of each per level and per concurrency region; transitions with labels, chains of
//! several statements on one line; `Id : description` (repeated descriptions join into one
//! multi-line label), `state "description" as Id`, `state Id`; stereotypes `<<choice>>`,
//! `<<fork>>`, `<<join>>` (and `[[...]]`); composite states `state Id { ... }` (nested, with
//! their own `direction`); concurrency regions separated by `--`; notes `note left|right of Id`
//! in the single-line and the `end note` block form; `direction`; `classDef`, `class`, `style`
//! and `Id:::class`; `accTitle`/`accDescr` (line and block form); `%%` and `#` comments and `;`
//! separators. Every command of the editor (add, remove, rename, label, kind, classes, move into
//! or out of a composite, connect, reconnect, add or remove a region) maps to minimal text edits.
//! Unmodelled but well-formed statements (`click`, `hide empty description`, `scale`, floating
//! notes) and unknown statements are reported where they are wrong and kept verbatim
//! (`Passthrough`, an `ERROR` CST node). Click targets are never executed.
//! Limits: input of at most 10 MB, composite nesting of at most 1,000.
//! Unsupported: states mentioned in several composites are drawn in the last one; a trailing
//! `--` with nothing after it is an error (Mermaid fails on it too); descriptions and note lines
//! cannot contain `;` or `::`; the v1 look of `stateDiagram` is drawn like v2.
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

mod derive;
mod edits;
mod import;
mod edits_ops;
mod icons;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod plan_edit;
mod scene;
mod serialize;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_plan;

/// The State diagram type.
struct State;

impl DiagramKind for State {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("state")
    }
    fn display_name(&self) -> &'static str {
        "State"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn import_graph(&self, g: &alp_core::ImportGraph) -> Option<String> {
        Some(import::state_text(g))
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
        &["stateDiagram-v2", "stateDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["state", "note", "direction", "classDef", "class", "style", "click", "end"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["state machine", "fsm", "statechart"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "state",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/stateDiagram.html"
    }
    fn grid_capable(&self) -> bool {
        true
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
        icons::icon_scene(icon_shape)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        palette::inspector_schema()
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<model::StateDiagram>() {
            Some(m) => layout::auto_layout(m, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(&self, model: &dyn DiagramModel, geometry: &mut Geometry, measurer: TextMeasurerRef<'_>) {
        if let Some(m) = model.as_any().downcast_ref::<model::StateDiagram>() {
            layout::reroute(m, geometry, measurer);
        }
    }
    fn build_scene(&self, model: &dyn DiagramModel, geometry: &Geometry, cx: &SceneContext<'_>) -> Scene {
        match model.as_any().downcast_ref::<model::StateDiagram>() {
            Some(m) => scene::build_scene(m, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &State;

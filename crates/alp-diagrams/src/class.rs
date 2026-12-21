//! Class: header `classDiagram`, `classDiagram-v2`.
//!
//! Official docs: <https://mermaid.js.org/syntax/classDiagram.html>
//!
//! Parsing (`class/parser.rs`, `class/stmt.rs`): lossless CST plus the semantic model with the
//! source spans of every part of a statement.
//!
//! Supported:
//! - headers `classDiagram` and `classDiagram-v2` (kept as written) and `direction`;
//! - class declarations `class X`, `X["label"]`, `X~T~` (nested generics kept raw), `X:::c`, an
//!   inline `<<annotation>>`, and the block `class X { ... }` with one member per line (also on one
//!   line, `class X { +a }`); ids may be written in backticks and may contain `-` and `.`;
//! - `X : member` lines, the standalone `<<Interface>> X`, and members with visibility, return
//!   types, and generics (`List~int~` is drawn `List<int>`);
//! - relations `["card"] [left]--|..[right] ["card"] : label` with every end (`<|`, `|>`, `*`,
//!   `o`, `<`, `>`, `()`), two-way operators and lollipops;
//! - `namespace N { }`, `N["Label"]` and nesting (by syntax, and by dotted names when the
//!   parent namespace is declared);
//! - notes `note "t"` and `note for X "t"`;
//! - `link`, `callback` and `click` (both forms), recorded and never executed;
//! - `classDef`, `cssClass "A,B" c`, `style` and `:::` (drawn with the CSS subset), `accTitle`
//!   and `accDescr` (kept verbatim), and `%%` comments on their own line.
//!
//! The palette offers classifiers (Class, Interface, Abstract, Enumeration, Service), Namespace,
//! Note, Note for class and the nine relation styles. A new namespace starts with one class,
//! because Mermaid rejects an empty namespace; an emptied namespace disappears.
//!
//! Where Mermaid 12.3.0 (checked with `mmdc`) is stricter than the docs, the parser reports the
//! same error: `class A,B c` (use `cssClass`), `A:::c` outside a `class` statement, `;` as a
//! separator, a comment after a statement, a second `:` in a label or member, relations inside a
//! namespace, an empty namespace and `click A "url"`.
//!
//! The inspector edits members as a table (add, remove, move up and down).
//! Select a class and drag one of its member rows to reorder it within its compartment
//! (attributes stay among attributes, methods among methods); a drop writes the `members` list.
//! Unsupported: inline "+ member" on the canvas, dragging a member to another class,
//! italic and underline for `*` and `$` classifiers, `hideEmptyMembersBox`, the compact drawing
//! of `hierarchicalNamespaces: false`, markdown inside members, and minimal text edits for
//! `Reparent`, `Batch` and the `classes` field (they regenerate the body).
//! Limits: input of at most 10 MB, namespace nesting of at most 1,000.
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

mod edits;
mod import;
mod layout;
mod lex;
mod model;
mod palette;
mod parser;
mod plan;
mod plan_members;
mod plan_ops;
mod props;
mod rows;
mod scene;
mod serialize;
mod stmt;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod tests;

/// The Class diagram type.
struct Class;

impl DiagramKind for Class {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("class")
    }
    fn display_name(&self) -> &'static str {
        "Class"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn import_graph(&self, g: &alp_core::ImportGraph) -> Option<String> {
        Some(import::class_text(g))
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
        &["classDiagram", "classDiagram-v2"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["class", "namespace", "note", "direction", "classDef", "cssClass", "click", "link", "callback", "style"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["uml", "class diagram", "objects"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "class",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/classDiagram.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        parser::parse(input)
    }
    fn templates(&self) -> &'static [Template] {
        palette::templates()
    }
    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        plan::plan(before, cst, cmd)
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
        match model.as_any().downcast_ref::<model::ClassDiagram>() {
            Some(d) => layout::auto_layout(d, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(d) = model.as_any().downcast_ref::<model::ClassDiagram>() {
            layout::reroute(d, geometry, measurer);
        }
    }
    fn member_rows(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        id: alp_core::ElementId,
        measurer: TextMeasurerRef<'_>,
    ) -> Vec<(kurbo::Rect, u32)> {
        match model.as_any().downcast_ref::<model::ClassDiagram>() {
            Some(d) => rows::member_rows(d, geometry, id, measurer),
            None => Vec::new(),
        }
    }
    fn move_row(
        &self,
        model: &dyn DiagramModel,
        id: alp_core::ElementId,
        from: usize,
        to: usize,
    ) -> Option<ModelCommand> {
        rows::move_row(model.as_any().downcast_ref::<model::ClassDiagram>()?, id, from, to)
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<model::ClassDiagram>() {
            Some(d) => scene::build_scene(d, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Class;

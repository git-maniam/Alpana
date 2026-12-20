//! ZenUML: header `zenuml`.
//!
//! Official docs: <https://mermaid.js.org/syntax/zenuml.html>
//!
//! ZenUML is a different syntax for sequence diagrams and an external plug-in
//! (`@mermaid-js/mermaid-zenuml`): the Diagram inspector carries the note that it renders only
//! where the plug-in is registered. It shares its drawing with Sequence through
//! `alp_render::lifeline` and imports nothing from it (ADR-0007).
//!
//! Code lives in `zenuml/`: `syntax` (names, scanning), `parser` and `stmt` (lossless CST plus
//! the model), `model` and `model_impl`, `serialize`, `edits` and `edits_cmd` (model commands),
//! `plan` (minimal text edits), `layout`, `scene`, `place` (what canvas gestures mean) and
//! `palette`.
//!
//! Supported: `title`; participants (`@Annotator` of any name, `<<stereotype>>`, a width, `as`
//! alias, `#colour`), declared before the first message; sync messages
//! `[T x =] [From->]To.method(args) [{ ... }]` (a method may be a chain or a string; a bare
//! `method()` is a call on the sender); async messages `[From->]To: text`, with `@return` or
//! `@reply` in front; `[T x =] new Name(args) [{ ... }]`; `return expr`; `if`, `else if`,
//! `else`, `while`, `for`, `forEach`, `loop`, `critical`, `section`, `opt`, `par`, `try`,
//! `catch`, `finally` blocks, nested up to the shared depth cap; `//` and `%%` comment lines and
//! a trailing `//` comment (comments are trivia: they stay where they are and move with the
//! statement below them); `;` after a statement. Expressions, arguments and conditions are opaque
//! text between balanced parentheses, so they round trip byte for byte. A statement without a
//! sender is sent by the receiver of the block it is in, or by the implicit starter at the top
//! level (drawn as a headerless lifeline, as ZenUML does). Canvas: every position is computed
//! (`derived_geometry`), so the sidecar keeps the camera only. Drop a participant between two
//! lifelines, a message by connecting two lifelines (the row comes from the release point; a
//! row inside a block nests the message in it), a block or `return` at a row, a branch inside an
//! `if` or `try`; drag a message or block up and down to reorder it, also into another block;
//! edit the text, the ends and the assigned variable in the inspector. Each of these rewrites
//! only the statements it touches.
//! The inspector edits a participant's `<<stereotype>>` and width and the type of an assigned
//! variable (`String a = A.m()`).
//! Unsupported: re-nesting by drag into a message that has no block yet, markdown in comments,
//! comment elements, `group`, `ref`, dividers (`====`), several statements on one line, a
//! `{` on the line after its statement, `}` and `else` on separate lines, an `if` not followed
//! by its parentheses, expressions as anything but opaque text, activation bars for calls
//! without a block, moving the head participants by drag (arrange them in the code).
//! Messages end on the edge of the activation bar facing the other end (the bar a call with a
//! block opens counts for its receiver), nested bars included; self-calls stay on the lifeline.
//! This is scene only: the routes, hit testing and end drag still use the lifeline centre, a gap
//! of at most a few points.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): a statement on a shared line, an edit whose text the post-edit check rejects. The
//! first rename, alias or annotator change of a participant that is only named in messages
//! writes a declaration line for it and for every participant before it (the layout order is
//! the order of first mention).
//! Deviations from ZenUML: a participant line with an annotator, an alias or a width after the
//! first message is an error here (ZenUML rejects the annotator form, and the others read as
//! calls); a bare name after the first message is a call on its sender, as in ZenUML.
//! Oracle: `mmdc` registers the ZenUML plug-in but draws syntax errors into the SVG instead of
//! failing, so `INVALID` is empty and the self-check in `zenuml/tests.rs` (canonical output of
//! every corpus file parses again with zero diagnostics and the same elements) stands in.
//! Limits: input of at most 10 MB, block nesting of at most 1,000.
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
mod edits_cmd;
mod layout;
mod model;
mod model_impl;
mod palette;
mod parser;
mod place;
mod plan;
mod scene;
mod serialize;
mod stmt;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_canvas;
#[cfg(test)]
mod tests_edits;

use model::Zenuml;

/// The ZenUML diagram type.
struct ZenumlKind;

impl DiagramKind for ZenumlKind {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("zenuml")
    }
    fn display_name(&self) -> &'static str {
        "ZenUML"
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::SoftwareDesign
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::Structured
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["zenuml"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &[
            "title", "as", "new", "return", "if", "else", "while", "for", "forEach", "loop", "opt",
            "par", "try", "catch", "finally", "critical", "section",
        ]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["zen uml", "sequence"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "zenuml",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/zenuml.html"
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
        match model.as_any().downcast_ref::<Zenuml>() {
            Some(m) => layout::auto_layout(m, opts.measurer),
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
        place::placement_command(model.as_any().downcast_ref::<Zenuml>()?, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        place::slot_command(model.as_any().downcast_ref::<Zenuml>()?, geometry, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        place::indicator(model.as_any().downcast_ref::<Zenuml>()?, geometry, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<Zenuml>() {
            Some(m) => place::behaviour(m, id),
            None => ElementBehaviour::NODE,
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<Zenuml>() {
            Some(m) => scene::build_scene(m, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &ZenumlKind;

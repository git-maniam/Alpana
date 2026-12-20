//! Sequence: header `sequenceDiagram`.
//!
//! Official docs: <https://mermaid.js.org/syntax/sequenceDiagram.html>
//!
//! Code lives in `sequence/`: `syntax` (words, the arrow table, entity-aware statement ends),
//! `parser`, `stmt` and `stmt_msg` (lossless CST plus the model with every span), `model` and
//! `model_impl`, `serialize`, `edits`, `edits_cmd` and `edit_ops` (model commands), `plan`
//! (minimal text edits), `layout`, `scene`, `place` (what canvas gestures mean) and `palette`.
//! The kind is a folder because it passed ADR-0007's 1,500-line mark.
//!
//! Supported: `participant` and `actor` with `as` aliases and `@{ "type": … }` (boundary, control,
//! entity, database, collections, queue; the JSON `alias` too); ids with spaces; `create` and
//! `destroy`; `box [colour] [label]` (a CSS colour first word is the colour); every arrow of
//! Appendix B.2 (`->`, `-->`, `->>`, `-->>`, `<<->>`, `<<-->>`, `-x`, `--x`, `-)`, `--)`, the half
//! and stick arrows and their reverses); `+` / `-` activation after the arrow; `()` central
//! connections; `activate` / `deactivate`; `Note left of|right of|over`; `loop`, `alt`/`else`,
//! `opt`, `par`/`and`, `par_over`, `critical`/`option`, `break` and `rect`, nested up to the
//! shared depth cap; `autonumber [start [step]]` and `autonumber off`; `title`, `accTitle`,
//! `accDescr`, `link`, `links`, `properties` and `details` (kept as written, `link` and `links`
//! never followed); `%%` comment lines and `#` comments; entity codes; `;` as a statement
//! separator. Keywords are case insensitive. Participants are ordered by first mention, as
//! Mermaid does, and a later declaration updates the alias and type of an earlier mention.
//! Canvas: every position is computed (`derived_geometry`), so the sidecar keeps the camera only.
//! Drop a participant between two lifelines, a message by connecting two lifelines (the row comes
//! from the release point), a note beside a lifeline (side from the drop point), a fragment at a
//! row and a branch inside a fragment; drag a participant sideways to reorder, a message or
//! fragment up and down, a note anywhere (its side and lifelines follow), the bottom edge of a
//! fragment to enclose rows; drag a message end onto another lifeline; edit the text, arrow,
//! activation and central connections in the inspector. Each of these rewrites only the
//! statements it touches. The Statements palette section adds `autonumber` and `title` (once
//! each, at the top), `link`, and `create`/`destroy` together with the message they need.
//! Select rows and press ⌥⌘L to surround them with a `loop` (a selected fragment is taken whole;
//! a selection that cuts a fragment in half is refused); change the type in the inspector.
//! Drag a participant into another box's frame to join it, or out of its frame to leave it (the
//! last member of a box cannot leave; a box's members stay together).
//! Unsupported: a box inside a fragment (Mermaid
//! draws it broken), editing the text of `autonumber`, `title` and `link` on the canvas,
//! moving a branch on its own, moving the message that follows a `create` or
//! `destroy`, math (`$$ … $$`) and markdown in text (drawn as written), `mirrorActors`, `wrap`
//! and every other `sequence` config key (the layout ignores them).
//! Messages end on the edge of the activation bar facing the other end (`+` counts the bar it
//! opens, `-` the bar it closes), nested bars included; self-messages and `()` ends stay on the
//! lifeline. This is scene only: the routes, hit testing and end drag still use the lifeline
//! centre, a gap of at most a few points.
//! Edits that fall back to regenerating the body (the file is still correct, only more lines
//! change): reordering or regrouping participants in a diagram with a box, or with several
//! `;`-joined statements on a line, and anything the post-edit check rejects. The first reorder of a diagram
//! whose participants are only named in messages writes a `participant` line for each at the top
//! (the spec's "explicit lines at the top").
//! Deviations from Mermaid: `deactivate` or `-` of an inactive participant is a warning (the
//! canvas stays editable; Mermaid refuses to draw it); a trailing `%%` comment after a
//! statement other than `end` and `autonumber` is part of its text, as in Mermaid.
//! Limits: input of at most 10 MB, fragment nesting of at most 1,000.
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

mod edit_ops;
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
mod stmt_msg;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_canvas;
#[cfg(test)]
mod tests_edits;

use model::Sequence;

/// The Sequence diagram type.
struct SequenceKind;

impl DiagramKind for SequenceKind {
    fn surround_item(&self) -> Option<&'static str> {
        Some("frag:loop")
    }

    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("sequence")
    }
    fn display_name(&self) -> &'static str {
        "Sequence"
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
        &["sequenceDiagram"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["participant", "actor", "create", "destroy", "autonumber", "activate", "deactivate", "Note", "loop", "alt", "else", "opt", "par", "and", "critical", "option", "break", "rect", "box", "end", "links", "link"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["sequence diagram", "interaction", "messages"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "sequence",
            theme: "redux-color",
            look: "neo",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/sequenceDiagram.html"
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
        match model.as_any().downcast_ref::<Sequence>() {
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
        place::placement_command(model.as_any().downcast_ref::<Sequence>()?, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        place::slot_command(model.as_any().downcast_ref::<Sequence>()?, geometry, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        place::indicator(model.as_any().downcast_ref::<Sequence>()?, geometry, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        match model.as_any().downcast_ref::<Sequence>() {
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
        match model.as_any().downcast_ref::<Sequence>() {
            Some(m) => scene::build_scene(m, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &SequenceKind;

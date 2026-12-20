//! GitGraph: header `gitGraph`.
//!
//! Official docs: <https://mermaid.js.org/syntax/gitgraph.html>
//!
//! Code lives in `gitgraph/`: `syntax` (the statement grammar, checked against Mermaid 12.3),
//! `parser` (lossless CST plus the statement list with every span), `model` and `model_impl`,
//! `replay` (Mermaid's branch pointer and commit table run over the statements, with its
//! errors as diagnostics), `serialize`, `edits` and `insert` (model commands), `plan` (minimal
//! text edits by comparing statement lists), `layout` (lanes and columns), `scene`, `slots`
//! (the structured-canvas hooks) and `palette` (palette, inspector, templates, icons). The kind
//! is a folder because it passed ADR-0007's 1,500-line mark.
//!
//! Supported: every header form (`gitGraph`, `gitGraph:`, `gitGraph LR:`, `TB:`, `BT:`, kept as
//! written); `commit` with `id`, `msg`, `type` (NORMAL, REVERSE, HIGHLIGHT) and any number of
//! `tag`; `branch name [order: n]`; `checkout` and `switch`; `merge name` with `id`, `tag`,
//! `type`; `cherry-pick id: "…" [parent: "…"] [tag: "…"]`; branch names bare or quoted; strings in
//! single or double quotes; `%%` comments (own line or trailing), `title`, `accTitle`,
//! `accDescr` (kept in place). Config: `mainBranchName`, `mainBranchOrder`, `parallelCommits`,
//! `showBranches`, `showCommitLabel`. The replay reports Mermaid's errors (`unknown-branch`,
//! `branch-exists`, `merge-self`, `merge-no-commits`, `merge-unknown-branch`,
//! `merge-same-head`, `merge-duplicate-id`, `cherry-pick-*`) as errors and repeated commit ids as
//! a warning.
//!
//! Geometry is derived: branches are lanes (rows for LR, columns for TB and BT, in Mermaid's
//! branch order) and commits are dots in time order, or one column after their parent with
//! `parallelCommits`. Canvas: drop a commit, highlight, reverse or tagged commit on a lane (a
//! `checkout` goes before it and after it when the next statement needs the old branch); drop a
//! branch on a lane to fork there; drag from a commit onto a lane to merge (default) or
//! cherry-pick, as the Merge and Cherry-pick connectors say; drag a dot along its lane to
//! reorder or onto another lane to move it; rename a branch (every mention follows) or a
//! commit id (cherry-picks follow); change type, tag, message and order in the inspector;
//! delete a commit, merge or cherry-pick, or a branch with everything made on it. Every edit is
//! replayed: one that would make Mermaid refuse the diagram (a reorder that puts a commit before
//! its branch exists, a delete that a cherry-pick depends on) is refused with the reason.
//! Each of these rewrites only the affected lines.
//!
//! Drag a lane across the stack to reorder it: the branches get `order:` numbers that give the
//! new sequence (the main branch stays first).
//! Unsupported: drag-to-empty-space to create a branch (use the Branch palette item), rotated commit labels (labels are drawn
//! upright), `msg` is kept and editable but Mermaid does not draw it, `theme` variables for
//! single branches.
//! Edits that fall back to regenerating the body (the file is still correct; trailing
//! comments are kept, blank lines and the original quote style of new attributes are not):
//! a statement that shares its line with the header or another statement, and anything the
//! post-edit check rejects.
//! Limits: input of at most 10 MB, strings and names of at most 4,096 bytes.
use alp_core::kind::Template;
use alp_core::layout::ElementBehaviour;
use alp_core::kind::{ParseInput, ParseOutcome};
use alp_core::model::{DiagramModel, ModelCommand};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, ElementId, GalleryCategory,
    Geometry, InspectorSchema, LayoutOptions, Palette, SceneContext, Since, SyntaxStatus,
    TextMeasurerRef,
};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};

mod edits;
mod insert;
mod layout;
mod model;
mod model_impl;
mod palette;
mod parser;
mod plan;
mod replay;
mod scene;
mod serialize;
mod slots;
mod syntax;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edits;

use model::GitGraph;

fn graph(model: &dyn DiagramModel) -> Option<&GitGraph> {
    model.as_any().downcast_ref::<GitGraph>()
}

/// The GitGraph diagram type.
struct Gitgraph;

impl DiagramKind for Gitgraph {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("gitgraph")
    }
    fn display_name(&self) -> &'static str {
        "GitGraph"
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
        &["gitGraph"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["commit", "branch", "checkout", "switch", "merge", "cherry-pick", "id", "msg", "tag", "type", "order", "parent"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["git", "branches", "commits"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "gitGraph",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/gitgraph.html"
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
    fn auto_layout(&self, model: &dyn DiagramModel, _opts: &LayoutOptions<'_>) -> Geometry {
        graph(model).map_or_else(Geometry::default, layout::auto_layout)
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        slots::placement_command(graph(model)?, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        slots::slot_command(graph(model)?, cmd, at)
    }
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        slots::slot_indicator(graph(model)?, moving, at)
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        graph(model).map_or_else(ElementBehaviour::default, |m| slots::element_behaviour(m, id))
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        graph(model).map_or_else(Scene::new, |m| scene::build_scene(m, geometry, cx))
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Gitgraph;

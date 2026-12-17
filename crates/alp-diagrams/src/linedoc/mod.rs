//! Shared engine for line-oriented Mermaid kinds (one statement per line, optional indentation).
//!
//! A kind (pie, treemap, mindmap, …) supplies a [`Grammar`]: how one line parses into an item,
//! how an item prints, and what the canvas shows. This module supplies everything else: the
//! lossless parse (each statement keeps its source span), the `DiagramModel` implementation, the
//! command semantics (add, remove, set, reorder, reparent), the minimal-edit planner (only the
//! affected lines change; every other byte is kept) and the `DiagramKind` adapter.
//!
//! This is shared code, not a kind: it never names a concrete diagram type.

mod model;
mod parse;
mod plan;
#[cfg(test)]
pub mod testing;
pub mod tree;
pub mod ui;

pub use model::{Entry, LineModel};

use alp_core::kind::Template;
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{DiagramModel, ModelCommand, PropValue};
use alp_core::schema::{InspectorSchema, Palette};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, ElementId, GalleryCategory, ParseInput,
    ParseOutcome, Since, SyntaxStatus, TextMeasurerRef,
};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};
use std::marker::PhantomData;

/// A string newtype used by scene builders for optional captions.
pub struct PropValueExt(pub String);

/// A part of a statement that is an element of its own (one point of a series).
pub struct PartInfo {
    /// Element kind of the part.
    pub kind: &'static str,
    /// Its label.
    pub label: String,
}

/// One parsed statement.
pub trait LineItem: Clone + PartialEq + std::fmt::Debug + Send + Sync + 'static {
    /// Element kind string (`"slice"`, `"node"`, …).
    fn kind(&self) -> &'static str;
    /// True for the header statement (`pie showData`): printed unindented, never deleted.
    fn is_header(&self) -> bool {
        false
    }
    /// True for a closing brace: printed one level shallower than its depth (which keeps it in
    /// the subtree of the statement that opened the block).
    fn outdent(&self) -> bool {
        false
    }
    /// Display label.
    fn label(&self) -> String;
    /// Mermaid identifier, when the statement has one (a node alias).
    fn mermaid_id(&self) -> Option<String> {
        None
    }
    /// For an edge statement: the identifiers of its two ends.
    fn ends(&self) -> Option<(String, String)> {
        None
    }
    /// Current value of a property (the inspector's read side).
    fn get(&self, key: &str) -> Option<PropValue>;
    /// Sets a property (`label`, `value`, …). The error text is shown as a tooltip.
    fn set(&mut self, key: &str, value: &PropValue) -> Result<(), String>;
    /// The statement as canonical Mermaid, without indentation.
    fn format(&self) -> String;
    /// The statement's parts, in order. Each is an element (selectable, draggable) whose
    /// properties live inside this statement.
    fn parts(&self) -> Vec<PartInfo> {
        Vec::new()
    }
    /// Current value of a property of part `k`.
    fn get_part(&self, _k: usize, _key: &str) -> Option<PropValue> {
        None
    }
    /// Sets a property of part `k`.
    fn set_part(&mut self, _k: usize, _key: &str, _value: &PropValue) -> Result<(), String> {
        Err("this property does not apply here".to_owned())
    }
    /// Removes part `k`.
    fn remove_part(&mut self, _k: usize) -> Result<(), String> {
        Err("this part cannot be removed".to_owned())
    }
    /// Adds a part of `kind` (an `AddElement` with this statement as parent). `Ok(false)` when
    /// the statement takes no such part and the command is an ordinary new statement.
    fn add_part(&mut self, _kind: &str, _props: &[(String, PropValue)]) -> Result<bool, String> {
        Ok(false)
    }
}

/// What a grammar makes of one source line.
pub enum LineParse<I> {
    /// A statement.
    Item(I),
    /// A line that is valid but not modelled (kept in the source untouched, absent from the
    /// canonical text).
    #[allow(dead_code)]
    Skip,
    /// Not valid; the message becomes an error diagnostic and the line is skipped.
    Error(String),
}

/// Everything specific to one line-oriented kind.
pub trait Grammar: Sized + 'static {
    /// The statement type.
    type Item: LineItem;

    /// The Python this type can generate (spec §9.8). Default: none.
    fn python_target() -> alp_core::PythonTarget {
        alp_core::PythonTarget::Unavailable
    }

    /// This type's text for a graph read from pasted Python (spec §9.9). Default: none.
    fn import_graph(_graph: &alp_core::ImportGraph) -> Option<String> {
        None
    }

    /// `DiagramKind::id`.
    fn id() -> &'static str;
    /// `DiagramKind::display_name`.
    fn display_name() -> &'static str;
    /// Gallery category.
    fn category() -> GalleryCategory;
    /// Stable or beta.
    fn status() -> SyntaxStatus;
    /// Editing paradigm.
    fn paradigm() -> EditingParadigm;
    /// Header keywords.
    fn header_keywords() -> &'static [&'static str];
    /// Statement keywords.
    fn keywords() -> &'static [&'static str] {
        &[]
    }
    /// Gallery search terms.
    fn synonyms() -> &'static [&'static str] {
        &[]
    }
    /// Configuration defaults.
    fn defaults() -> KindDefaults;
    /// Whether `layout: grid` turns a document of this kind into a Grid Layout document.
    fn grid_capable() -> bool {
        false
    }
    /// Mermaid release that introduced the syntax.
    fn since() -> Since {
        Since::UNSPECIFIED
    }
    /// Official documentation URL.
    fn docs_url() -> &'static str;
    /// Starter diagrams.
    fn templates() -> &'static [Template] {
        &[]
    }
    /// The palette.
    fn palette() -> Palette;
    /// The inspector.
    fn inspector() -> InspectorSchema;
    /// Gallery illustration.
    fn gallery_art(_dark: bool) -> Option<Scene> {
        None
    }
    /// Palette icon.
    fn icon(_shape: &str) -> Option<Scene> {
        None
    }

    /// Parses the trimmed header statement (`pie showData`), or `None` if it is not this kind's.
    fn parse_header(line: &str) -> Option<Self::Item>;
    /// A header statement for a new, empty document.
    fn empty_header() -> Self::Item;
    /// Parses one trimmed statement. `depth` is its indentation level; `prev` holds the
    /// statements before it (header first).
    fn parse_line(line: &str, depth: usize, prev: &[Entry<Self::Item>]) -> LineParse<Self::Item>;
    /// Splits the indentation prefix off a source line: `(bytes, width)`. Default: leading
    /// blanks, a tab counting as 4. A kind with drawn guides (`├── `) overrides it.
    fn prefix(line: &str) -> (usize, usize) {
        let bytes = line
            .bytes()
            .take_while(|b| *b == b' ' || *b == b'\t')
            .count();
        let width = line
            .bytes()
            .take(bytes)
            .map(|b| if b == b'\t' { 4 } else { 1 })
            .sum();
        (bytes, width)
    }
    /// True while `text` (a statement so far) is unfinished and continues on the next line.
    fn needs_more(_text: &str) -> bool {
        false
    }
    /// Fixes the depth of a parsed statement where the grammar's own structure decides it
    /// (a Cynefin item sits one level under its domain). Default: as indented.
    fn normalize_depth(_item: &Self::Item, raw: usize, _prev: &[Entry<Self::Item>]) -> usize {
        raw
    }

    /// Builds the statement for `AddElement`. `parent` is an index into `doc.entries`.
    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(Self::Item, usize), String>;
    /// Index at which a new statement goes. Default: the end of the parent's subtree, or of the
    /// document.
    fn insert_index(doc: &LineModel<Self>, _item: &Self::Item, parent: Option<usize>) -> usize {
        match parent {
            Some(p) => doc.subtree_end(p),
            None => doc.entries.len(),
        }
    }
    /// Statements that must follow a freshly built one (the closing brace of a block), with
    /// their depth relative to it.
    fn trailing(_item: &Self::Item) -> Vec<(Self::Item, usize)> {
        Vec::new()
    }
    /// Builds an edge statement for `Connect`. Each end is a statement index and, when the user
    /// picked a part (a node of a Sankey link), its part index. Default: no connectors.
    fn connect(
        _doc: &LineModel<Self>,
        _from: (usize, Option<usize>),
        _to: (usize, Option<usize>),
        _props: &[(String, PropValue)],
    ) -> Result<(Self::Item, usize), String> {
        Err("this diagram has no connectors".to_owned())
    }
    /// Whether a `Connect` between two statements is a re-parent (a Hierarchy "Branch"
    /// connector, CR-008) instead of an edge statement. Default: no.
    fn branches() -> bool {
        false
    }
    /// For a branching kind, whether statement `child` may move under statement `parent`.
    /// The model has already refused self, cycles and no-ops.
    fn can_branch(_doc: &LineModel<Self>, _parent: usize, _child: usize) -> Result<(), String> {
        Ok(())
    }
    /// Lets the kind handle a property edit that touches other statements (renaming a Wardley
    /// component renames it in every link). `None`: the statement's own `set` applies.
    fn set_hook(
        _doc: &mut LineModel<Self>,
        _entry: usize,
        _key: &str,
        _value: &PropValue,
    ) -> Option<Result<(), String>> {
        None
    }
    /// Lets the kind handle a part edit that touches other statements (renaming a Sankey node
    /// renames it in every row). `None`: the statement's own `set_part` applies.
    fn set_part_hook(
        _doc: &mut LineModel<Self>,
        _entry: usize,
        _part: usize,
        _key: &str,
        _value: &PropValue,
    ) -> Option<Result<(), String>> {
        None
    }
    /// Called after every successful command, before [`Grammar::check`]: brings statements that
    /// depend on each other back in line (pads every curve when an axis was added).
    fn normalize(_doc: &mut LineModel<Self>) {}
    /// Called after every successful command. An error refuses the command and undoes it
    /// (a leaf given children, …).
    fn check(_doc: &LineModel<Self>) -> Result<(), String> {
        Ok(())
    }

    /// Computes the canvas geometry.
    fn auto_layout(doc: &LineModel<Self>, opts: &LayoutOptions<'_>) -> Geometry;
    /// Draws the diagram.
    fn build_scene(doc: &LineModel<Self>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene;
    /// Drag and resize behaviour of one element.
    fn element_behaviour(_doc: &LineModel<Self>, _id: ElementId) -> ElementBehaviour {
        ElementBehaviour::NODE
    }
    /// The command a canvas drag stands for.
    fn placement_command(
        _doc: &LineModel<Self>,
        _geometry: &Geometry,
        _moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        None
    }
    /// Rewrites a palette drop at `at` so it lands in the slot under that point.
    fn slot_command(
        _doc: &LineModel<Self>,
        _geometry: &Geometry,
        _cmd: &ModelCommand,
        _at: Point,
    ) -> Option<ModelCommand> {
        None
    }
}

/// The `DiagramKind` of a [`Grammar`].
pub struct LineKind<G: Grammar>(pub PhantomData<fn() -> G>);

impl<G: Grammar> LineKind<G> {
    /// The kind value (usable in a `const`).
    pub const NEW: Self = Self(PhantomData);
}

fn doc_of<G: Grammar>(m: &dyn DiagramModel) -> Option<&LineModel<G>> {
    m.as_any().downcast_ref::<LineModel<G>>()
}

impl<G: Grammar> DiagramKind for LineKind<G> {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId(G::id())
    }
    fn display_name(&self) -> &'static str {
        G::display_name()
    }
    fn category(&self) -> GalleryCategory {
        G::category()
    }
    fn status(&self) -> SyntaxStatus {
        G::status()
    }
    fn paradigm(&self) -> EditingParadigm {
        G::paradigm()
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        G::header_keywords()
    }
    fn keywords(&self) -> &'static [&'static str] {
        G::keywords()
    }
    fn synonyms(&self) -> &'static [&'static str] {
        G::synonyms()
    }
    fn defaults(&self) -> KindDefaults {
        G::defaults()
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        G::python_target()
    }
    fn import_graph(&self, graph: &alp_core::ImportGraph) -> Option<String> {
        G::import_graph(graph)
    }
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        G::gallery_art(dark)
    }
    fn grid_capable(&self) -> bool {
        G::grid_capable()
    }
    fn since(&self) -> Since {
        G::since()
    }
    fn docs_url(&self) -> &'static str {
        G::docs_url()
    }
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        parse::parse::<G>(input)
    }
    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        plan::plan::<G>(before, cst, cmd, &|text| parse::canonical_of::<G>(text))
    }
    fn templates(&self) -> &'static [Template] {
        G::templates()
    }
    fn branch_connector(&self) -> bool {
        G::branches()
    }

    fn palette(&self) -> Palette {
        G::palette()
    }
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        G::icon(icon_shape).or_else(|| Some(ui::generic_icon(icon_shape)))
    }
    fn inspector_schema(&self) -> InspectorSchema {
        G::inspector()
    }
    fn derived_geometry(&self) -> bool {
        true
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        doc_of::<G>(model).map_or_else(Geometry::default, |m| G::auto_layout(m, opts))
    }
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        doc_of::<G>(model).map_or(ElementBehaviour::NODE, |m| G::element_behaviour(m, id))
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        G::placement_command(doc_of::<G>(model)?, geometry, moved)
    }
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        G::slot_command(doc_of::<G>(model)?, geometry, cmd, at)
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        doc_of::<G>(model).map_or_else(Scene::new, |m| G::build_scene(m, geometry, cx))
    }
}

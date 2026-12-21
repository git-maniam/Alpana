//! The `DiagramKind` trait and its supporting types (spec §5.3, ADR-0007).
//!
//! A diagram type is a compile-time plugin: one file in `alp-diagrams` implements [`DiagramKind`]
//! and exports a `KIND` constant. Shared code never names a concrete kind and never matches on a
//! [`DiagramTypeId`]; everything that differs between types is read from trait methods.
//!
//! The metadata half of the trait is required; everything else has a default so a type only
//! implements what it supports. Flowchart (M3) is the first to implement the whole trait.

use std::fmt;

use crate::doc::ElementId;
use crate::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext, TextMeasurerRef};
use crate::model::{DiagramModel, ModelCommand};
use crate::schema::{InspectorSchema, Palette};
use alp_mermaid_common::config::EffectiveConfig;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::preamble::Preamble;
use alp_mermaid_common::{Diagnostic, KindDefaults, TextEdit};
use alp_render::Scene;
use kurbo::{Point, Rect};

/// Identifier of a diagram type: the file stem of its module in `alp-diagrams` (`"flowchart"`,
/// `"grid_layout"`, ...).
///
/// This is a newtype over a static string rather than an enum on purpose: adding a diagram type
/// must not edit shared code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DiagramTypeId(pub &'static str);

impl DiagramTypeId {
    /// The identifier as a string slice.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for DiagramTypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// Category of the New Diagram gallery (spec §7.2). "All" and "Recent" are UI-only filters and
/// are not categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GalleryCategory {
    /// Flowchart, Grid Layout, Swimlanes, Agentflow, Block, User Journey, Event Modeling.
    FlowAndProcess,
    /// Sequence, ZenUML, Class, State, Entity Relationship, Requirement, Use Case.
    SoftwareDesign,
    /// C4, Architecture, and the vendor reference architectures (AWS, Azure, Google Cloud: gallery
    /// variants of Architecture, ADR-0016).
    Architecture,
    /// Gantt, Timeline, Kanban, GitGraph.
    Planning,
    /// Pie, XY Chart, Quadrant Chart, Sankey, Radar, Treemap, Venn, Packet.
    DataAndCharts,
    /// Mindmap, Ishikawa, Wardley Map, Cynefin, TreeView.
    ThinkingAndStrategy,
    /// The Free Hand Canvas (a mixed `.alpdiag` canvas). No diagram type is listed here; the
    /// gallery adds its own entry (ADR-0024).
    FreeHand,
}

impl GalleryCategory {
    /// All categories in gallery order.
    pub const ALL: [GalleryCategory; 7] = [
        GalleryCategory::FlowAndProcess,
        GalleryCategory::SoftwareDesign,
        GalleryCategory::Architecture,
        GalleryCategory::Planning,
        GalleryCategory::DataAndCharts,
        GalleryCategory::ThinkingAndStrategy,
        GalleryCategory::FreeHand,
    ];

    /// English label shown in the gallery sidebar. The UI localises through Fluent; this is the
    /// stable fallback and the key source.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            GalleryCategory::FlowAndProcess => "Flow & Process",
            GalleryCategory::SoftwareDesign => "Software Design",
            GalleryCategory::Architecture => "Architecture",
            GalleryCategory::Planning => "Planning",
            GalleryCategory::DataAndCharts => "Data & Charts",
            GalleryCategory::ThinkingAndStrategy => "Thinking & Strategy",
            GalleryCategory::FreeHand => "Free Hand",
        }
    }
}

/// What kind of Python a diagram type can generate (spec §9.8, ADR-0025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PythonTarget {
    /// No Python: the type has no node-and-edge model.
    Unavailable,
    /// A program for the `graphviz` package.
    Graphviz,
    /// A program for the `diagrams` package (architecture drawings with cloud icons).
    Diagrams,
}

impl PythonTarget {
    /// Whether any Python can be generated.
    #[must_use]
    pub const fn is_available(self) -> bool {
        !matches!(self, PythonTarget::Unavailable)
    }
}

/// Whether Mermaid documents the syntax as stable or beta. Beta types get a β badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxStatus {
    /// Stable syntax.
    Stable,
    /// Beta syntax (usually a `-beta` header keyword).
    Beta,
}

/// How the canvas behaves for a diagram type (spec §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditingParadigm {
    /// Nodes placed anywhere, edges drawn between handles, containers by drag-in.
    FreeGraph,
    /// Elements snap to semantic slots (lifelines, lanes, time axes, columns).
    Structured,
    /// Outline/tree editing with positions computed by a tree layout.
    Hierarchy,
    /// Elements are data; direct manipulation changes values.
    DataChart,
}

/// A Mermaid release number, used to say when a syntax became available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Since {
    /// Major version.
    pub major: u16,
    /// Minor version.
    pub minor: u16,
    /// Patch version.
    pub patch: u16,
}

/// A Mermaid release the app can target; the same shape as [`Since`].
pub type MermaidVersion = Since;

impl Since {
    /// The spec gives no introduction version for this syntax; treated as available in every
    /// Mermaid release the app supports.
    pub const UNSPECIFIED: Since = Since::new(0, 0, 0);

    /// The Mermaid documentation version the spec is written against (v12.3).
    pub const DOCS: MermaidVersion = Since::new(12, 3, 0);

    /// Builds a version number.
    #[must_use]
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Since {
            major,
            minor,
            patch,
        }
    }

    /// Whether a syntax introduced in `self` can be rendered by Mermaid `target`.
    #[must_use]
    pub fn available_in(self, target: MermaidVersion) -> bool {
        self <= target
    }
}

impl fmt::Display for Since {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Result of [`DiagramKind::parse`].
pub enum ParseOutcome {
    /// The kind has no parser yet (everything before its milestone).
    NotYetImplemented,
    /// The source was parsed.
    Parsed(ParseOutput),
}

/// One implementation per diagram type (spec §5.3, ADR-0004, ADR-0007).
///
/// Object-safe; kinds are `&'static dyn DiagramKind` values held by the registry in
/// `alp-diagrams`.
pub trait DiagramKind: Send + Sync + 'static {
    /// Stable identifier; equals the file stem of the kind's module.
    fn id(&self) -> DiagramTypeId;

    /// Name shown in the gallery and title bar (`"Flowchart"`). Not translated: Mermaid names
    /// stay as written.
    fn display_name(&self) -> &'static str;

    /// Gallery category (spec §7.2).
    fn category(&self) -> GalleryCategory;

    /// Stable or beta syntax.
    fn status(&self) -> SyntaxStatus;

    /// Editing paradigm (spec §5.4).
    fn paradigm(&self) -> EditingParadigm;

    /// Header keywords, canonical first, aliases after (`["flowchart", "graph"]`). Matched
    /// case-sensitively against the first token of the first statement. Empty for a type that
    /// is not selected by a header (Grid Layout).
    fn header_keywords(&self) -> &'static [&'static str];

    /// Statement keywords of the body syntax, for highlighting and completion. Default: none.
    fn keywords(&self) -> &'static [&'static str] {
        &[]
    }

    /// Extra gallery search terms (`"fishbone"` for Ishikawa). Default: none.
    fn synonyms(&self) -> &'static [&'static str] {
        &[]
    }

    /// Per-type configuration defaults and the config key (spec §6.2, §6.4).
    fn defaults(&self) -> KindDefaults;

    /// Mermaid release that introduced the syntax.
    fn since(&self) -> Since;

    /// Official documentation page (Appendix D).
    fn docs_url(&self) -> &'static str;

    /// Whether `layout: grid` turns a document of this type into a Grid Layout document
    /// (spec §9.6 rule 3). Default: no.
    fn grid_capable(&self) -> bool {
        false
    }

    /// Whether the first statement of a document belongs to this type. The default matches the
    /// first whitespace-delimited token against [`header_keywords`](Self::header_keywords),
    /// case-sensitively.
    fn detect(&self, first_statement: &str) -> bool {
        first_statement
            .split_whitespace()
            .next()
            // Mermaid ignores a trailing `:` or `;` after the header (`gitGraph:`).
            .map(|token| token.trim_end_matches([':', ';']))
            .is_some_and(|token| self.header_keywords().contains(&token))
    }

    /// Parses the document body. Default: [`ParseOutcome::NotYetImplemented`].
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        let _ = input;
        ParseOutcome::NotYetImplemented
    }

    /// Completions at byte `cursor` of `text` (the whole buffer, layout block excluded). Default:
    /// none.
    fn complete(&self, text: &str, cursor: usize) -> Option<Completion> {
        let _ = (text, cursor);
        None
    }

    /// What to show when the pointer rests on byte `at` of `text`. Default: nothing.
    fn hover(&self, text: &str, at: usize) -> Option<HoverInfo> {
        let _ = (text, at);
        None
    }

    /// The palette parent ("AWS", "Azure", …) the open document works in, when the palette nests
    /// its sections as "Parent › Child". The editor then hides the other parents. `preset` is the
    /// one stored in the layout block. Default: none (show everything).
    fn palette_scope(&self, model: &dyn DiagramModel, preset: Option<&str>) -> Option<String> {
        let _ = (model, preset);
        None
    }

    /// Whether the type's connector is a Branch (CR-008): dragging it between two nodes
    /// re-parents, and it never has a free end. Default: no.
    fn branch_connector(&self) -> bool {
        false
    }

    /// The Python this type can generate (spec §9.8). Default: none.
    fn python_target(&self) -> PythonTarget {
        PythonTarget::Unavailable
    }

    /// The model as infrastructure (CR-010), with `preset` the chosen vendor preset. `None`
    /// (the default) for types that cannot describe infrastructure.
    fn infra_graph(
        &self,
        model: &dyn DiagramModel,
        preset: Option<&str>,
    ) -> Option<crate::InfraGraph> {
        let _ = (model, preset);
        None
    }

    /// This type's text for a graph read from pasted Python (spec §9.9), or `None` when the type
    /// cannot be written from a plain node-and-edge graph (the default).
    fn import_graph(&self, graph: &crate::ImportGraph) -> Option<String> {
        let _ = graph;
        None
    }

    /// Extra gallery cards for this type (ADR-0016). Default: none.
    fn gallery_variants(&self) -> &'static [GalleryVariant] {
        &[]
    }

    /// Starter diagrams for the New Diagram gallery. Default: none.
    fn templates(&self) -> &'static [Template] {
        &[]
    }

    /// Minimal text edits that realise `cmd` on the source `cst` was built from (spec §10.3).
    /// `None` means "no minimal edit known": the engine falls back to canonical regeneration of
    /// the body. Edits are byte ranges into `cst.text` and must not overlap.
    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        let _ = (before, cst, cmd);
        None
    }

    /// The palette. Default: empty.
    fn palette(&self) -> Palette {
        Palette::default()
    }

    /// The palette item that "Surround with" (⌥⌘L) wraps the selected elements in (a fragment,
    /// for Sequence). Default: none, so the shortcut does nothing.
    fn surround_item(&self) -> Option<&'static str> {
        None
    }

    /// A small drawing for a palette item or shape-picker entry, from the `icon_shape` of a
    /// [`crate::schema::PaletteItem`]. Strokes only; the UI tints it. Default: none (the UI draws
    /// a placeholder).
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        let _ = icon_shape;
        None
    }

    /// A small illustration of the diagram type for its New Diagram tile, for types that cannot
    /// draw a starter document yet (no parser). Authored by the kind, about 240 x 130 units, with
    /// fills and a few short labels; `dark` selects the colours for the dark appearance. Default:
    /// none (the tile shows the type keyword).
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        let _ = dark;
        None
    }

    /// The inspector schema. Default: empty.
    fn inspector_schema(&self) -> InspectorSchema {
        InspectorSchema::default()
    }

    /// Automatic layout of all elements, or only `opts.place` when it is non-empty.
    /// Default: no geometry.
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        let _ = (model, opts);
        Geometry::default()
    }

    /// Recompute edge routes and label positions after rectangles changed (a node was dragged).
    /// Default: nothing.
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        let _ = (model, geometry, measurer);
    }

    /// Position-semantic types (Grid Layout cells, Block columns, lane order): the model change a
    /// finished move or resize stands for. Called once per drag end with the new rectangles.
    /// `None` (default): geometry only, stored in the sidecar.
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let _ = (model, geometry, moved, measurer);
        None
    }

    /// Structured kinds: rewrite a command created at canvas point `at` (palette drop, connect
    /// release) so it lands in the slot under that point: insertion index, lane, section, time,
    /// bit. Usually the same command with kind-specific slot props added. Called by the engine
    /// for a kind with [`derived_geometry`](Self::derived_geometry) when the caller gives a
    /// point; the result replaces `cmd`, so one command is one planned insert (minimal edit, no
    /// `Batch` fallback). `None` (default) keeps `cmd`. A rewritten command that
    /// [`DiagramModel::apply`] refuses with `ModelError::Invalid(reason)` leaves the document
    /// unchanged and puts the reason in `ChangeReport::refused`.
    fn slot_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let _ = (model, geometry, cmd, at, measurer);
        None
    }

    /// Where `moving` (or a new element when `None`: a palette drag, a connector) would land if
    /// released at `at`: a line in canvas coordinates the canvas draws as the drop indicator
    /// (insertion bar between two rows, lane edge). Must be cheap; called every frame of a drag.
    /// Default: no indicator.
    fn slot_indicator(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        let _ = (model, geometry, moving, at);
        None
    }

    /// The palette item a click at `at` presses, when the diagram draws a button that is no
    /// element (Kanban's "+ Add task" slot). The canvas turns the click into
    /// `AddFromPalette { item, at }` instead of selecting what is under it. Default: none.
    fn slot_button(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        at: Point,
    ) -> Option<&'static str> {
        let _ = (model, geometry, at);
        None
    }

    /// The draggable rows inside element `id` (a class's members), in world coordinates, with a
    /// group number: a row is only dropped among the rows of its own group. Default: none.
    fn member_rows(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        id: ElementId,
        measurer: TextMeasurerRef<'_>,
    ) -> Vec<(Rect, u32)> {
        let _ = (model, geometry, id, measurer);
        Vec::new()
    }

    /// The command for moving displayed row `from` of `id` to the gap `to` (before the row now at
    /// `to`). `None`: refused or no change. Default: none.
    fn move_row(
        &self,
        model: &dyn DiagramModel,
        id: ElementId,
        from: usize,
        to: usize,
    ) -> Option<ModelCommand> {
        let _ = (model, id, from, to);
        None
    }

    /// How the canvas lets the user drag and resize `id`. Default: nodes and containers move
    /// freely and have all eight handles; edges are locked. A kind whose edge has a body to drag
    /// (a message row, a bar) overrides this and puts the edge's rectangle in
    /// [`Geometry::rects`]. Called once per element and revision for kinds with
    /// [`derived_geometry`](Self::derived_geometry) only; other kinds always get the default.
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        if model
            .elements()
            .iter()
            .any(|e| e.id == id && e.ends.is_some())
        {
            ElementBehaviour::EDGE
        } else {
            ElementBehaviour::NODE
        }
    }

    /// All geometry is computed from the model (Grid Layout, Block). The engine lays the whole
    /// diagram out after every change, never stores sidecar positions for it, and a drag only
    /// takes effect through [`placement_command`](Self::placement_command). Default: false.
    fn derived_geometry(&self) -> bool {
        false
    }

    /// Turn model and geometry into drawable primitives. Default: empty scene.
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        let _ = (model, geometry, cx);
        Scene::new()
    }
}

/// An extra gallery card of a diagram type that has its own name, category and starters
/// (ADR-0016): the vendor reference architectures are variants of Architecture. The card creates a
/// document of the same type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GalleryVariant {
    /// Name on the card.
    pub name: &'static str,
    /// Category the card is listed under.
    pub category: GalleryCategory,
    /// Extra search terms.
    pub synonyms: &'static [&'static str],
    /// Starter diagrams of the card.
    pub templates: &'static [Template],
}

/// One entry of a code-completion popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    /// Text shown in the list (`aws:arch-amazon-ec2`).
    pub label: String,
    /// Secondary text (`Amazon EC2 · Compute`).
    pub detail: String,
    /// Text that replaces the range when the entry is chosen.
    pub insert: String,
    /// An icon code to draw beside the entry, for diagram types with icons.
    pub icon: Option<String>,
}

/// Completions offered at a caret position (spec `docs/ENTERPRISE_HLD_SPEC.md` §11.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// Byte range of the source that choosing an entry replaces.
    pub replace: std::ops::Range<usize>,
    /// Entries, best first.
    pub items: Vec<CompletionItem>,
}

/// What a hover over a piece of source shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    /// First line, in bold.
    pub title: String,
    /// More lines.
    pub lines: Vec<String>,
    /// An icon code to draw, for diagram types with icons.
    pub icon: Option<String>,
}

/// A starter diagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    /// Name in the gallery.
    pub name: &'static str,
    /// Mermaid body text.
    pub source: &'static str,
}

/// Everything a parser needs.
pub struct ParseInput<'a> {
    /// The text after the layout block was removed: preamble and body together.
    pub src: &'a str,
    /// Byte offset where the body (the first statement after the preamble) starts. Spans in the
    /// output are absolute offsets into `src`.
    pub body_start: usize,
    /// The parsed preamble.
    pub preamble: &'a Preamble,
    /// Effective configuration (theme, look, layout, type-scoped keys).
    pub config: &'a EffectiveConfig,
    /// Grid Layout only: the kind whose header starts the document (spec §9.6 rule 3). `None`
    /// for every other document.
    pub base: Option<&'static dyn DiagramKind>,
}

/// The result of a successful or partial parse.
pub struct ParseOutput {
    /// The model; `None` when the source has errors that prevent building one.
    pub model: Option<Box<dyn DiagramModel>>,
    /// The lossless syntax tree of `src` (the whole text, preamble included).
    pub cst: Option<Cst>,
    /// Errors and warnings with spans.
    pub diagnostics: Vec<Diagnostic>,
    /// Statements understood syntactically but not modelled (kept verbatim).
    pub passthrough: Vec<Span>,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Probe;

    impl DiagramKind for Probe {
        fn id(&self) -> DiagramTypeId {
            DiagramTypeId("probe")
        }
        fn display_name(&self) -> &'static str {
            "Probe"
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
            &["probe", "probe-beta"]
        }
        fn defaults(&self) -> KindDefaults {
            KindDefaults {
                config_key: "probe",
                theme: "default",
                look: "classic",
                layout: "dagre",
            }
        }
        fn since(&self) -> Since {
            Since::new(1, 2, 3)
        }
        fn docs_url(&self) -> &'static str {
            "https://example.invalid/probe"
        }
    }

    #[test]
    fn trait_is_object_safe_send_sync() {
        fn assert_bounds<T: ?Sized + Send + Sync + 'static>() {}
        assert_bounds::<dyn DiagramKind>();
        let k: &dyn DiagramKind = &Probe;
        assert_eq!(k.id(), DiagramTypeId("probe"));
    }

    #[test]
    fn default_detect_matches_first_token_case_sensitively() {
        let k = Probe;
        assert!(k.detect("probe"));
        assert!(k.detect("  probe-beta LR"));
        assert!(k.detect("probe\tx"));
        assert!(!k.detect("Probe"));
        assert!(!k.detect("probes"));
        assert!(!k.detect(""));
        assert!(!k.detect("   "));
        assert!(!k.detect("x probe"));
    }

    #[test]
    fn defaults_for_optional_methods() {
        let k = Probe;
        assert!(k.keywords().is_empty());
        assert!(k.synonyms().is_empty());
        assert!(!k.grid_capable());
        assert!(!k.derived_geometry());
        let pre = alp_mermaid_common::preamble::parse_preamble("probe");
        let cfg = EffectiveConfig::resolve(
            alp_mermaid_common::config::ConfigSources {
                frontmatter: &serde_json::Value::Null,
                directives: &serde_json::Value::Null,
                site: &serde_json::Value::Null,
            },
            &k.defaults(),
        );
        let input = ParseInput {
            src: "probe",
            body_start: 0,
            preamble: &pre,
            config: &cfg,
            base: None,
        };
        assert!(matches!(k.parse(&input), ParseOutcome::NotYetImplemented));
        assert!(k.templates().is_empty());
        assert!(k.palette().sections.is_empty());
    }

    #[test]
    fn since_orders_and_displays() {
        assert!(Since::new(11, 16, 0) < Since::new(12, 0, 0));
        assert!(Since::new(11, 12, 3).available_in(Since::DOCS));
        assert!(!Since::new(12, 4, 0).available_in(Since::DOCS));
        assert!(Since::UNSPECIFIED.available_in(Since::new(0, 0, 0)));
        assert_eq!(Since::new(11, 12, 3).to_string(), "11.12.3");
    }

    #[test]
    fn categories_have_distinct_labels() {
        let mut labels: Vec<_> = GalleryCategory::ALL.iter().map(|c| c.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), GalleryCategory::ALL.len());
    }
}

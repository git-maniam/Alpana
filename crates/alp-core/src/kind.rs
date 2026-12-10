//! The `DiagramKind` trait and its supporting types (spec §5.3, ADR-0007).
//!
//! A diagram type is a compile-time plugin: one file in `alp-diagrams` implements [`DiagramKind`]
//! and exports a `KIND` constant. Shared code never names a concrete kind and never matches on a
//! [`DiagramTypeId`]; everything that differs between types is read from trait methods.
//!
//! Only the metadata half of the §5.3 trait exists today. The rest arrives with the milestone
//! that needs it (see the `M3+` markers on the trait).

use std::fmt;

use alp_mermaid_common::{Diagnostic, KindDefaults};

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
    /// C4, Architecture.
    Architecture,
    /// Gantt, Timeline, Kanban, GitGraph.
    Planning,
    /// Pie, XY Chart, Quadrant Chart, Sankey, Radar, Treemap, Venn, Packet.
    DataAndCharts,
    /// Mindmap, Ishikawa, Wardley Map, Cynefin, TreeView.
    ThinkingAndStrategy,
}

impl GalleryCategory {
    /// All categories in gallery order.
    pub const ALL: [GalleryCategory; 6] = [
        GalleryCategory::FlowAndProcess,
        GalleryCategory::SoftwareDesign,
        GalleryCategory::Architecture,
        GalleryCategory::Planning,
        GalleryCategory::DataAndCharts,
        GalleryCategory::ThinkingAndStrategy,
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
        }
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseOutcome {
    /// The kind has no parser yet (everything before its milestone).
    NotYetImplemented,
    /// The source was parsed; `diagnostics` holds errors and warnings with spans.
    Parsed {
        /// Errors and warnings found while parsing.
        diagnostics: Vec<Diagnostic>,
        // M3+: model: Option<Box<dyn DiagramModel>>, passthrough: Vec<Span>
    },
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

    /// Parses `src`. Default: [`ParseOutcome::NotYetImplemented`].
    fn parse(&self, src: &str) -> ParseOutcome {
        let _ = src;
        ParseOutcome::NotYetImplemented
    }

    // M3+: templates() -> &'static [Template]
    // M3+: new_model(&self, t: &Template) -> Box<dyn DiagramModel>
    // M3+: parse() returns ParseOutput { model, diagnostics, passthrough } with SourceText and
    //      EffectiveConfig inputs (ParseOutcome is the M2 placeholder)
    // M3+: palette() -> Palette
    // M3+: inspector_schema() -> InspectorSchema
    // M3+: config_schema() -> ConfigSchema
    // M3+: auto_layout(&self, m: &dyn DiagramModel, opts: &LayoutOptions) -> Geometry
    // M3+: build_scene(&self, m: &dyn DiagramModel, g: &Geometry, theme: &Theme) -> Scene
    // M3+: plan_edits(before, cst, cmd) -> Vec<TextEdit>  (ADR-0004)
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
        assert_eq!(k.parse("probe"), ParseOutcome::NotYetImplemented);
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

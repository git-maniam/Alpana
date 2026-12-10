//! Per-diagram-type configuration defaults (spec §6.4). Each `DiagramKind` supplies one.

/// What a diagram type contributes to the configuration chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindDefaults {
    /// Key used to scope config to this type (`sequence` for `sequenceDiagram`, `class` for
    /// `classDiagram`, …).
    pub config_key: &'static str,
    /// Default theme since Mermaid 12 (`redux-color` for some types, otherwise `default`).
    pub theme: &'static str,
    /// Default look (`neo` for some types, otherwise `classic`).
    pub look: &'static str,
    /// Default layout engine (`elk`, `dagre`, `swimlane`, `cose-bilkent`, …).
    pub layout: &'static str,
}

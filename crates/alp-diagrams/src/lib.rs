//! The 33 Mermaid diagram types, one file each, registered as compile-time plugins (spec §5.3,
//! ADR-0007).
//!
//! Start at [`registry()`]. To add a diagram type, see `README.md`.

// `register_kinds!` lives in registry.rs and declares one `mod <kind>;` per diagram type. Those
// declarations must resolve to `src/<kind>.rs`, not `src/registry/<kind>.rs`, so the registry is
// loaded through `#[path]`, which makes it behave like a `mod.rs` file.
mod linedoc;
#[path = "registry.rs"]
mod registry;

pub use registry::{registry, ConfigKeyEntry, Detection, DiagramRegistry};

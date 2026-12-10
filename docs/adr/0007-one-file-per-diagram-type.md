# 0007: One file per diagram type, registered as a compile-time plugin

**Status:** accepted (refines spec §4.2 and §5.3, which say "one module per diagram type")

Each of the 33 diagram types is **one Rust file**: `crates/alp-diagrams/src/<kind>.rs`
(`flowchart.rs`, `sequence.rs`, `class.rs`, …). To debug a diagram type, open its file.

## What lives in the file

Everything specific to that type: the `DiagramKind` implementation, its `DiagramModel`, parser,
canonical serializer, `plan_edits` (minimal text edits), palette, inspector and config schemas,
auto-layout choice and scene builder, and its unit tests (`#[cfg(test)] mod tests`).
The spec's per-module `README.md` becomes the file's `//!` header: the official docs URL
(Appendix D), supported features and unsupported features.
Corpus examples stay in `corpus/<kind>/`, outside the file.

## What does not live in the file

Anything used by more than one type goes in a shared crate, never copied between kind files and
never imported from another kind file:

- `alp-mermaid-common`: the CST and `CstBuilder`, the preamble, config and theme handling, the
  layout-sidecar codec, and shared grammar families (for example the graph-like grammar that
  Flowchart, Grid Layout, Swimlanes and Agentflow all use).
- `alp-layout`: layout algorithms. `alp-render`: scene primitives, markers and the SVG writer.

## The plugin contract

- A kind file imports only the shared crates and `alp-core`. No kind file imports another.
- Shared code (`alp-core`, `alp-sync`, `alp-canvas`, `alp-ui`, `alp-mermaid-common`) never names a
  concrete kind and never matches on a `DiagramTypeId`. Behaviour differences come from trait
  methods and the editing paradigm (spec §5.4).
- `alp-diagrams/src/registry.rs` is the only list of kinds, one line per kind. Each kind has its
  own cargo feature (spec §4.2), so a build can leave one out.
- **Adding a diagram type** means: create `<kind>.rs`, add one registry line, add its feature
  and corpus directory. No other crate changes.
- A test fails if a `.rs` file in `alp-diagrams/src/` has no registry entry, or the reverse.
  (Added in M2 together with the registry.)

## Limits

- "Plugin" means compile-time registration. Rust has no stable ABI, and a runtime dylib loader
  would complicate Developer ID signing and notarization.
- A file can become large (Flowchart most likely). If one passes about 3,000 lines, ask first
  before splitting it. A split keeps the same public path, for example `flowchart.rs` plus a
  private `flowchart/` folder; it does not change the registry contract.

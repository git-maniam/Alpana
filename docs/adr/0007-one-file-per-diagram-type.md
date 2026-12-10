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

"Plugin" means: write one new file, wire it in with one line, and it works. There is no runtime
loading of any kind.

- A kind file imports only the shared crates and `alp-core`. No kind file imports another.
- Shared code (`alp-core`, `alp-sync`, `alp-canvas`, `alp-ui`, `alp-mermaid-common`) never names a
  concrete kind and never matches on a `DiagramTypeId`. Behaviour differences come from trait
  methods and the editing paradigm (spec §5.4).
- `alp-diagrams/src/registry.rs` is the only list of kinds:

  ```rust
  register_kinds! {
      flowchart,
      sequence,
      // adding a type = a new file `my_type.rs` + one line here: `my_type,`
  }
  ```

  The macro declares `mod <kind>;` and adds `<kind>::KIND` (a `&'static dyn DiagramKind`) to the
  registry, so nothing else needs editing: not the header-keyword table, not detection, not the
  gallery, not the palette.
- **Adding a diagram type** = create `<kind>.rs` (implement `DiagramKind`, export `KIND`) and add
  its name to the macro. A corpus folder `corpus/<kind>/` is where its examples go; a per-kind
  cargo feature (spec §4.2) can be added later to compile a type out, but is not required.
- A test fails if a `.rs` file in `alp-diagrams/src/` is missing from the macro, or the reverse
  (added in M2 together with the registry).

## Limits

- A file can become large (Flowchart most likely). If one passes about 3,000 lines, ask first
  before splitting it. A split keeps the same public path: the type's `<kind>.rs` stays the entry
  point (header docs, `KIND`, the trait impl) and the bulk moves into private submodules in a
  `<kind>/` folder next to it. It does not change the registry contract.
- **Flowchart (decided at M3, after asking):** `flowchart.rs` plus a private `flowchart/` folder
  with `model`, `parser`, `serialize`, `edits`, `scene`, `palette` and `shapes`. Other types stay
  single-file until they cross the threshold.

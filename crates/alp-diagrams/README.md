# alp-diagrams

One file per Mermaid diagram type (33), registered as compile-time plugins. See ADR-0007.

## How to add a diagram type

1. Create `src/<kind>.rs`. Copy any existing file: a `//!` header (official docs URL, supported and
   unsupported features), a unit struct implementing `DiagramKind`, and `pub const KIND: &dyn DiagramKind`.
2. Add `<kind>,` to the `register_kinds!` list in `src/registry.rs`.
3. That is all. Detection, the config-key table, the gallery and the palette read the registry.
   Never edit shared crates or name a concrete kind outside its own file.

A test fails if a `src/*.rs` file is not in the list, or the reverse. The kind's `id()` must equal its
file stem. Corpus examples go in `corpus/<kind>/`.

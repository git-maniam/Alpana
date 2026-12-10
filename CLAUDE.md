# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project state

Alpana is a native macOS diagramming app (Rust) with an infinite canvas that reads and writes Mermaid. **No code exists yet.** The repo holds only the build brief, [Alpana_Specification.md](Alpana_Specification.md), and the app icons (`AppIcon.svg`, `AppIcon-small.svg`). The spec is written as instructions for an AI coding assistant; read its "How to use this document" section and §1–§4 before starting any work.

**The spec file is truncated.** It ends mid-sentence in §12.6 (State diagram). §12.7–12.33, §13–§18 (theming, preferences, NFRs, testing, **milestones**, risks) and Appendices A–F are referenced throughout but are missing. Ask the user for the missing sections rather than inventing them, especially §17 (build order and acceptance tests), §16 (CI and testing), Appendix E (layout-metadata JSON schema) and Appendix F (brand rules).

## Ground rules from the spec

- The official Mermaid docs (v12.3, mermaid.js.org) are the source of truth for syntax. Where the spec and the docs disagree, the docs win. Flag the discrepancy and update the spec.
- Every Mermaid file the app writes must render in `mmdc` (`@mermaid-js/mermaid-cli`). CI is meant to enforce this.
- Don't change the UI toolkit (egui/eframe with the **glow/OpenGL** backend) or the rendering approach without recording an ADR in `docs/adr/NNNN-title.md`. ADR-0001 to ADR-0005 are required (toolkit, min-macOS policy, parser approach, layout-metadata storage, CST/minimal-edit strategy).
- **Minimum macOS is 10.12 Sierra (Intel) / 11 (Apple Silicon), shipped as a Universal 2 binary.** Before adding a crate, check its minimum macOS. If a newer release drops 10.12, pin the last compatible version and record it in an ADR. Don't use Metal-only APIs; `wgpu` is allowed only behind a feature flag for 10.15+.
- MUST / SHOULD / MAY in the spec mean required for release / expected unless documented / optional.

## Planned architecture (spec §4–§5, §10)

A Cargo workspace with crates under `crates/`, layered top to bottom: `alp-app` (bin, macOS shell) → `alp-ui` → `alp-canvas` + `alp-sync` → `alp-core` → `alp-diagrams` → `alp-mermaid-common` / `alp-layout` / `alp-render` → `alp-io` / `alp-export`. `alp-testkit` holds the corpus, the round-trip harness and the `mmdc` oracle. Top-level dirs: `corpus/` (Mermaid samples per type), `resources/`, `docs/adr/`, `xtask/` (`cargo xtask bundle` builds both archs, runs `lipo`, assembles, signs and notarizes `Alpana.app`). Pin the toolchain in `rust-toolchain.toml`.

Key cross-cutting ideas:

- **One module per diagram type (33 types) implementing the `DiagramKind` trait** (§5.3), registered in a `DiagramRegistry`. Each module owns its model, parser, serializer, palette, inspector schema and layout/scene adapters. Shared code must never special-case a diagram type. Build the shared infrastructure once, then add types one at a time. Each type declares an editing paradigm (FreeGraph / Structured / Hierarchy / DataChart, §5.4) that drives canvas behaviour.
- **Code is the source of truth for semantics; the layout sidecar is the source of truth for geometry.** Positions are not Mermaid, so moves and resizes touch only the sidecar. It's stored in the `.mmd` as a trailing `%% @alpana v1 … %% @end` comment block (deflate + base64, §11.4).
- **Canvas → code uses minimal text edits.** Parsers build a lossless CST with trivia. Each element maps to its CST spans (`SpanMap`), and a canvas edit rewrites only the affected spans, so hand-written formatting and comments stay byte-for-byte identical. After every edit, re-parse and assert that the model matches. Debug builds panic on a mismatch; release builds fall back to canonical regeneration of the body.
- **Code → canvas**: debounce 150 ms, parse on a worker, then reconcile: match elements by Mermaid id, then by (kind, endpoints, label), then by ordinal. Matched elements keep their geometry; new ones are incrementally auto-laid out. If more than 50 % of elements are new, run a full layout. If the code doesn't parse, the canvas shows the last valid model and is read-only.
- **Threading**: the model is mutated only on the UI thread, through `Command`s whose `apply` returns the inverse (undo). Workers get `Arc<Model>` snapshots. Every job carries a generation number, and stale results are discarded.
- Canonical serializer output must be deterministic (4-space indent, fixed statement ordering, §10.2). Internal `ElementId`s are never written to Mermaid. Generated Mermaid ids must avoid each type's reserved words.
- Mermaid `click` JavaScript callbacks are kept as data and never executed.

## Commands

None yet. The workspace hasn't been created. Once it exists, the planned tooling is standard `cargo build` / `cargo test` (with `insta` snapshots, `proptest`, `criterion`) plus `cargo xtask bundle` for packaging.

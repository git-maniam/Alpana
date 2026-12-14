# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project state

Alpana is a native macOS diagramming app written in Rust: an infinite canvas where every diagram is stored as Mermaid text. **Milestones M0 (foundations), M1 (infinite canvas core), M2 (Mermaid common + Code tab), M3 (Flowchart end to end), M4 (FreeGraph family) and M5 (Structured family) are done**: workspace, `xtask`, CI gates, the registry of all 33 types, each with a parser, serializer, edit planner, scene and layout (the graph-like kinds Flowchart, Grid Layout, Swimlanes and Agentflow; Class, State, ER, Requirement, Use Case, Block, Quadrant and Architecture; the nine Structured kinds Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling and Packet; and the twelve line-oriented kinds Pie, XY Chart, Radar, Sankey, Treemap, Venn, Mindmap, Ishikawa, Wardley, Cynefin, Tree View and C4, which share the `linedoc` engine of ADR-0017), the shared preamble parser and CST, the layout-block codec, the `DocumentEngine` that keeps canvas and code in sync, the shared graph-like engine (`alp-graphlike`), the layered layout engine with orthogonal routing, the editor (palette, canvas, inspector), the New Diagram gallery and the Code tab with Problems panel. The nine Structured kinds compute all geometry from the model and edit slots (ADR-0012). Later milestones follow [docs/EXECUTION_PLAN.md](docs/EXECUTION_PLAN.md) and the spec's §17 order; the plans of the finished milestones are [docs/M4_PLAN.md](docs/M4_PLAN.md) and [docs/M5_PLAN.md](docs/M5_PLAN.md). The window's visual direction is [docs/UI_DIRECTION.md](docs/UI_DIRECTION.md) (it supersedes `docs/UI_OVERHAUL.md` §F); check UI work with the `ALPANA_SCREENSHOT` hook under Commands.

- **Free Hand / Python (CR#1–3)**: the gallery's Free Hand category creates the DAC canvas (no File menu item); every card shows Mermaid and Python format icons from `DiagramKind::python_target()`; the Code tab has a Mermaid / Python toggle (Free Hand fixed on Python); Python comes from `alp_sync::python::for_model`. Spec §7.2, §7.6, §9.8.
- **DAC (`.alpdiag`)**: a mixed-shape canvas (live Mermaid blocks of any kind, free shapes, groups, links, cloud icons, colours) with optional Diagrams (Python) output. Format and engine: `crates/alp-dac`; canvas host: `crates/alp-ui/src/editor/composite.rs`; spec [docs/DAC_SPEC.md](docs/DAC_SPEC.md), ADR-0018, progress [DAC_PROGRESS_LOG.md](DAC_PROGRESS_LOG.md), example `docs/examples/mixed.alpdiag`. Preview runtime: `tools/setup-preview-runtime.sh`.
- [Alpana_Specification.md](Alpana_Specification.md) is the build brief (~3,000 lines). Read its "How to use this document" section and §1–§4 first, then grep headings (`grep -n '^#' Alpana_Specification.md`) and read only what you need.
- [resources/brand/icon/](resources/brand/icon/) holds the app icon (SVG masters, iconsets, `.icns`, Python generator).
- [docs/adr/](docs/adr/) holds ADRs 0001–0025 (0024 Free Hand gallery entry, 0025 generated Python).

Pause after each milestone and wait for the user's review. Commit and push straight to `main`.

## Commands

Rust comes from **rustup** (`brew install rustup`, then put `/opt/homebrew/opt/rustup/bin` first on `PATH`; Homebrew's own `rust` lacks the target rustup pins). `rust-toolchain.toml` pins 1.100.1 and the arm64 Darwin target.

- `cargo xtask ci`: fmt --check, clippy -D warnings, test, cargo-deny (skipped if not installed), oracle, then the release build and `minos` check. The same gates run in `.github/workflows/ci.yml`.
- `cargo xtask bundle`: builds the arm64 slice (min macOS 12.0), builds `AppIcon.icns` with `iconutil`, writes `Info.plist`, and ad-hoc signs `target/bundle/Alpana.app`. Set `ALPANA_SIGN_IDENTITY` for a Developer ID.
- `cargo xtask check-minos`: verifies each slice's minimum macOS.
- `cargo xtask oracle`: runs the `#[ignore = "oracle"]` tests that render with the pinned `mmdc`. Setup: `cd tools/oracle && npm ci --ignore-scripts && npx puppeteer browsers install chrome-headless-shell`. Without it the tests SKIP; `ALPANA_REQUIRE_ORACLE=1` makes that a failure.
- `cargo bench -p alp-canvas --bench frame`: CPU cost of one canvas frame with 5,000 shapes (budget 16 ms). `cargo test -p alp-layout --release --test perf` checks 500 nodes in under 500 ms.
- `cargo xtask icon-packs` regenerates the AWS, Azure, GCP and `shape:` icon packs (`resources/icon-packs/generated/`, the alias TSVs and `docs/enterprise-hld/icons-*.md`) from `ZipFiles/` and `resources/icon-packs/`; `--check` (run by `ci`) fails if they are stale, and `--review` opens `target/icon-review.html` with every icon and its Mermaid code. See `docs/ENTERPRISE_HLD_SPEC.md` §6.
- `cargo xtask corpus` refreshes `corpus/` from the official Mermaid 12.3 docs (committed; `corpus/README.md`). `cargo test -p alp-testkit --test corpus` runs every file through the pipeline.
- Brand colours: edit `resources/brand/tokens.json`; `alp-ui/build.rs` regenerates the constants. `cargo run -p alp-ui --example theme_preview` shows both appearances.
- Dev switch: `ALPANA_TAB=code` opens the Code tab.
- Screenshots: `ALPANA_SCREENSHOT=/tmp/x.png target/debug/Alpana [file.mmd]` renders in an off-screen, unfocused window, saves a PNG (via `sips`) and quits, so nothing appears on the display. Combine with `ALPANA_TAB=canvas|code` and `ALPANA_APPEARANCE=light|dark`; omit `ALPANA_TAB` to capture the gallery. `ALPANA_SELECT_FIRST=1` selects the first element (inspector Element tab); `ALPANA_PROBLEMS=1` opens the Problems dock. `ALPANA_NO_TRACE=1` (debug builds) skips the empty-canvas lotus trace so the finished lotus is captured. Use it to check UI work by eye.
- One diagram type: `ALPANA_KIND=<id> cargo test -p alp-sync --test conformance` (parse, round trip, minimal edit; every kind with a parser is covered) and `ALPANA_REQUIRE_ORACLE=1 ALPANA_KIND=<id> cargo test -p alp-sync --test oracle_kinds -- --ignored` (renders with `mmdc`). A kind lists the documents Mermaid rejects in `corpus/<kind>/INVALID`.
- Single test: `cargo test -p <crate> <name>`. Snapshots use `insta`, benchmarks `criterion`, fuzzing `cargo-fuzz` (from M1/M2).
- Icon regeneration: `python3 resources/brand/icon/source/build_icons.py` needs pycairo, Pillow and NumPy.
- Finder-open and Dock-icon checks need a real bundle: `open -a "$PWD/target/bundle/Alpana.app" file.mmd`.

## Ground rules

- The official Mermaid docs (v12.3, URLs in Appendix D) are the source of truth for syntax. Where the spec and the docs disagree, the docs win; flag the discrepancy and update the spec.
- Don't change the UI toolkit (egui/eframe on the **glow/OpenGL** backend) or the rendering approach without an ADR in `docs/adr/NNNN-title.md`. ADRs 0001–0006 were required in M0; 0007 records the one-file-per-type rule and 0008 the code editor and analysis pipeline, 0009 the command model, document engine and layered layout, 0010 the M4 contracts and `alp-graphlike`, 0011 Brandes-Köpf and orthogonal routing, 0012 the Structured canvas contracts, 0013 the type-switch command, 0014 vector icons (`alp-icons`, resvg), 0015 canvas-only presentation in the layout block, 0016 gallery variants.
- **Minimum macOS 12 Monterey, Apple Silicon (arm64) only; no Intel slice (ADR-0018, which supersedes ADR-0002).** Before adding a crate, check its minimum macOS. If a newer release drops macOS 12, pin the last compatible version and record it in an ADR. No Metal-only APIs; `wgpu` only behind a feature flag.
- `unsafe` is allowed only in `alp-app`'s `objc2` integration module, and every block needs a `// SAFETY:` comment.
- **One file per diagram type**: `crates/alp-diagrams/src/<kind>.rs` holds everything specific to that type (ADR-0007), so a bug in one type is fixed in one file. A kind that outgrows about 1,500 lines keeps `<kind>.rs` as the entry point (with the `//!` header) and moves the rest into a private `<kind>/` folder; all Structured kinds are built that way. The file's `//!` header replaces the README: official docs URL, supported and unsupported features. Kind files never import each other; shared code goes in `alp-mermaid-common`, `alp-layout` or `alp-render`, and never names a concrete kind. A new type is a new file plus one line in the `register_kinds!` list in `alp-diagrams/src/registry.rs`; nothing else changes.
- Treat all opened and pasted Mermaid as untrusted:
  - Never execute `click` callbacks.
  - Open links only on ⌘-click, after a confirmation, and only for http/https/mailto.
  - Parsers cap recursion depth at 1,000 and input size at 10 MB.
  - No network access by default and no telemetry.
- Use brand colours only through semantic tokens. `resources/brand/tokens.json` is the source of truth and generates `alp-ui/src/theme/brand.rs`; no hard-coded hex values anywhere else.
- Exported files never contain brand decoration (Appendix F.11).
- UI strings live in Fluent (`fluent-rs`) files. Mermaid keywords and the name "Alpana" are never translated.
- Cultural and brand rules (Appendix F.1, F.5, F.9):
  - Call the icon a **kolam** (Hrudaya Kamalam), never "an Alpana".
  - Don't describe Alpana as a type of rangoli.
  - Motifs are nature and geometric only: no religious or political symbols.

## Planned architecture (spec §4–§5, §10–§11)

The crates live under `crates/`, layered top to bottom:

1. `alp-app` (bin, macOS shell)
2. `alp-ui`
3. `alp-canvas` and `alp-sync`
4. `alp-core`
5. `alp-diagrams` and `alp-graphlike` (the shared graph-like grammar engine for Flowchart, Swimlanes and Agentflow)
6. `alp-mermaid-common`, `alp-layout`, `alp-render` and `alp-icons` (bundled icon packs; resvg behind its `raster` feature)
7. `alp-io` and `alp-export`

`alp-testkit` holds the corpus, the round-trip harness and the `mmdc` oracle. Other top-level dirs: `corpus/<diagram-type>/` (every example from that type's official docs page plus edge cases, each with an `expected.json`), `resources/`, `docs/adr/` and `xtask/`.

The ideas that span several crates:

- **33 diagram types, one file each (ADR-0007), all implementing `DiagramKind`** (§5.3) and registered in a `DiagramRegistry`. Shared code must never special-case a type. Each type declares an editing paradigm that drives canvas behaviour (§5.4): FreeGraph, Structured, Hierarchy or DataChart.
- **Code is the source of truth for semantics; the layout sidecar is the source of truth for geometry.** Moving or resizing an element changes only the sidecar. Exceptions where position is semantic: Grid Layout cells, Block column spans and DataChart values.
- **Where the sidecar is saved:** as the last lines of the `.mmd` file, in a comment block `%% @alpana v1 … %% @end` (deflate + base64). The format is in Appendix E. A `hash` field detects edits made outside the app.
- **Canvas → code: minimal text edits.** Parsers build a lossless CST that keeps whitespace and comments. Each element maps to its CST spans (`SpanMap`), and an edit rewrites only those spans, so the rest of the file stays byte-identical. After each edit, re-parse and assert the model matches; on mismatch, debug builds panic and release builds fall back to canonical regeneration.
- **Code → canvas: debounce, parse, reconcile.** Wait 150 ms after the last keystroke, then parse on a worker. Match old and new elements by Mermaid id, then by (kind, endpoints, label), then by ordinal. Matched elements keep their geometry. New elements get incremental auto-layout, or a full layout if more than 50 % are new. Invalid code leaves the canvas read-only, showing the last valid model.
- **Threading and undo:** only the UI thread changes the model, through serializable `Command`s whose `apply` returns the inverse (that's how undo works). Workers get `Arc` snapshots. Every job carries a generation number, and stale results are discarded.
- **Canonical serializer** (§10.2): deterministic output, 4-space indent, a fixed statement order. Internal `ElementId`s are never written to Mermaid. Generated ids avoid each type's reserved words.
- **Release-gate invariants** (§16.3):
  - An unchanged document re-saves byte-identical.
  - One canvas edit changes only the affected lines.
  - Every serializer output passes `mmdc`.

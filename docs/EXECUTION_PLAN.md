# Alpana: execution plan

## Context
This plan builds Alpana from `Alpana_Specification.md` (v1.1). Alpana is a native macOS app written in Rust (egui/eframe on the glow/OpenGL backend). It has an infinite canvas that reads and writes Mermaid, with two-way canvas⇄code sync, for all 33 Mermaid diagram types. Every Mermaid file it writes must render in `mmdc`. The repo has no code yet. `Alpana_AppIcon/AppIcon.svg` is the app icon. The spec's §17 milestones (M0 to M9) set the order of work. This plan details M0 to M3 (the core loop: draw a flowchart, see the code, edit the code, see the canvas) and gives a roadmap for M4 to M9.

## Decisions (confirmed)
- **Toolchain:** install rustup and stop using Homebrew Rust. Add the `aarch64-apple-darwin` and `x86_64-apple-darwin` targets and pin the version in `rust-toolchain.toml`.
- **Pacing:** stop after each milestone once its exit criteria pass. Commit and push to `main` directly (no branches), then report back for review.
- **CI:** GitHub Actions on hosted macOS runners (arm64 plus Intel). The macOS 10.12 smoke test becomes a manual release gate (ADR-0002); CI substitutes static checks.
- **Icon (ADR-0006):** the rounded-square `AppIcon.icns`, built from `AppIcon.svg` and its iconset, is used on every macOS version. The legacy circular assets stay in the repo but are not bundled.

## Design choices that refine the spec (each recorded in an ADR)
1. **CST (ADR-0005).** Use a lossless token stream plus an arena of statement nodes with leading trivia; do not use rowan.
   - Types: `Cst { text, tokens: Vec<Tok>, nodes: Vec<Node> }` in `alp-mermaid-common`, built through a shared `CstBuilder` that all 33 parsers and the preamble parser use.
   - Invariant: the tokens concatenate back to the source exactly.
   - An unchanged document is re-saved from the stored text, so it is byte-identical by construction.
2. **Minimal edits.** Add `plan_edits(before, cst, cmd) -> Option<Vec<TextEdit>>` to `DiagramKind`. The spec's trait has no hook for this.
   - `alp-sync` applies the edits, re-parses, and compares the result with `before.apply(cmd)` by canonical serialization.
   - On a mismatch, debug builds panic and release builds regenerate the body canonically.
   - New flowchart edges go after the last edge statement, so `linkStyle` indexes stay valid.
3. **Commands.** `ModelCommand` is one serde enum for all types (AddElement, RemoveElements, Restore, SetProperty, Connect, Reconnect, Reparent, Reorder, SetConfig, Batch).
   - Values are generic `PropKey`/`PropValue`; the keys come from each type's `InspectorSchema` and `Palette`.
   - Moves and resizes are a separate `LayoutCommand` acting on the sidecar.
   - Undo entries store the **inverse text edits plus the inverse sidecar change**, because code is the source of truth. This adjusts §5.5.
4. **Code editor.** `alp-ui::CodeEditor` wraps `egui::TextEdit` with a token-driven layouter.
   - It adds a gutter, squiggles, per-line token caching, and undo routed to the document's undo stack.
   - The `%% @alpana` layout block is stored outside the buffer and shown as a folded grey line.
   - If the 50k-character benchmark fails, the widget can be replaced behind the same API.
5. **Layout keys.** Edges use their Mermaid edge id when they have one. Otherwise the key is `from→to#k`, not a bare ordinal, so it survives inserts. The hash covers the BOM-stripped, LF-normalised text above the block.
6. **Label quoting.** Labels are quoted only when required (§10.2). The §2.3 example is read as illustrative.

## M0: Foundations
1. Install rustup, add `rust-toolchain.toml` and both targets. Check Rust's own `x86_64-apple-darwin` deployment floor with `rustc --print deployment-target`.
2. **Spike first:**
   - a minimal eframe/glow window with a muda menu titled "Alpana", built universal (`MACOSX_DEPLOYMENT_TARGET=10.12` for x86_64, `11.0` for arm64);
   - `cargo xtask check-minos`: `vtool`/`otool` must show `minos` of 10.12 and 11.0, plus a static scan of the AppKit symbols the binary uses;
   - pin exact crate versions and commit `Cargo.lock`.
   - Fallback if eframe/winit can't reach 10.12: a thin objc2 shell around `egui_glow` (risk R1).
3. Set up the Cargo workspace (§4.2):
   - all crates as stubs;
   - `xtask` with `bundle`, `check-minos`, `oracle` and `ci`;
   - `cargo-deny` config and `.github/workflows/ci.yml`.
4. `alp-io`:
   - atomic save (temp file, fsync, rename);
   - keep BOM and CRLF;
   - detect and reject binary files.
5. App shell:
   - a document window with a plain text editor, and open/save through rfd;
   - Finder `openFiles` handling in `alp-app`'s objc2 module, the only place `unsafe` is allowed;
   - a preferences skeleton and tracing logs.
6. Branding and bundle:
   - `git mv Alpana_AppIcon resources/brand/icon` and add `resources/brand/LICENSE.md`;
   - `xtask bundle` regenerates `AppIcon.icns` with `iconutil`, writes Info.plist (the UTIs, `CFBundleIconFile=AppIcon`, `LSMinimumSystemVersion` 10.12), runs `lipo`, and optionally signs with the Developer ID identity;
   - check how the Dock icon looks on macOS 26.
7. Oracle setup:
   - `tools/oracle/` holds a pinned `@mermaid-js/mermaid-cli` with Mermaid overridden to 12.3.x, and `render.mjs`, a batch renderer sharing one browser;
   - tests SKIP locally when the oracle is missing;
   - `ALPANA_REQUIRE_ORACLE=1` makes a missing oracle a failure in CI.
8. ADRs 0001 to 0006. Update CLAUDE.md with the real commands.
- **Exit:** the app opens and saves `.mmd` on the latest macOS, from a Universal binary that passes the minos check. The kolam icon shows in the Dock and in Finder. CI is green.

## M1: Infinite canvas core
1. Core types:
   - `alp-core`: ElementId, Document, Command and LayoutCommand, UndoStack with drag coalescing and a 500-step cap;
   - `alp-render`: Scene primitives and markers;
   - `alp-canvas`: an f64 camera rendered relative to its origin, and an rstar hit index.
2. Pan and zoom:
   - pinch, ⌘-scroll, Space-drag and trackpad momentum;
   - zoom steps from 2 % to 6400 %;
   - viewport culling and level of detail.
3. Rendering: tessellate with lyon and cache meshes per element. If 5k shapes can't hold 60 fps, switch to an egui_glow paint callback.
4. Editing tools: selection, marquee, move, resize with 8 handles, grid and snap, smart guides, minimap.
5. SVG writer, fed from the same Scene the canvas draws.
6. Test with a test-only `DemoKind`, so shared code never special-cases a diagram type.
7. Fonts: load Trebuchet MS from the system at runtime (not bundled).
- **Tests:**
  - camera precision proptests at 1e9;
  - undo tests;
  - insta snapshots of the SVG;
  - criterion benchmark with 5k shapes;
  - egui_kittest drag and undo tests.
- **Exit:** 5,000 dummy shapes at 60 fps.

## M2: Mermaid common + Code tab
1. **Spike first:** a CST for a flowchart subset (rename, re-parse, check equality). Only then generalise to `CstBuilder` and the logos helpers.
2. Preamble:
   - frontmatter spans from YAML events, edited in place as text edits;
   - directives through json5;
   - comments and `acc*` statements;
   - entity codes;
   - secure-key warnings.
3. Configuration:
   - the `DiagramRegistry`, including the table of header keywords and config keys;
   - type detection (§9.6);
   - the `EffectiveConfig` precedence chain (§6.4).
4. Layout-metadata codec (Appendix E): deflate, base64, 100-character lines, sha256.
5. Registry: `alp-diagrams/src/registry.rs` plus the test that every kind file is registered and every registry entry has a file (ADR-0007).
6. Code tab:
   - the `CodeEditor` widget;
   - 150 ms debounce, then parsing on a worker with generation numbers;
   - diagnostics and the Problems panel;
   - a read-only, dimmed canvas when the code has errors.
7. `corpus/` fetch script: extracts the examples from the mermaid repo's `docs/syntax/*.md`.
- **Tests:**
  - corpus preambles round-trip byte-identical;
  - CRLF, BOM and secure-key fixtures;
  - cargo-fuzz targets;
  - a 50k-character parse in under 50 ms;
  - an editor typing benchmark.

## M2 outcome

Done; see Appendix G.2 of the spec and ADR-0008. Added beyond the plan: the brand theme and token pipeline (to replace the placeholder look), the registry with 33 metadata-only kind files, and `cargo-deny` in the local CI.

## M3: Flowchart end to end
1. Corpus from the official flowchart docs.
2. Lexer and parser:
   - all Appendix A shapes and their aliases;
   - all B.1 operators and length variants;
   - `&` chaining and `@{}` metadata;
   - subgraphs, styling, `click`, passthrough statements.
3. Canonical serializer, run through the oracle. Then minimal-edit plans for every command.
4. Scene builder: themes `default` and `redux-color`, looks classic and neo.
5. Layered layout:
   - DFS cycle breaking;
   - longest-path ranking plus network simplex, honouring `min_len`;
   - dummy nodes;
   - barycenter crossing reduction (24 sweeps) plus transpose;
   - contiguous clusters;
   - median coordinates;
   - direction transforms;
   - incremental placement.
   - Brandes–Köpf and orthogonal routing move to early M4.
6. Editor features:
   - palette and schema-driven inspector;
   - connection handles and the quick-add popover;
   - in-place label editing with automatic quoting;
   - reconciliation (§10.4);
   - selection sync between canvas and code.
- **Exit:**
  - journeys §2.3 and §2.4 pass in egui_kittest;
  - every flowchart docs example round-trips and passes the oracle;
  - each canvas edit changes only the affected lines (diff tests);
  - layout property tests pass: no overlaps, edges flow downstream, clusters contain their members, output is deterministic, 500 nodes in under 500 ms.

## Roadmap: M4 to M9 (each detailed at the start of its milestone)
- **M4 (done, see docs/M4_PLAN.md):** Brandes–Köpf and orthogonal routing; then Grid Layout, Swimlanes and Agentflow on a shared `graphlike` grammar module; then Class, State, ER, Requirement, Use Case and Block.
- **M5 (done, see docs/M5_PLAN.md and ADR-0012):** Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling and Packet on slot-based canvas tools.
- **M6, M7 (done):** all 33 kinds have parsers, scenes and layouts, including the twelve line-oriented Hierarchy and DataChart kinds (`linedoc`, ADR-0017), Architecture and C4.
- **M8 (in progress):** done so far: every kind draws with the theme engine incl. neo, redux, base, `themeVariables` and handDrawn (ADR-0019); PDF export (ADR-0020); Markdown files with several blocks (ADR-0021); Fluent scaffold (ADR-0023); VoiceOver for the canvas; welcome screen, About wordmark, document icon, wordmarks and motifs. Open: WKWebView Preview, a real VoiceOver pass and the real-bundle checks (the theme presets, Fluent migration and accessible names are done; the Bengali wordmark was dropped). Original list:
  - all themes and the handDrawn look;
  - PNG and PDF export (resvg, svg2pdf);
  - Markdown files with several blocks;
  - the WKWebView preview;
  - VoiceOver support and Fluent strings;
  - onboarding and the Appendix F brand items.
- **M9 (in progress, 2026-12-14):** done: `cargo xtask ci` green (deny and oracle included); `cargo xtask bundle` signs with the hardened runtime; `cargo xtask dmg`; `cargo xtask notarize` (Apple accepted `Alpana-0.1.0.dmg`, stapled, Gatekeeper: Notarized Developer ID); [docs/RELEASING.md](RELEASING.md) and [docs/RELEASE_NOTES_0.1.0.md](RELEASE_NOTES_0.1.0.md). Open for the owner: Q1 (trademark and name search), the GitHub release and tag, the by-eye checks in RELEASING.md, a DMG background image, the Preview tab (ADR-0022). Q2 is treated as direct download only. The 10.12 gate is obsolete (minimum is macOS 12).

Each diagram type is one file, `alp-diagrams/src/<kind>.rs` (ADR-0007). Each follows the order in §17.1: corpus → parser → serializer and oracle → minimal edits → scene and layout → palette and inspector → UI tests.

## Verification (every milestone)
- `cargo xtask ci` runs fmt --check, clippy -D warnings, test, deny, oracle and check-minos. GitHub Actions runs the same checks on hosted macOS.
- `cargo xtask bundle`, then launch `Alpana.app`. Manual checks: Dock and Finder icon, open, edit and save; from M3, the §2.3 and §2.4 journeys by hand.
- Run a single test with `cargo test -p <crate> <test_name>`. Update insta snapshots with `cargo insta review`.

## Known limits
- The 10.12 support is verified statically only, until an Intel Mac or a Sierra VM is available.
- The crate versions and the pinned mermaid-cli version (Mermaid 12.3) were not checked during planning. They are confirmed in the M0 spike.

## Resume point (2026-12-14, end of session)

M8 polish is partly done (status in the roadmap above); nothing started past it. Start with `git pull`, then `cargo xtask ci`. Pick up here, in this order:

1. ~~**"Alpana" theme presets**~~ done (`alp-ui/src/inspector/presets.rs`, `InspectorEdit::ConfigMany`, `DocumentEngine::edit_preamble_many`). Original note: ("Rice on Earth", "Festival": `theme: base` + `themeVariables`, spec §13.4) in the inspector theme menu (`alp-ui/src/inspector.rs`; the theme engine from ADR-0019 is ready).
2. **Accessible names:** the names are done (`alp_canvas::name_widget`: Code tab editor and layout-data tail, label editor, shape searches, composite label fields; test in `alp-ui/tests/a11y_code_tab.rs`). Still open: the real VoiceOver pass with the bundle. Original note: the Code tab `TextEdit` (`alp-ui/src/code_editor.rs`, "Mermaid code") and the in-place label editor (`alp-canvas/src/view/overlay.rs`). Then a real VoiceOver pass with the bundle.
3. ~~**Fluent migration, rest:**~~ done (`schema.ftl` generated, `editor.ftl`, ADR-0023 addendum); left English by design: Mermaid config keys and values, `GalleryCategory::label`, `EngineError` texts from `alp-sync`. Original note: inspector dropdown values and schema-built strings, `editor/*` modules (ADR-0023).
4. ~~**WKWebView Preview tab**~~ deferred to M9 by the owner (2026-12-14). ADR-0022 records the design, the rejected options, the kill criteria and the P1-P4 worker split.
5. ~~**Bengali wordmark:**~~ dropped by the owner (2026-12-14): the wordmark stays Latin only. Spec F.10 updated.
6. **Real-bundle checks (2026-12-14):** `cargo xtask bundle` builds; ad-hoc signature verifies; arm64 only, minos 12.0; `DocumentIcon.icns` is in Resources and the Info.plist declares `.mmd`/`.mermaid`, `.alpdiag` and Markdown (rank Alternate); the bundle launches from `open -a` with a file, and the native menu bar (Alpana, File, View, Code, Window, Help) is populated. **Still to do by eye:** the document icon in Finder, the welcome animation timing, an exported PDF in Preview.app, and a real VoiceOver pass (I did not switch VoiceOver on).
7. ~~**Carry-over gaps**~~ done in M8: Agentflow Global block, multi-selection resize, smart zoom (`macos/gestures.rs`), activation-bar endpoints, word completion and the quick-fix menu. Checked 2026-12-15: the created-participant header is drawn (`sequence/layout.rs`) and keyword completion covers all 33 kinds via `keywords()`. Left: kind-specific `complete` (icon-style popups) beyond Architecture; ZenUML `//` comments in word completion. Needs real hardware: the smart-zoom gesture, the multi-resize feel, hosted-runner CI and GPU frame time.
8. **Owner decisions:** O5 decided 2026-12-14 (keep bundling the AWS icons; no written AWS permission on file). WKWebView Preview deferred to M9 (ADR-0022 records the design). Still open: the DAC review items in `docs/DAC_SPEC.md` "Pending work".

Rules that bit this session: `resources/about/ABOUT.md` is the owner's file and is never edited. Always `git pull` before planning (a stale checkout hid 100 commits). Parallel workers branch from `origin/main`, so push first.

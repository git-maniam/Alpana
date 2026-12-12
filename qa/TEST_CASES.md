# Alpana — Test Cases & Execution Log

**Execution Summary Across All Harness Layers:**
- **Baseline Workspace Suite (`cargo test --workspace --offline --no-fail-fast`):** `1,671` passed, `0` failed, `20` ignored.
- **QA Headless Sweeps (`qa_palette`, `qa_misc`, `qa_ui`):** `10` ignored tests run -> `10` passed (`16,743` internal assertions checked across `palette`, `labels`, `edits`, `camera`, `gallery`, `files`, `fuzz`, `inspector`, `codetab`, `png`).
- **Release Performance & Frame Bench:** `7` benchmarks/tests executed -> `7` passed (`alp-layout::perf` 4/4, `alp-ui::perf` 2/2, `alp-canvas::frame` 1/1 suite).
- **Custom Standalone QA Runner (`qa/qa_runner`):** `22` automated audit cases executed -> `17` passed, `5` failed (confirmed defects).
- **Binary CLI & Visual Audit (`qa/scripts/run_cli_and_visual_audit.py` + `ALPANA_SCREENSHOT`):** `7` CLI negative cases + `10` UI visual captures executed and reviewed.
- **Mermaid 12.3 Oracle (`cargo xtask oracle` / `oracle_kinds`):** Sandboxed `oracle` blocked on Chromium local socket (`EPERM`); unsandboxed `oracle_kinds` verified 12 of 19 kinds (`flowchart`, `grid_layout`, `swimlane`, `sequence`, `class`, `state`, `er`, `journey`, `gantt`, `quadrant`, `requirement`, `usecase`) with 0 canonical discrepancies before terminating the remaining 7 kinds due to Puppeteer batch runtime.

---

## Functional, Negative, Security, Performance & UX Test Matrix

| TC ID | Area | Scenario | Input / Action | Expected Result | Actual Result | Status | Related Bug |
|---|---|---|---|---|---|---|---|
| `TC-CORE-01` | Core & Undo | Command batch rollback, inverse restore, 500-step cap | Run `alp-core` unit & `props` tests | All 27 tests pass cleanly | 27 passed, 0 failed | **PASS** | — |
| `TC-IO-01` | File I/O | Atomic save preserves BOM & CRLF endings | `alp-io` unit tests (34 tests) | Exact BOM/CRLF round-trip | 34 passed, 0 failed | **PASS** | — |
| `TC-IO-02` | File I/O / Sec | 10 MB boundary (`10 MiB` vs `10 MiB + 1 B`) & NUL bytes | `qa_runner::SEC-02`, `CLI-04`, `CLI-05` | Accept `<= 10 MiB`; reject `> 10 MiB` & NUL cleanly | `exact=true`, `over_rejected=true`, `nul_rejected=true`, no crash | **PASS** | — |
| `TC-IO-03` | File I/O / Sec | Sidecar `%% @alpana v1` decompression bomb (12 MB zeros) | `qa_runner::SEC-01` | Inflate aborted at 10 MB cap with `LayoutError::TooLarge` | Blocked in `4.9 ms` (`TooLarge`) | **PASS** | — |
| `TC-IO-04` | File I/O / Neg | UTF-16LE BOM `.mmd` file opened via CLI | `CLI-06` (`utf16.mmd`) + `qa_runner::SEC-02` | Graceful load or clear encoding message | Rejected safely as `"binary or not valid UTF-8"` (misleading message) | **PARTIAL** | `BUG-013` |
| `TC-IO-05` | Persistence | Layout sidecar hash detects external Mermaid edit | `qa_runner::FUNC-08` | `hash_matches` transitions `Some(true)` -> `Some(false)` | `clean=Some(true)`, `tampered=Some(false)` | **PASS** | — |
| `TC-IO-07` | File I/O / Dialog | Click `Open File…` / `⌘O` and select a `.mmd` file in macOS `NSOpenPanel` | Live macOS app test + `main.rs:458-460` | `.mmd` files selectable | `.mmd` files greyed out / unselectable in system dialog | **FAIL** | `BUG-016` |
| `TC-OSX-01` | macOS Integration | Double-click / inspect Finder "Open With" association for `.mmd` files | Live macOS Finder check + `xtask/src/main.rs:106-163` | `.mmd` associated with `Alpana.app` | `.mmd` not associated with Alpana (`target/bundle/Alpana.app` absent from default build/LaunchServices) | **FAIL** | `BUG-017` |
| `TC-CORPUS-01` | Corpus Integrity | Parse, byte-identical re-save & valid finite SVG across all `corpus/` files | `qa_runner::FUNC-02` (866 `.mmd` files) | Zero unexpected diffs, zero empty/NaN/inf SVGs | 866 checked: 0 non-identical, 0 empty, 0 NaN/inf | **PASS** | — |
| `TC-DIAG-01` | Diagrams (19+14) | Every palette drop, label round-trip, edit op, undo-all fuzz | `qa_palette` + `qa_misc` | Zero panics; valid round-trips | `10,815` palette, `655` edits, `483` labels, `126` fuzz checks pass (known `sequence` entity bug flagged) | **PARTIAL** | `BUG-007` |
| `TC-DIAG-SEQ-02` | Sequence Diagram | Label containing `;`, `#`, `&amp;` round-trip | `qa_runner::FUNC-07`: Edit label to `"#1 <b>x</b> &amp;"` | Exact label preserved | Read back `"#35;1 <b>x</b> &amp#59;"` | **FAIL** | `BUG-007` |
| `TC-DIAG-QUAD-01` | Quadrant Chart | Boundary coords `[0.0, 1.0]`, `[1.0, 0.0]`, unicode title, missing `x_axis` palette add | `qa_runner::FUNC-04` + `journey_quadrant` | Valid parse, SVG & axis add succeed | `boundary_diags=0`, `svg_ok=true`, `axis_drop=true` | **PASS** | — |
| `TC-DIAG-QUAD-02` | Quadrant Chart / Neg | Out-of-range coordinates `[-0.5, 1.8]` | `qa_runner::FUNC-04` (`P1: [-0.5, 1.8]`) | Diagnostic warning/error emitted | `0` diagnostics emitted | **FAIL** | `BUG-008` |
| `TC-DIAG-NEG-01` | Extreme Inputs | Packet `i64::MAX`/inverted range, Gantt invalid date `2026-99-99`, Grid `-999999`, 400-char labels | `qa_runner::FUNC-05` | No panic or overflow | All handled without panic | **PASS** | — |
| `TC-SEC-03` | Parser Depth/Cycle | 1,500-level nesting across `flowchart`, `state`, `block`, `sequence`, `zenuml`, `architecture` + circular `group` cycle | `qa_runner::SEC-03` (7 isolated subprocesses) | Clean exit (`status 0`) within `< 5s` | All 7 exited `0` (10.7–1373.8 ms) | **PASS** | — |
| `TC-SEC-04` | Export Security | SVG XSS payloads (`<script>`, `onload=`, `onerror=`, `javascript:`) across 4 kinds | `qa_runner::SEC-04` | All payloads XML-escaped inside `<text>`/`<title>` | Zero raw tags or unescaped attributes | **PASS** | — |
| `TC-SEC-05` | Script Neutrality | `click A href "javascript:..."` and `click B call evil()` | `qa_runner::SEC-05` | Zero executable actions or unsafe properties exposed | Verified safe (`href=None`, `callback=None`) | **PASS** | — |
| `TC-SEC-06` | Export API Security | `mermaid_with_icon_packs` with `".."`, `"."`, `"../escape"` stems | `qa_runner::SEC-06` | Traversal rejected/sanitized | Emits `../escape.mmd` & `..icons/` | **FAIL** | `BUG-005` |
| `TC-SEC-07` | Icons Security | Inspect all 1,678 bundled icon SVG bodies (light & dark) | `qa_runner::FUNC-06` + `xtask icon-packs --check` | 100% resolve, zero `<script`/`foreignObject`/`@import` | 1,678 checked, 0 bad | **PASS** | — |
| `TC-GAL-01` | Gallery | All 33 kinds & vendor cards present, search synonyms, dark/light previews | `alp-app` unit tests + `gallery.rs` (13 tests) | All pass `< 5s` | 13/13 + app gallery tests pass | **PASS** | — |
| `TC-GAL-04` | Gallery / Neg | Select Flowchart then switch filter to Architecture | `qa_runner::FUNC-01` + `01_gallery_light.png` | Clear hidden selection & disable `Create` | Hidden selection stays active; `Create` creates Flowchart | **FAIL** | `BUG-002` |
| `TC-EXP-01` | Export UX | Export PNG/SVG at 1×/2× for all 33 kinds + File menu presence | `qa_ui::png_export_every_kind` + `main.rs` inspection | Valid bitmaps & File menu access | 33 kinds non-blank at 1×/2×; no `File > Export…` menu item & non-atomic writes | **PARTIAL** | `BUG-006` |
| `TC-EXP-03` | Export Boundary | Export 2× PNG on `5000 × 300 pt` oversized diagram | `qa_runner::FUNC-03` | Fit-scaled bitmap or user warning | Silently clamped at `8192 px` with `zoom=1.0` (crops `904 pt`) | **FAIL** | `BUG-003` |
| `TC-SESSION-02` | Session / Data Loss | Edit document then trigger macOS Window Close / `⌘Q` | Static inspection of `main.rs` (`eframe::App`) | Prompt to save unsaved tabs before exit | No `close_requested` handler; unsaved work lost | **FAIL** | `BUG-001` |
| `TC-TAB-03` | Multi-Tab Scale | Open 12+ tabs in `1100 pt` window | Static inspection of `doc_tabs` (`main.rs:1278`) | Horizontal scrolling / overflow menu | Width clamps at `96 pt`, overflowing right edge | **FAIL** | `BUG-009` |
| `TC-CLI-02` | CLI Args / Neg | Launch `Alpana /missing.mmd` & `Alpana corpus/` | `CLI-02`, `CLI-03` | Clear error notice | Silently ignored; opens Gallery | **FAIL** | `BUG-010` |
| `TC-PREF-01` | Preferences | `Prefs::load/save` + `recent_files` UI visibility | `prefs::tests` + `grep recent_files` | Saved prefs persisted and accessible in UI | Persisted to JSON; zero UI reads `recent_files` | **PARTIAL** | `BUG-010` |
| `TC-PERF-01` | Performance | 500/2000-node layout, 5000-shape frame, 50k Code typing, 9.5MB analyze/lex | `alp-layout::perf`, `alp-ui::perf`, `alp-canvas::frame`, `qa_runner::PERF-01/02` | All within frame/latency budgets | `9–95 ms` layout, `1.5 ms` typing, `255 ms` 9.5MB parse, `36–38 ms` PNG raster | **PASS** | — |
| `TC-UX-01..05` | UI/UX & A11y | Visual review across 10 Light/Dark screenshots + Reduce Motion + AccessKit | `qa/evidence/screenshots/*.png` + `panels.rs` | High contrast, no overlaps/clipping | Minimap/About/Dark-HLD/Gantt/Quadrant-N issues found | **PARTIAL** | `BUG-004`, `BUG-011`, `BUG-012` |

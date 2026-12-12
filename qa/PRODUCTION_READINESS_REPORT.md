# Alpana — Production Readiness Assessment Report

**Date:** 2026-12-12  
**Application:** Alpana (`in.alpana.app`, v0.1.0, Commit `ddbc0be`)  
**Auditor Role:** Independent Senior QA Architect, Test Engineer, Security & UX Auditor  
**Final Verdict:** **NO-GO** *(Blocking P0 data-loss defect + 4 P1 functional/export/visibility defects)*

---

## 1. Executive Summary

Alpana exhibits a remarkably solid Rust core architecture: its layout engine solves 2,000-node layered orthogonal graphs in `31–95 ms`, its lossless CST round-trips all `866` corpus files byte-identically, its parsers survive `1,500`-level nesting and `12 MB` layout decompression bombs without panicking, `1,678` bundled cloud/shape icons are cleanly sanitized, and `1,671` workspace tests plus `cargo clippy --workspace --all-targets -- -D warnings` pass with zero errors or warnings.

**However, Alpana is NOT ready for production release (`NO-GO`)** because critical desktop-lifecycle, file-open, export, UI-state, and visual contrast defects remain unaddressed:
1. **Silent Data Loss on Window Close / App Quit (`BUG-001`, P0):** While `⌘W` (`Close Tab`) prompts to save dirty tabs, closing the window via the red Close button or `⌘Q` exits immediately without checking `close_requested()` or unsaved tabs.
2. **`.mmd` Files Unselectable in macOS Open File Dialog (`BUG-016`, P1):** Clicking `Open File…` / `⌘O` opens a native macOS `NSOpenPanel` where `.mmd` files are greyed out and cannot be selected.
3. **Gallery Selection Desync (`BUG-002`, P1):** Filtering the New Diagram Gallery leaves off-filter cards selected while enabling `Create` for an invisible diagram type.
4. **Silent Bitmap Cropping on Large PNG Exports (`BUG-003`, P1):** `render_scene_rgba` clamps PNG dimensions at `8192 px` with `zoom = 1.0`, truncating diagrams exceeding `4096 pt` at `2×`.
5. **Diagram Contrast & Fit-Zoom Readability Gaps (`BUG-004`, P1):** Enterprise HLD Architecture diagrams hide 100% of labels at default fit zoom (`27%`) and render faint strokes in Dark Mode; Light Mode Gantt task labels suffer poor contrast.

---

## 2. Architecture & Feature Inventory Summary

Native macOS desktop application built in Rust (`egui`/`eframe` on `glow`, `winit`, `objc2`, `rfd`, `muda`) structured across 14 layered workspace crates (`alp-core` -> `alp-diagrams`/`alp-graphlike` -> `alp-sync`/`alp-layout`/`alp-render`/`alp-icons` -> `alp-canvas` -> `alp-ui` -> `alp-app`), plus `alp-io`, `alp-export`, and `alp-testkit`. Supports **33 registered Mermaid diagram kinds** (19 with visual canvas models/editing + 14 detection/code-only kinds), `1,678` bundled AWS/Azure/GCP/Shape/builtin icons, compressed `%% @alpana v1` layout sidecars, SVG/PNG/Mermaid+icon-packs export, multi-tab editing, and macOS appearance/reduce-motion integration. *(Full details in `qa/FEATURE_INVENTORY.md`.)*

---

## 3. Test Plan & Methodology

Audited across 6 complementary layers (`qa/TEST_STRATEGY.md`): static/lint analysis, existing workspace unit/property/UI suites, ignored multi-kind QA sweep suites (`qa_palette`, `qa_misc`, `qa_ui`), custom standalone security/edge/stress binary (`qa/qa_runner`), negative CLI process harness (`qa/scripts/run_cli_and_visual_audit.py`), and multi-screen Light/Dark visual inspection (`qa/evidence/screenshots/`).

---

## 4–6. Test Execution Metrics

| Suite / Layer | Cases Executed | Passed | Failed | Ignored / Blocked |
|---|---:|---:|---:|---:|
| **Workspace Unit/Property/UI (`cargo test --workspace --offline`)** | 1,671 | 1,671 | 0 | 20 *(ignored perf/qa/oracle)* |
| **Headless Ignored QA Sweeps (`qa_palette`, `qa_misc`, `qa_ui`)** | 10 *(16,743 checks)* | 10 | 0 *(findings logged separately)* | 0 |
| **Release Performance Tests + Frame Bench** | 7 | 7 | 0 | 0 |
| **CI Hygiene (`fmt`, `clippy -D warnings`, `xtask icon-packs --check`)** | 3 | 3 | 0 | 0 |
| **Standalone QA Audit Suite (`qa/qa_runner`)** | 22 | 17 | **5** (`SEC-06`, `FUNC-01`, `FUNC-03`, `FUNC-04`, `FUNC-07`) | 0 |
| **CLI Negative Harness (`run_cli_and_visual_audit.py`)** | 7 | 5 *(graceful/no crash)* | **2** *(silent missing/dir drop)* | 0 |
| **Visual UI/UX Screenshot Sweep (`ALPANA_SCREENSHOT`)** | 10 screens | 4 clean | **6** *(UI/contrast/overlap bugs observed)* | 0 |
| **Mermaid 12.3 Oracle (`xtask oracle` / `oracle_kinds`)** | 19 kinds (partial) | 12 verified (`flowchart`..`usecase`) | 0 semantic fails observed in 12 completed kinds; sandbox socket blocked `EPERM` on 2 `alp-diagrams` tests | Remaining 7 kinds stopped cleanly after 12-kind verification due to Puppeteer runtime |

---

## 7. Coverage by Module

- **High Coverage & High Confidence:** `alp-core`, `alp-io`, `alp-layout`, `alp-render`, `alp-icons`, `alp-mermaid-common`, `alp-diagrams` parsers/serializers (1,671 unit/prop tests + 866 corpus checks + 16,743 sweep checks + 1,500-depth subprocess probes).
- **Medium Coverage (Gaps Found):** `alp-export` (missing path sanitization on traversal stems), `alp-canvas` (`render_scene_rgba` 8192 px zoom-clip gap), `alp-ui` (`Gallery` filter desync, Quadrant OOR diagnostics, Sequence `&amp;` entity round-trip, Dark/Gantt contrast).
- **Under-Tested Live Desktop Integration:** `alp-app` (`eframe` close confirmation, >12 tab overflow, native `rfd` Save/Export dialogs, `recent_files` UI exposure, Finder drag-and-drop).

---

## 8. Bug Summary (Grouped by Severity)

*(Full reproduction steps, root causes, and evidence in `qa/BUG_REGISTER.md`.)*

- **P0 Critical (1):** `BUG-001` Window close / `⌘Q` silently discards unsaved tabs without Save prompt.
- **P1 High (4):** `BUG-002` Gallery filter leaves hidden card active (`Create` builds wrong type); `BUG-003` 2× PNG export crops >4096 pt diagrams; `BUG-004` Architecture fit-zoom hides all labels + Dark Mode contrast / Light Mode Gantt bar contrast; `BUG-016` `.mmd` files greyed out/unselectable in macOS `Open File…` dialog.
- **P2 Medium (7):** `BUG-005` `alp_export` path traversal stem (`..`/`../`); `BUG-006` Non-atomic export + extension fallthrough + missing `File > Export…`; `BUG-007` Sequence `&amp;`/`#59;` entity corruption; `BUG-008` Quadrant out-of-range coords accepted silently; `BUG-009` Tab bar overflows past right window edge (>11 tabs); `BUG-010` Unused `recent_files` persistence & silent drop of bad CLI args; `BUG-017` `.mmd` files not associated with Alpana in macOS Finder / LaunchServices.
- **P3 Low (3):** `BUG-011` Minimap overlaps Quadrant X-axis + About modal toolbar overlap/typo; `BUG-012` Quadrant `"N"` top clip, Dark disabled field contrast, `General > Title` desync; `BUG-013` UTF-16 mislabeled as binary + no disk conflict check on save.
- **P4 Info (2):** `BUG-014` Missing `fluent-rs` & `ABOUT.md`/footer policy conflict with `CLAUDE.md`; `BUG-015` No window drag-and-drop for `.mmd` files.

---

## 9. Security Assessment (`qa/SECURITY_AUDIT.md`)

Strong overall posture (`unsafe` confined strictly to audited `macos.rs` ObjC FFI, 10 MB file & deflate-bomb caps hold cleanly, 1,500-level nesting & graph cycles do not crash/hang, SVG export XML-escapes XSS payloads, `click` JS/callbacks remain inert, 1,678 icons sanitized). **Action required before release:** fix `BUG-005` (`alp-export` stem traversal), `BUG-006` (atomic export writes & overwrite guard), and run online `cargo-audit` / `cargo-deny` CVE checks.

---

## 10. Performance & Reliability (`qa/PERFORMANCE_AUDIT.md`)

Core layout (`9–31 ms` for 500–2,000 nodes), 5,000-shape rendering, 50k-char Code editing (`1.5–1.6 ms` median), `9.5 MB` file lexing (`43 ms`), and standard 2× PNG rasterization (`36–38 ms`) all perform comfortably within desktop budgets. Only oversized PNG export (`BUG-003`) requires fix-scaling to prevent cropping and bounded UI-thread stalls.

---

## 11. UI/UX Assessment (`qa/UX_AUDIT.md`)

Chrome restyling ("Crisp Studio") significantly improved panel clarity, 2-column labeled shape cards, inspector card grouping, and responsive band distribution. Residual polish blockers center on data visualization readability (`BUG-004`), overlay occlusion (`BUG-011`), Gallery filter/selection sync (`BUG-002`), and tab bar scaling (`BUG-009`).

---

## 12. Technical Debt & Architectural Concerns

1. **Discrepancy Between `CLAUDE.md` Contracts & Code:** `fluent-rs` localization is specified in `CLAUDE.md` yet unimplemented (`BUG-014`); `UI_DIRECTION.md` describes an older stone/bindu palette superseded by Crisp Studio commits while `tokens.json` tests were updated.
2. **`alp-app/src/main.rs` Monolith (1,909 lines):** Tab management, export flows, menu wiring, debounce sync, and layout chrome all reside in one file, making lifecycle omissions like `close_requested()` (`BUG-001`) easy to miss without automated shell tests.
3. **Export Path Split:** File saving uses atomic `alp_io::save_atomic`, whereas export paths re-implement direct `std::fs::write`/`File::create`.

---

## 13. Untested Areas & Environmental Limitations

- **Live Native OS Dialogs & Finder/Quit Automation:** `rfd` native Save/Open/Export dialogs, live macOS Finder double-click launch (`Alpana.app`), and Dock right-click menus could not be interactively clicked inside a headless QA audit.
- **Universal 2 (`arm64` + `x86_64`) Bundle & `check-minos`:** Not built during this read-only audit (`cargo xtask bundle` skipped to avoid modifying bundle artifacts); Intel macOS 10.12 compatibility (`UniformTypeIdentifiers` weak linking) requires release CI verification.
- **Offline Dependency CVE/License Audit:** `cargo-audit` and `cargo-deny` binaries are not installed in this environment.
- **Oracle Run Completion:** `alp-diagrams` Puppeteer oracle tests fail inside the default sandbox (`EPERM 127.0.0.1`); unsandboxed `oracle_kinds` confirmed 12/19 diagram kinds cleanly (`flowchart` through `usecase`) before the remaining 7 kinds were stopped cleanly due to sequential Puppeteer batch runtime.
- **Cross-Browser Matrix:** Marked **N/A** (native macOS OpenGL desktop binary, not a web application).

---

## 14. Recommended Remediation Roadmap

### Phase 1 — Release Blockers (Must Fix Before Any Release Candidate)
1. **`BUG-001` (P0):** Intercept `close_requested()` in `App` to prompt Save / Don't Save / Cancel for every dirty tab before closing/quitting.
2. **`BUG-016` (P1):** Allow `.mmd`/text file selection cleanly in macOS `NSOpenPanel` (`open_dialog`, removing or broadening the restrictive `rfd` extension filter).
3. **`BUG-002` (P1):** Clear/reconcile `Gallery::selected` whenever `filter` or `query` hides the active card.
4. **`BUG-003` (P1):** Scale `Camera::zoom` proportionally inside `render_scene_rgba` when diagram bounds exceed `8192 px` at `2×` (or move rasterization off UI thread with progress/warning).
5. **`BUG-004` (P1):** Fix Dark Mode Architecture HLD line/text visibility, adaptive Architecture label visibility on Fit-all zoom, and Gantt bar label WCAG contrast.

### Phase 2 — High-Value Hardening & Usability Fixes
6. **`BUG-005` & `BUG-006`:** Sanitize `mermaid_with_icon_packs` stems, unify exports onto atomic temp-file writes, honor selected file filter/default extension, and add `File > Export…` to `muda` menu.
7. **`BUG-007` & `BUG-008`:** Fix Sequence `&amp;`/`#59;` round-trip corruption and emit diagnostics on Quadrant out-of-range coordinates (`<0` or `>1`).
8. **`BUG-009`, `BUG-010` & `BUG-017`:** Add `ScrollArea::horizontal()` to `doc_tabs`, wire `prefs.recent_files` into File menu/Gallery, display status errors for invalid CLI file paths, and ship/verify `Alpana.app` bundle `Info.plist` LaunchServices association for `.mmd`/`.mermaid`.

### Phase 3 — Visual Polish, I18n & CI Gates
9. Resolve `BUG-011`–`BUG-015` (Minimap margin/avoidance, About modal layout & copy review against `CLAUDE.md`, Quadrant `"N"` clip, dark disabled text contrast, `dropped_files` handler, `cargo deny`/`cargo audit` in CI, full `cargo xtask ci` + `bundle`).

---

## 15. Final Verdict

### **VERDICT: NO-GO**

Alpana has an impressive diagramming, layout, and rendering engine, and the recent UI overhaul substantially improved visual polish. However, **silent data loss on window close/quit (`BUG-001`, P0)** combined with **Gallery type-selection desync (`BUG-002`, P1)**, **silent cropping on oversized PNG exports (`BUG-003`, P1)**, and **fit-zoom/contrast failures on Architecture and Gantt diagrams (`BUG-004`, P1)** pose unacceptable functional and data-integrity risks to end users. Complete Phase 1 and Phase 2 fixes, then re-run `cargo xtask ci`, `qa/qa_runner`, and a live `Alpana.app` quit/export regression pass before issuing a **GO** certification.

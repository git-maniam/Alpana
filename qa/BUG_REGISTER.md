# Alpana — Consolidated Bug Register

Entries include the original audit findings from code inspection, automated tests and visual inspection, as well as subsequent user reports. The original audit was read-only; some findings have since been addressed in the application.

---

## Severity Summary
- **P0 (Critical):** 2
- **P1 (High):** 4
- **P2 (Medium):** 7
- **P3 (Low):** 3
- **P4 (Informational):** 2  
*(Total: 18 logged items — including one new user-reported defect and 2 informational/compliance observations)*

## Remediation progress

The entries below retain the original audit evidence. See [REMAINING_WORK_SPEC.md](REMAINING_WORK_SPEC.md) for the current handoff and verification steps. Subsequent changes include:

- **Implemented, awaiting live interactive verification:** BUG-001 window close, menu Quit and Dock Quit; BUG-016 native Open dialog; BUG-018 save/reopen sequence; BUG-006 native Export panel interaction; BUG-013 save conflict prompts; BUG-015 Finder file drop; QA-018 native Open/Save/Export panel defaults.
- **Implemented and verified (unit/QA runner):** BUG-002, BUG-003, BUG-005, BUG-007, BUG-008, QA-018 helpers (`dialog_start_dir`, `document_file_stem`), QA-019 (`close_tab` and `open_gallery` status clearing); `cargo test --workspace --offline`, `qa_runner` (22/22 pass), and `run_cli_and_visual_audit.py` (`CLI-01`..`CLI-07` exit 0) all pass.
- **Implemented and visually verified via offscreen `ALPANA_SCREENSHOT` captures:** BUG-004 architecture fit-zoom labels and dark-mode contrast + Gantt Light dark-ink bar labels; BUG-009 multi-tab overflow layout with 14 open tabs keeping active tab and `+` accessible; BUG-010 CLI missing/directory status errors (Recent menu still needs interactive click-through); BUG-011/012 Quadrant minimap non-overlap, `"Need to promote"` glyph top-clipping fix, About modal dim backdrop / heading / spacing, disabled `handDrawnSeed` contrast in Dark Mode, and `Document title` vs `Diagram title` separation in Inspector.
- **Built, awaiting Finder/LaunchServices registration or scoped design:** BUG-017 Universal 2 ad-hoc-signed bundle (`target/bundle/Alpana.app`) rebuilt via `cargo xtask bundle` (not yet installed/registered in Finder); BUG-014 (`fluent-rs` localization and branding/content alignment require scoped design decision).

---

## P0 — Critical

### BUG-001: Window Close (`⌘Q` / Red Close Button) Silently Discards All Unsaved Changes Across Tabs
- **Module / Screen:** `alp-app` Window Lifecycle (`crates/alp-app/src/main.rs`)
- **Category:** Functional / Data Loss
- **Severity / Priority:** P0 — Critical / Blocker
- **Preconditions:** Open 1 or more documents and edit canvas or Code tab without saving (dirty indicator `•` visible).
- **Steps to Reproduce:**
  1. Launch Alpana (`target/debug/Alpana`).
  2. Edit a diagram on Canvas or in Code tab so the tab is dirty.
  3. Click the macOS red window Close button or press `⌘Q` (Quit).
- **Expected Behaviour:** Window close should intercept `close_requested()` (`ViewportCommand::CancelClose`), iterate dirty tabs, prompt the user to Save / Don't Save / Cancel, and abort closing if Cancel is chosen (matching `App::close_tab` on `⌘W`).
- **Actual Behaviour:** `eframe::App` exits immediately without checking `ctx.input(|i| i.viewport().close_requested())` or prompting for unsaved tabs; all unsaved edits are silently lost.
- **Reproducibility:** Always
- **Evidence:** `grep -rn "close_requested\|CancelClose\|ConfirmClose" crates/` returns 0 hits; only `App::close_tab` (`crates/alp-app/src/main.rs:359-384`) implements the `YesNoCancel` dialog.
- **Probable Root Cause:** `impl eframe::App for App` omits close-request interception.
- **Recommended Remediation:** Handle `ctx.input(|i| i.viewport().close_requested())` inside `App::logic`/`App::ui`, cancel close when any tab has unsaved changes, and run the save prompt queue cleanly before exiting.
- **Related Test Case:** `TC-SESSION-02`

### BUG-018: Canvas Objects Disappear After Saving and Reopening a Diagram
- **Module / Screen:** Canvas editing and file save/open; affected component not yet identified.
- **Category:** Functional / Data Loss
- **Severity / Priority:** P0 — Critical / Blocker
- **Preconditions:** Create a diagram and add objects on the canvas.
- **Steps to Reproduce:**
  1. Create a Flowchart TD diagram, add one or two objects, and connect them.
  2. Switch to the Mermaid code view and verify the code is displayed.
  3. Save the file as `Untitled`, then close the tab.
  4. Reopen the saved file.
- **Expected Behaviour:** All added objects and their connections remain in the reopened diagram.
- **Actual Behaviour:** The objects added before saving are missing after reopening.
- **Scope / Evidence:** User-reported during live testing; also observed with Event Modeling and Block diagrams. The user reports the issue occurs across diagram types.
- **Investigation:** A save before canvas-to-code synchronization could overwrite newer canvas edits with the stale code buffer. This race has been fixed and covered by disk round-trip tests for Flowchart, Block and Event Modeling. The exact reported sequence after the code view has fully synchronized still needs live UI verification.
- **Status:** Partially addressed; retain as a P0 until the reported workflow has been verified live.

---

## P1 — High

### BUG-002: Gallery Category Filter Change Leaves Off-Filter Card Selected and `Create` Enabled for Hidden Diagram Type
- **Module / Screen:** `alp-ui` Gallery (`crates/alp-ui/src/gallery.rs`)
- **Category:** Functional / UI State Desync
- **Severity / Priority:** P1 — High
- **Preconditions:** Gallery ("New Diagram") is open.
- **Steps to Reproduce:**
  1. Select "Flowchart" under "All" or "Flow & Process".
  2. Click "Architecture" in the left category sidebar (or type a search query hiding Flowchart).
  3. Observe the footer and click `Create`.
- **Expected Behaviour:** Changing `filter` or `query` clears (or updates) `self.selected` whenever the previously selected index is no longer visible in `groups()`, disabling `Create` until a visible card is picked.
- **Actual Behaviour:** `Gallery::set_filter` (`crates/alp-ui/src/gallery.rs:327-329`) updates `self.filter` without validating `self.selected`; `Create` stays active for the hidden card and creates a `Flowchart` while viewing `Architecture`.
- **Reproducibility:** Always
- **Evidence:** `qa_runner::FUNC-01` (`FAIL: selected=Some(0) visible=[14, 23, 24, 25, 26] create_when_hidden=Some("Create { kind: flowchart }")`); screenshot `qa/evidence/screenshots/01_gallery_light.png` showing `Architecture` view with no visible card highlighted yet `Template: Flowchart grid | Agentflow grid` and enabled `Create`.
- **Probable Root Cause:** `Gallery::set_filter` and `Gallery::set_query` do not reconcile `self.selected` against visible `groups()`.
- **Recommended Remediation:** Clear `self.selected = None` (or auto-select first visible card if appropriate) whenever `selected` is absent from `groups()`.
- **Related Test Case:** `TC-GAL-04`

### BUG-003: 2× Software PNG Export Silently Crops Diagrams Larger Than `4096 pt` Wide or Tall
- **Module / Screen:** `alp-canvas` PNG Export (`crates/alp-canvas/src/paint.rs:392-410`)
- **Category:** Export / Data Loss
- **Severity / Priority:** P1 — High
- **Preconditions:** Diagram scene bounding box exceeds `4096 pt` in width or height (e.g., wide Sequence, Timeline, Gantt, or multi-tier Architecture diagram).
- **Steps to Reproduce:**
  1. Open or generate a diagram whose bounds are `5000 × 300 pt`.
  2. Export as `.png` via Export (`export_rgba(ctx, 2.0)` -> `render_scene_rgba`).
- **Expected Behaviour:** Either scale `Camera::zoom` down proportionally so the entire scene fits inside the `8192 px` max raster dimension, or warn the user that the export exceeds the maximum bitmap resolution.
- **Actual Behaviour:** `px_w` clamps at `8192` while `cam.zoom` stays `1.0`, silently discarding the rightmost `904 pt` (`1808 px` at 2×) from the PNG file.
- **Reproducibility:** Always
- **Evidence:** `qa_runner::FUNC-03` (`FAIL: world=5000x300 scale=2.0 output=8192x600 cropped_at_zoom_1=true`).
- **Probable Root Cause:** Hardcoded `cam = Camera { origin: bounds.origin(), zoom: 1.0 }` decouples camera scale from clamped `(px_w, px_h)`.
- **Recommended Remediation:** Set `effective_scale = scale.min(8192.0 / w_pt).min(8192.0 / h_pt)` and pass `Camera { origin: bounds.origin(), zoom: (effective_scale / scale) as f64 }` (or match `fit_camera`).
- **Related Test Case:** `TC-EXP-03`

### BUG-004: Architecture Fit-to-Screen Hides All Labels and Gantt Light Bars Have Poor Text Contrast
- **Module / Screen:** `alp-diagrams` / `alp-canvas` / `alp-render` (`architecture`, `gantt`)
- **Category:** UI/UX / Readability & Accessibility
- **Severity / Priority:** P1 — High
- **Preconditions:** Open `corpus/architecture/x-hld-aws-three-tier.mmd` (Light or Dark mode) or `corpus/gantt/001-a-note-to-users.mmd` (Light mode).
- **Steps to Reproduce:**
  1. Launch Alpana with `corpus/architecture/x-hld-aws-three-tier.mmd` in Dark Mode or Light Mode.
  2. Observe default fit-to-screen render (`27%` zoom).
  3. Open `corpus/gantt/001-a-note-to-users.mmd` in Light Mode and inspect task labels.
- **Expected Behaviour:** Architecture service & group names remain identifiable or show adaptive LOD labels; dark appearance provides legible contrast; Gantt bar labels satisfy ≥ 4.5:1 / ≥ 3:1 contrast.
- **Actual Behaviour:** At `27%` zoom (`14 * 0.27 = 3.78 px < min_text_px`), 100% of AWS service and group labels disappear; in Dark Mode group lines/icons sit low-contrast against `#14161A`; Light Mode Gantt renders pale text on light periwinkle bars (`Another task`, `another task`).
- **Reproducibility:** Always
- **Evidence:** `qa/evidence/screenshots/04_canvas_arch_hld_dark.png`, `08_arch_hld_light.png`, `03_canvas_multitab_light.png`.
- **Probable Root Cause:** Static `min_text_px` cull at low fit-to-view zoom + Mermaid `default` theme colors applied without appearance luminance adaptation in `architecture`/`gantt`.
- **Recommended Remediation:** Clamp `Gantt` bar label contrast using adaptive luminance check (as done for Gantt sections in QA-014), adapt architecture `default` theme to dark canvas when app appearance is Dark, and lower/adaptive-draw header labels on fit-all Architecture zoom.
- **Related Test Case:** `TC-UX-02`

### BUG-016: `.mmd` Files Are Unselectable (Greyed Out) in macOS System "Open File" Dialog
- **Module / Screen:** `alp-app` File Open Dialog (`crates/alp-app/src/main.rs:457-464`)
- **Category:** Functional / File Handling (macOS Native Dialog)
- **Severity / Priority:** P1 — High
- **Preconditions:** Alpana is open (Gallery `Open File…` button or `File > Open…` / `⌘O`), with `.mmd` files present on disk (e.g., `corpus/`).
- **Steps to Reproduce:**
  1. Launch Alpana (`target/debug/Alpana`).
  2. Click `Open File…` in the Gallery footer (or press `⌘O`).
  3. Navigate to a directory containing `.mmd` files in the macOS `NSOpenPanel`.
- **Expected Behaviour:** `.mmd`, `.mermaid`, and `.md` diagram files are enabled and selectable in the system Open File dialog.
- **Actual Behaviour:** `.mmd` files appear greyed out and cannot be selected in the macOS system dialog box.
- **Reproducibility:** Always (user-confirmed in live app test session)
- **Evidence:** User live test report (2026-12-12); source inspection of `crates/alp-app/src/main.rs:458-460` and `rfd 0.18.0` (`panel_ffi.rs:135-149`).
- **Probable Root Cause:** `open_dialog` passes `.add_filter("Mermaid", &["mmd", "mermaid", "md"])` to `rfd::FileDialog` (`rfd 0.18.0`), which calls macOS's deprecated `NSSavePanel::setAllowedFileTypes:` (`panel_ffi.rs:147`). On macOS without an active LaunchServices UTI registration (`UTExportedTypeDeclarations` only lives in `Alpana.app/Contents/Info.plist`, not the raw binary) or when `.mmd` conflicts with dynamic/unknown UTIs, `NSOpenPanel` greys out `.mmd` files — and there is no fallback `"All Files"` option or unfiltered picker.
- **Recommended Remediation:** Allow `"All Supported / Text"` or omit restrictive extension filtering on `open_dialog` on macOS (or add `"txt"` + remove `add_filter` / provide a fallback filter) and validate extension/UTF-8 via `alp_io::load(&p)`, plus bundle-register `in.alpana.mermaid` (`UTType`).
- **Related Test Case:** `TC-IO-07`

---

## P2 — Medium

### BUG-005: Path Traversal / Dot-Stem Filenames Accepted Unsanitized in `alp_export::mermaid_with_icon_packs`
- **Module / Screen:** `alp-export` (`crates/alp-export/src/lib.rs:26-50`)
- **Category:** Security / File Handling
- **Severity / Priority:** P2 — Medium
- **Preconditions:** Any caller invokes `mermaid_with_icon_packs(name, source, codes)` with traversal characters or `.`/`..`.
- **Steps to Reproduce:** Call `mermaid_with_icon_packs("../escape", ...)` or `mermaid_with_icon_packs(".", ...)`.
- **Expected Behaviour:** Reject or sanitize `..`, `/`, `\`, and dot stems before constructing relative output paths.
- **Actual Behaviour:** Emits `../escape.mmd`, `../escape.icons/aws.json`, `..mmd`, `..icons/aws.json`.
- **Reproducibility:** Always
- **Evidence:** `qa_runner::SEC-06` (`FAIL`).
- **Recommended Remediation:** Sanitize `name` inside `mermaid_with_icon_packs` to strip path separators, `..`, and leading dots, falling back to `"diagram"`.
- **Related Test Case:** `TC-SEC-06`

### BUG-006: Non-Atomic Export Writes, Silent Extension Fallthrough, Silent `.icons/` Overwrite, and Missing `File > Export…` Menu Item
- **Module / Screen:** `alp-app` (`crates/alp-app/src/main.rs:194-212, 496-606`)
- **Category:** File I/O / Usability
- **Severity / Priority:** P2 — Medium
- **Preconditions:** Any non-empty diagram open.
- **Steps to Reproduce:**
  1. Open `File` menu in menu bar — observe no `Export…` command exists (unavailable cleanly in Code tab without toolbar Export).
  2. Trigger Export and enter a filename with SVG selected or missing extension (e.g. `mychart`), or export `.mmd` twice into the same folder with pre-existing `<name>.icons/` files.
- **Expected Behaviour:** `File > Export…` available in menu; atomic temp-file writes (`alp_io::save_atomic`); explicit format awareness; prompt before clobbering existing `<name>.icons/` directory contents.
- **Actual Behaviour:** Uses raw `std::fs::write`/`File::create`, falls back silently to PNG binary bytes whenever extension != `svg`/`mmd`, and overwrites `<name>.icons/*.json` & `README.md` unprompted.
- **Reproducibility:** Always
- **Evidence:** `crates/alp-app/src/main.rs:194-212`, `511-601`.
- **Related Test Case:** `TC-EXP-01`, `TC-EXP-04`

### BUG-007: Sequence Diagram Label Round-Trip Fails on Semicolons/Entities (`&amp;` -> `&amp#59;`, `#35;` Never Unescaped)
- **Module / Screen:** `alp-diagrams/src/sequence`
- **Category:** Functional / Data Integrity
- **Severity / Priority:** P2 — Medium
- **Preconditions:** Sequence diagram open with a participant/actor/note/message element.
- **Steps to Reproduce:**
  1. Edit a Sequence message or actor label to `"#1 <b>x</b> &amp;"` or `"a; b"`.
  2. Read back model property `label` and view canvas/serialized text.
- **Expected Behaviour:** Entity encoding/decoding round-trips clean labels without double-escaping `&amp;` into `&amp#59;` or leaving raw `#35;`/`#59;` codes in user-visible model labels.
- **Actual Behaviour:** Editing `"#1 <b>x</b> &amp;"` stores `"#35;1 <b>x</b> &amp#59;"` and reads back `"#35;1 <b>x</b> &amp#59;"`.
- **Reproducibility:** Always
- **Evidence:** `qa_runner::FUNC-07` (`FAIL: sequence_entity_got=Some("#35;1 <b>x</b> &amp#59;")`) and `target/qa/labels.md:21-89`.
- **Recommended Remediation:** Escape `&` only when not already part of an entity (or decode `#35;`/`#59;` consistently in `sequence` parser display text while protecting existing `&amp;`).
- **Related Test Case:** `TC-DIAG-SEQ-02`

### BUG-008: Quadrant Chart Accepts Out-of-Range Coordinates (`[-0.5, 1.8]`) With Zero Validation Diagnostics
- **Module / Screen:** `alp-diagrams/src/quadrant/parser.rs`
- **Category:** Validation / Boundary Handling
- **Severity / Priority:** P2 — Medium
- **Preconditions:** Open a `quadrantChart` diagram.
- **Steps to Reproduce:** Enter `P1: [-0.5, 1.8]` in the Code tab (Mermaid Quadrant Chart specification restricts coordinates to `[0.0, 1.0]`).
- **Expected Behaviour:** Parser emits a warning/error diagnostic noting coordinates must fall within `0.0..=1.0` (while optionally clamping safely for display).
- **Actual Behaviour:** `analyze` returns zero diagnostics (`oor_handled=false`).
- **Reproducibility:** Always
- **Evidence:** `qa_runner::FUNC-04` (`FAIL: oor_handled=false`).
- **Related Test Case:** `TC-DIAG-QUAD-02`

### BUG-009: Multi-Document Tab Strip Overflows Off-Screen When Opening More Than ~11 Tabs
- **Module / Screen:** `alp-app` Document Tabs (`crates/alp-app/src/main.rs:1271-1365`)
- **Category:** UI/UX / Responsiveness
- **Severity / Priority:** P2 — Medium
- **Preconditions:** Minimum or default window width (`980–1100 pt`).
- **Steps to Reproduce:** Open 12+ files or create 12+ new tabs (`⌘N`).
- **Expected Behaviour:** Tab strip scrolls horizontally or offers an overflow switcher so all tabs and the `+` button remain reachable.
- **Actual Behaviour:** Each tab enforces minimum `96.0 pt` width inside a non-scrolling `horizontal_centered` layout (`12 × 96 = 1152 pt > 1100 pt`), clipping trailing tabs and the `+` button off the right edge.
- **Reproducibility:** Always (static calculation & layout inspection)
- **Evidence:** `crates/alp-app/src/main.rs:1278-1364`.
- **Related Test Case:** `TC-TAB-03`

### BUG-010: `recent_files` Preference Tracking Has No UI Surface; Missing/Directory CLI Args Are Silently Ignored
- **Module / Screen:** `alp-app` Startup & File Menu (`crates/alp-app/src/prefs.rs`, `main.rs:1592-1596`)
- **Category:** Functional / Preferences & CLI
- **Severity / Priority:** P2 — Medium
- **Preconditions:** Open/save files, or launch `Alpana` with a non-existent filename or directory path.
- **Steps to Reproduce:**
  1. Open and save `.mmd` files; check `File` menu and Gallery — no Recent Files list exists anywhere despite `Prefs::add_recent` persisting up to 10 paths.
  2. Run `Alpana /nonexistent/file.mmd` or `Alpana corpus/`.
- **Expected Behaviour:** Expose `Open Recent` in File menu or Gallery; report a status/error message when a CLI path does not exist or is a directory.
- **Actual Behaviour:** `recent_files` is write-only dead state (`grep -rn "recent_files"` shows zero UI readers); `.filter(|p| p.is_file())` silently drops missing paths/directories and opens Gallery cleanly (`CLI-02`, `CLI-03`).
- **Reproducibility:** Always
- **Evidence:** `grep -rn "recent_files" crates/`, `qa/scripts/run_cli_and_visual_audit.py` (`CLI-02`, `CLI-03`).
- **Related Test Case:** `TC-CLI-02`, `TC-PREF-01`

### BUG-017: `.mmd` Files Are Not Associated With the Alpana App in macOS Finder / LaunchServices
- **Module / Screen:** `alp-app` / `xtask` macOS Bundle & Packaging (`xtask/src/main.rs:106-163`)
- **Category:** Platform Integration / File Association
- **Severity / Priority:** P2 — Medium
- **Preconditions:** `.mmd` diagram file exists on macOS disk.
- **Steps to Reproduce:**
  1. Double-click a `.mmd` file in Finder or inspect its "Open With" associations (`Get Info`).
- **Expected Behaviour:** `.mmd` (and `.mermaid`) files declare an active association with `Alpana.app` (`in.alpana.mermaid`), appear with Alpana in "Open With", and launch/open cleanly inside Alpana via `application:openFiles:`.
- **Actual Behaviour:** `.mmd` files are not associated with Alpana in Finder / LaunchServices.
- **Reproducibility:** Always
- **Evidence:** User live test report (2026-12-12); `ls -la target/bundle/` confirms no `Alpana.app` bundle exists after normal builds; `Info.plist` (`CFBundleDocumentTypes` + `UTExportedTypeDeclarations`) is only emitted by `cargo xtask bundle` (`xtask/src/main.rs:106-163`), not embedded/installed by default, and no Finder/LaunchServices registration check ran.
- **Probable Root Cause:** Standard `cargo build` produces a bare Mach-O binary (`Alpana`) without an `.app` bundle / `Info.plist` (`CFBundleDocumentTypes` / `UTExportedTypeDeclarations`), and no `Alpana.app` bundle or DMG/installer has been built and registered with macOS LaunchServices.
- **Recommended Remediation:** Ship and distribute Alpana as a signed `Alpana.app` bundle (via `cargo xtask bundle` / DMG), verify `Info.plist` `CFBundleDocumentTypes` + `UTExportedTypeDeclarations` registration with LaunchServices (`lsregister` / Finder open-file verification), and optionally support `Info.plist` embedding for dev runs where practical.
- **Related Test Case:** `TC-OSX-01`

---

## P3 — Low

### BUG-011: Bottom-Right Minimap Overlaps Quadrant Axis Labels & About Modal Overlaps Toolbar Without Backdrop Dim
- **Module / Screen:** `alp-canvas` Minimap, `alp-app` About Modal, `alp-ui` Palette Footer
- **Category:** UI/UX / Visual Overlap
- **Severity / Priority:** P3 — Low
- **Steps to Reproduce & Evidence:**
  1. Open `corpus/quadrant/001-example.mmd` at default Fit zoom (`98%`) — Minimap (`180×120`) occludes `"High Reach"` X-axis label (`qa/evidence/screenshots/10_quadrant_dark.png`).
  2. Open `About Alpana` (`06_about_window.png`) — centered dialog slightly clips over the top toolbar band (`Canvas | Code`), repeats `"About Alpana"` in window header and body heading, and shows spacing typo `( Kolam - Floor Decoration)` (`resources/about/ABOUT.md:7`).
  3. Open Flowchart empty canvas (`07_empty_canvas.png`) — `Text block` palette card is clipped at bottom border directly above a pixelated `"MAKE IN INDIA"` raster mark.
- **Reproducibility:** Always
- **Related Test Case:** `TC-UX-03`, `TC-UX-04`

### BUG-012: Quadrant Title `"Need"` Glyph Top Clipping, Dark Mode Disabled Field Contrast, and `General > Title` Desync
- **Module / Screen:** `alp-canvas`, `alp-ui` Inspector
- **Category:** UI/UX / Typography & Field Mapping
- **Severity / Priority:** P3 — Low
- **Steps to Reproduce & Evidence:**
  1. In `qa/evidence/screenshots/10_quadrant_dark.png` & `03_canvas_multitab_light.png`, `"Need to promote"` top edge flattens so `"Need"` reads `"I leed"`.
  2. In `04_canvas_arch_hld_dark.png`, disabled `handDrawnSeed | 0` text contrast is nearly unreadable against dark `#14161A` field fill.
  3. In `03_canvas_multitab_light.png` and `10_quadrant_dark.png`, Inspector `General > Title` displays `"Untitled"` even though the active Gantt/Quadrant canvas displays `"A Gantt Diagram"` / `"Reach and engagement of campaigns"`.
- **Reproducibility:** Always
- **Related Test Case:** `TC-UX-05`

### BUG-013: UTF-16 Text Files Misreported as `"binary"` & Missing External-Edit Conflict Check on Save
- **Module / Screen:** `alp-io` (`crates/alp-io/src/lib.rs:45`), `alp-app` (`main.rs:484`)
- **Category:** Error Handling / Data Integrity
- **Severity / Priority:** P3 — Low
- **Steps to Reproduce & Evidence:** Passing a valid UTF-16LE BOM `.mmd` file (`CLI-06`) hits `body.contains(&0)` and reports `"file is binary or not valid UTF-8"` rather than offering encoding guidance or UTF-16 decoding. Additionally, `App::save` checks no file modification timestamp before atomically overwriting if edited concurrently on disk.
- **Reproducibility:** Always
- **Related Test Case:** `TC-IO-04`, `TC-IO-06`

---

## P4 — Informational

### BUG-014: Unimplemented `fluent-rs` Localization Framework & `CLAUDE.md` Content/Brand Drift
- **Module / Screen:** Repository-wide (`alp-ui`, `alp-app`, `resources/about/ABOUT.md`)
- **Category:** Technical Debt / Policy Consistency
- **Severity / Priority:** P4 — Informational
- **Observation:** `CLAUDE.md:48` mandates `"UI strings live in Fluent (fluent-rs) files"`, but `fluent` does not appear anywhere in `Cargo.toml` or `crates/` (all UI strings are hardcoded English constants). Additionally, `CLAUDE.md:52` states `"no religious or political symbols"`, whereas `resources/about/ABOUT.md:7,31-34` includes religious and nationalistic/political statements alongside the `"MAKE IN INDIA"` footer emblem.
- **Evidence:** `grep -rn "fluent"` = 0 hits; `qa/evidence/screenshots/06_about_window.png`, `07_empty_canvas.png`.

### BUG-015: No Drag-and-Drop File Opening Into Window & `file_loading` Doesn't Warn When Unknown Diagram Falls Back Quietly
- **Module / Screen:** `alp-app` (`crates/alp-app/src/main.rs`)
- **Category:** UX Enhancement
- **Severity / Priority:** P4 — Informational
- **Observation:** `eframe::InputState::raw.dropped_files` is unhandled; dragging `.mmd` files from Finder onto the editor canvas/gallery does nothing (only Dock drop, `File > Open…`, and CLI args work).

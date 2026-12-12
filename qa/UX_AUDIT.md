# Alpana — UI/UX & Accessibility Audit

**Audit Date:** 2026-12-12  
**Visual Evidence Directory:** `qa/evidence/screenshots/` (10 captures across Light/Dark, Gallery, Multi-Tab Canvas, Code+Problems, About, Empty Canvas)

---

## 1. Visual Consistency & Surface System Evaluation

### Strengths Observed
- **Crisp Studio Chrome (`main.rs`, `tokens.json`, `chrome.rs`):** Light and dark appearances share a clean visual hierarchy: deep slate header (`#1E222A` / `#111317`), neutral cool-white/slate docked panels (`#F7F8FA` / `#1E2127`), bright canvas (`#FFFFFF` / `#14161A`) with subtle architectural dot grid, cleanly separated active pills (`Canvas | Code`, `Select | Hand`, `Element | Diagram`), and legible disabled `Create` button (`01_gallery_light.png`, `02_gallery_dark.png`).
- **2-Column Labeled Shape Palette (`palette.rs`):** Cards with category-tinted icons and centered text labels (`03_canvas_multitab_light.png`, `07_empty_canvas.png`, `10_quadrant_dark.png`) clearly communicate each shape's function without hover guesswork.
- **Card-Grouped Inspector (`inspector.rs`):** Full-width rounded cards (`General`, `Appearance`, diagram section, `Accessibility`) prevent label truncation (`handDrawnSeed` now fits cleanly on `96 pt` column).
- **Responsive Band Distribution (`main.rs:540-590`):** Left document/view tabs, centered tool pill, and right zoom/arrange/export/sidebar controls dynamically clamp gaps on narrower viewports, backed by a `980×620` minimum window floor.

---

## 2. Visual, Layout & Usability Defects Discovered

### UX-1 (P1 High — Contrast & Visibility): Architecture HLD Dark Canvas & Pale Gantt Bars
- **Evidence:** `qa/evidence/screenshots/04_canvas_arch_hld_dark.png`, `08_arch_hld_light.png`, `03_canvas_multitab_light.png`
- At default fit-to-screen zoom (`27%` on `corpus/architecture/x-hld-aws-three-tier.mmd`), `paint_scene_min_text` culls all text smaller than the screen pixel threshold. Every AWS service box and VPC/Subnet boundary appears completely unlabelled on first open.
- In Dark Mode (`04_canvas_arch_hld_dark.png`), diagrams without explicit dark `theme: dark` frontmatter still paint muted/low-contrast frame strokes against `#14161A`.
- In Light Mode Gantt (`03_canvas_multitab_light.png`), small white labels inside pale lavender task bars (`Another task`, `another task`) sit below comfortable 3:1 contrast.

### UX-2 (P1 High — Selection Desync): Gallery Category Filter Keeps Hidden Card Active
- **Evidence:** `qa/evidence/screenshots/01_gallery_light.png`, `qa_runner::FUNC-01`
- In `01_gallery_light.png`, switching to `Architecture` displays 5 cards with zero visible selection outline, yet the footer displays `Template: Flowchart grid | Agentflow grid` and an enabled `Create` button that creates a hidden `Flowchart` diagram.

### UX-3 (P2 Medium — Overlay Occlusion): Minimap Masks Diagram Content & About Modal Overlaps Toolbar
- **Evidence:** `qa/evidence/screenshots/10_quadrant_dark.png`, `06_about_window.png`
- On `corpus/quadrant/001-example.mmd` (`98%` fit zoom), the bottom-right `180×120` Minimap sits directly on top of the right side of the X-axis arrow and `"High Reach"` label.
- The `About Alpana` modal (`06_about_window.png`) centers over the top threshold band (`Canvas | Code`, `Select | Hand`) without a dimming scrim, duplicates `"About Alpana"` in both the macOS-style window title bar and the scrollable body, and contains typo `( Kolam - Floor Decoration)`.

### UX-4 (P2 Medium — Horizontal Overflow): Unscrollable Document Tab Strip
- **Evidence:** Static analysis of `crates/alp-app/src/main.rs:1278-1365` + `03_canvas_multitab_light.png`
- Tabs shrink down to a `96 pt` floor inside `ui.horizontal_centered`, with no horizontal scroll container or overflow menu. Beyond 11–12 open files on a `1100 pt` window, tabs and the `+` button push past the right viewport edge.

### UX-5 (P2/P3 — Control Polish & Affordances):
- **Palette Footer Clutter & Clipping (`07_empty_canvas.png`, `06_about_window.png`):** In `Flowchart`, `Text block` is half-clipped above the bottom footer; the `"MAKE IN INDIA"` emblem rasterizes too small to read the fine bottom caption cleanly.
- **Disabled Control Contrast in Dark Mode (`04_canvas_arch_hld_dark.png`, `09_timeline_dark.png`):** Disabled `handDrawnSeed | 0` text in `Appearance` has very low luminance contrast on `#14161A`.
- **Quadrant `"N"` Top-Edge Rendering (`10_quadrant_dark.png`, `03`):** `"Need to promote"` top diagonal stroke fades/clips visually so `"Need"` resembles `"I leed"` at default zoom.
- **Inspector `General > Title` vs Body `title` (`03_canvas_multitab_light.png`):** Gantt and Quadrant charts render their diagram-level `title ...` statement on canvas, while `General > Title` in the Inspector reads `Untitled` (YAML frontmatter `title`), confusing users who edit `General > Title` expecting the canvas header to update.
- **Code Tab Ergonomics (`05_code_problems_light.png`):** Lacks in-tab Format/Wrap/Find-Replace controls and YAML frontmatter (`--- title: Node ---`) renders uncolored compared to the diagram body.
- **Missing Menu Paths (`main.rs:180-255`):** `Export…`, `Open Recent`, and `Edit` (`Undo`/`Redo` discoverability, intentionally omitted due to winit shortcut routing per comment) are missing from the macOS menu bar.

---

## 3. Accessibility Audit

| Check Area | Finding | Status |
|---|---|---|
| **Keyboard Shortcuts** | App supports `⌘N`, `⌘O`, `⌘S`, `⇧⌘S`, `⌘W`, `⌘1`/`⌘2`, `⌘=`/`⌘-`/`⌘0`, `⇧⌘1`, `⇧⌘L`, `⇧⌘E`, `V`/`H` tools, `Ctrl+Space` code completion. | **GOOD** |
| **Screen Reader / AccessKit Labels** | `chrome.rs`, `palette.rs`, `inspector.rs`, `menu_item`, `status_chip` emit explicit `WidgetInfo` roles, `selected` flags, and tooltips (verified by 38 `panels.rs` + 13 `gallery.rs` `egui_kittest` tests). | **PASS** |
| **macOS Reduce Motion** | `macos::reduce_motion_enabled()` polls `accessibilityDisplayShouldReduceMotion` every 1s and disables animated lotus tracing / bloom transitions via `alp_canvas::set_reduce_motion`. | **PASS** |
| **Focus Rings** | Custom `focus_ring` painted on keyboard focus in `chrome.rs`, `palette.rs`, `inspector.rs`, `main.rs`. | **PASS** |
| **Text / UI Contrast** | Core chrome meets WCAG AA (`theme/tests.rs`), EXCEPT disabled `handDrawnSeed` in Dark Mode, pale Gantt bar labels (`~2.2:1`), and dark-mode Architecture HLD group strokes/Zoom-fit hidden text. | **PARTIAL** |
| **Localization (`fluent-rs`)** | Hardcoded English UI strings (`CLAUDE.md` specifies `fluent-rs`, currently unimplemented). | **GAP** |

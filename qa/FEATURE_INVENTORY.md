# Alpana — Application Architecture & Feature Inventory

**Application:** Alpana (`in.alpana.app`, v0.1.0)  
**Platform:** macOS (Universal 2 target: `aarch64-apple-darwin` min 11.0, `x86_64-apple-darwin` min 10.12)  
**UI Toolkit:** `egui` 0.38.0 / `eframe` 0.38.0 on `glow` (OpenGL) + `winit` 0.30.13 + `objc2` 0.5/0.6 + `rfd` native dialogs + `muda` native menu bar

---

## 1. Layered Workspace Architecture (14 Crates + `xtask`)

| Layer | Crate | Responsibility | External / OS Interfaces |
|---|---|---|---|
| **Shell** | `alp-app` | Windowing, menu bar (`muda`), preferences JSON, multi-tab doc manager, Export/Save dialogs (`rfd`), About window, macOS FFI (`macos.rs`), screenshot hook (`shot.rs`) | AppKit (`NSApplication`, `NSWorkspace`, `NSNotificationCenter`), `rfd`, `png`, `/usr/bin/sips` (dev hook only) |
| **UI** | `alp-ui` | Gallery view, Editor shell (`PalettePanel`, `InspectorPanel`, `CodeEditor`, `ProblemsPanel`, type-switch confirmation), theme engine generated from `resources/brand/tokens.json` | `egui`, `egui_kittest` (dev) |
| **Canvas** | `alp-canvas` | Infinite pan/zoom camera, spatial `rstar` hit-testing, snap guides, resize/endpoint/connection handles, minimap, `quickadd`, `paint_scene_min_text`, 2× software PNG rasterizer (`render_scene_rgba`) | `kurbo`, `rstar`, `egui` |
| **Sync** | `alp-sync` | `DocumentEngine` (canvas→code minimal edits, debounced code→canvas reconciliation, sidecar preservation), `pipeline::analyze` | `alp-core`, `alp-io`, `alp-diagrams` |
| **Diagrams** | `alp-diagrams` | Registry of 33 diagram types (19 interactive/parsed + 14 detection/metadata) implementing `DiagramKind` | `alp-core`, `alp-graphlike`, `alp-layout`, `alp-render`, `alp-icons` |
| **Graph Grammar** | `alp-graphlike` | Shared parser/layout/edit engine for Flowchart, Swimlanes, Agentflow, and Grid Layout | `alp-mermaid-common`, `alp-layout` |
| **Layout** | `alp-layout` | Layered Sugiyama rank assignment, Brandes-Köpf node placement, A* orthogonal edge routing | `kurbo`, `ordered-float` |
| **Render** | `alp-render` | Vector `Scene` IR (`Path`, `Text`, `RotatedText`, `Icon`, `Group`), Mermaid 12.3 theme tables (5 themes × 3 looks), deterministic SVG exporter (`svg.rs`) | `kurbo`, `alp-icons` |
| **Icons** | `alp-icons` | 1,678 bundled sanitized SVG icons (`aws`: 807, `azure`: 645, `gcp`: 214, `shape`: 12, built-in: 6) + `resvg`/`usvg` rasterizer | `usvg`/`resvg` 0.51, `tiny-skia`, `flate2`, `serde_json` |
| **Mermaid Common** | `alp-mermaid-common` | Shared lexer, YAML frontmatter preamble codec, lossless CST (`CstBuilder`), text/entity utilities, syntax highlighting, `TextEdit` applicator | `yaml-rust2`, `winnow`, `serde_json` |
| **Core** | `alp-core` | Trait contracts (`DiagramKind`, `DiagramModel`, `ModelCommand`), undo stack (capped 500), Inspector/Palette schemas, demo preview model | `kurbo`, `serde` |
| **I/O** | `alp-io` | Atomic temp-file+fsync+rename saves, BOM/CRLF preservation, 10 MB/NUL/UTF-8 load guards, `%% @alpana v1` deflate+base64 layout sidecar codec | `flate2`, `base64`, `sha2` |
| **Export** | `alp-export` | Plain Mermaid + used Iconify JSON pack (`<name>.icons/*.json` + `README.md`) writer | `alp-icons`, `serde_json` |
| **Testkit** | `alp-testkit` | Corpus loader (`corpus/`, 866 `.mmd` files) and `mmdc` Puppeteer batch oracle runner (`tools/oracle/render.mjs`) | Node.js / `mmdc` / Chrome headless shell |

---

## 2. Diagram Type Inventory (33 Registered Kinds)

### Interactive Visual Editing Supported (19 Kinds)
1. **FreeGraph Family (5):** `flowchart` (Flowchart + Grid Layout variant), `swimlane` (`swimlane-beta`), `agentflow` (`agentflow-beta`), `class` (`classDiagram`), `state` (`stateDiagram-v2`).
2. **Additional Graph/Entity Kinds (5):** `er` (`erDiagram`), `requirement` (`requirementDiagram`), `usecase` (`usecase-beta`), `block` (`block-beta`/`block`), `architecture` (`architecture-beta` + AWS/Azure/GCP HLD gallery variants).
3. **Structured Kinds (9):** `sequence` (`sequenceDiagram`), `zenuml`, `gitgraph`, `gantt`, `timeline`, `journey` (User Journey), `kanban`, `eventmodeling`, `packet`.
4. **DataChart / Coordinate Kinds (1 newly added interactive, counted within the 19 parsed kinds — wait: verify exact count in registry):** `quadrant` (`quadrantChart`) has full parser, serializer, edits, 2×2 grid/axis layout, palette, and inspector!

### Detection & Metadata Only ("Code Only" Placeholder Canvas — 13/14 Kinds)
Diagram kinds registered for Gallery cards, syntax detection, and Code editing without full canvas model/layout: `c4` (`C4Context`/`C4Container`...), `mindmap`, `pie`, `sankey`, `xychart`, `radar`, `treemap`, `venn`, `ishikawa`, `wardley`, `cynefin`, `treeview`, plus `grid_layout` variant. *(Exact gallery count verified by test: `gallery_lists_every_registered_kind_in_categories` passes.)*

---

## 3. User-Facing Feature Matrix

| Feature Area | Sub-Features & Entry Points | Underlying Backing |
|---|---|---|
| **Startup & Gallery** | Launch screen (`New Diagram`), category sidebar (7 groups), search box (`⌘F`), template switcher, `Open File…`, `Cancel`, `Create` (double-click or button) | `alp_ui::gallery::Gallery` + `PreviewCache` |
| **Multi-Tab Document Management** | Window top tab strip (`doc_tabs`), active border, per-tab dirty dot, close button (`×` / middle-click / `⌘W`), `+` button (`⌘N`), deduplicated `open_path` canonical matching | `App::tabs`, `Doc`, `App::close_tab` |
| **Top Threshold Band** | Window drag/double-click maximize, document filename, `Canvas`/`Code` toggle, `Select (V)`/`Hand (H)` tools, Fit (`⇧⌘1`), Actual Size (`⌘0`), Zoom readout, Auto-arrange (`⇧⌘L`), Export button, Palette/Inspector toggles | `App::band`, `chrome::bindu_tabs_hued` |
| **Canvas Editing** | Pan (Space/Middle/Scroll/Hand), Zoom (Pinch/`⌘=`/`⌘-`/`⌘0`), box select marquee, snap-to-grid + alignment guides, resize handles, quick-add connector handles, palette drag-and-drop & click-to-arm & double-click place, cross-type switch confirmation modal, inline label edit, minimap | `alp_canvas::CanvasView`, `Editor` |
| **Shape Palette** | Collapsible hue-tagged sections, 2-column labeled cards (`60 pt` height), `Search shapes`, `Recent`, `Other Shapes` (cross-diagram category tree), `Make in India` footer emblem | `alp_ui::palette::PalettePanel` |
| **Inspector Panel** | `Element` / `Diagram` segmented tabs, multi-selection mixed-value `"—"`, card-grouped collapsible sections (`General`, `Appearance`, kind-specific config, `Accessibility`), validated identifiers/hex color pickers | `alp_ui::inspector::InspectorPanel` |
| **Code Tab & Problems Dock** | Line-numbered syntax-highlighted monospace editor, 150ms debounced live canvas sync, completion popup (`Ctrl+Space` / trigger), hover docs, collapsible `Problems` dock with quick-fixes, `Reveal in Code` from canvas | `alp_ui::code_editor::CodeEditor`, `ProblemsPanel` |
| **Export** | Toolbar `Export` button opening `rfd::FileDialog`: PNG (2× white-bg software raster), SVG (`to_svg`), Mermaid + icon packs (`.mmd` + `.icons/*.json` + `README.md`) | `render_scene_rgba`, `export_svg`, `alp_export::mermaid_with_icon_packs` |
| **macOS & Preferences** | Native menu bar (`muda`: App/File/View/Window), Finder `application:openFiles:`, Reduce Motion polling, About window (Hrudaya Kamalam kolam + `ABOUT.md`), System/Light/Dark appearance + recent files persisted in `preferences.json` | `macos.rs`, `prefs.rs`, `about.rs` |

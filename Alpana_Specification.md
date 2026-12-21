# Alpana (আলপনা) — Product & Engineering Specification

**A Whimsical-style visual diagramming application for macOS that reads and writes Mermaid. Its visual identity draws on Alpana, the Bengali folk art of white freehand floor patterns, and its app icon is a South Indian Hrudaya Kamalam kolam.**

| Item | Value |
|---|---|
| Product name | **Alpana** (Bengali: আলপনা), named after the Bengali floor-art tradition. See §1.4 and Appendix F |
| Bundle identifier | `in.alpana.app` (placeholder: replace with the owner's reverse-DNS domain) |
| Platform | macOS only, 10.12 Sierra and later (Intel); macOS 11 Big Sur and later (Apple Silicon) |
| Language | Rust (stable toolchain, 2021 edition or later) |
| Primary users | Software developers, architects, technical writers |
| Primary file format | Mermaid text (`.mmd`, `.mermaid`), plus Markdown fenced blocks (`.md`) |
| Mermaid reference version | Mermaid **v12.3** documentation at https://mermaid.js.org (retrieved 2026-12-10). A v13 beta exists; see §17.4 |
| App icon | Hrudaya Kamalam kolam, in `resources/brand/icon/` (Appendix F.6) |
| Document status | Draft v1.2 — the build brief, kept in sync with the implementation through M5; deviations from v1.1 are listed in Appendix G |

---

## How to use this document (instructions for the AI coding assistant)

1. Read §1–§4 first. They define the goals, the platform constraints and the architecture. Do not choose a different UI toolkit or rendering approach without recording why in `docs/adr/` (see §4.6).
2. Build in the order given in §17 (Milestones). Each milestone ends with acceptance tests that must pass before moving on.
3. Every diagram type in §12 is a self-contained module implementing the `DiagramKind` trait (§5.3). Implement the shared infrastructure once, then add diagram types one at a time. Do not special-case diagram types inside shared code.
4. The single source of truth for "what is valid Mermaid" is the official documentation listed in Appendix D. Where this spec and the official docs disagree, the official docs win; open an issue and update this spec.
5. Every exported Mermaid file must render without error in the official Mermaid renderer (`@mermaid-js/mermaid-cli`, `mmdc`). This is enforced in CI (§16).
6. Keywords in this spec: **MUST** = required for release, **SHOULD** = expected unless there is a documented reason, **MAY** = optional / later.

---

## Table of contents

1. Product overview (including the name and its inspiration)
2. Users, use cases and user journeys
3. Platform and technology stack
4. System architecture
5. Core data model
6. Mermaid common syntax (applies to all diagram types)
7. User interface specification
8. Canvas specification (infinite canvas, drag-and-drop, connectors)
9. Mermaid Code tab specification
10. Canvas ⇄ Code synchronisation engine
11. Files: open, save, import, export
12. Diagram type specifications (33 types)
13. Theming, looks and layouts on the canvas
14. Preferences
15. Non-functional requirements
16. Testing strategy and acceptance criteria
17. Milestones and delivery plan
18. Risks and open questions
- Appendix A — Flowchart shape catalogue
- Appendix B — Edge / arrow catalogues
- Appendix C — Keyboard shortcuts
- Appendix D — Official reference URLs
- Appendix E — Layout-metadata comment format (JSON schema)
- Appendix F — Alpana brand and design language (including the kolam app icon)
- Appendix G — Implementation notes and deviations from v1.1
- Change Requests (CR-001, CR-002)

---

# 1. Product overview

## 1.1 Problem

Mermaid lets developers keep diagrams as text next to their code, and GitHub, GitLab, Notion, Confluence, Obsidian and most documentation tools render it. Writing Mermaid by hand is slow for anything bigger than a handful of nodes, and the syntax differs for each of the 30+ diagram types. Visual tools such as Whimsical are quick and pleasant to use, but what they produce is a proprietary file or an image, not text that can be put under version control.

## 1.2 Solution

Alpana is a native macOS app with an **infinite canvas** in the style of Whimsical. You drag shapes from a palette, drop them, connect them with lines and arrows, and edit the labels in place. Behind every canvas there is a live **Mermaid Code** tab:

- As soon as you drop a shape on the canvas, the matching Mermaid code exists. Switching to the Mermaid Code tab shows it straight away.
- When you paste Mermaid code into the Mermaid Code tab, or open a `.mmd` file, the diagram is parsed and drawn on the canvas automatically, with no "Render" button.
- The diagram can be saved as standard Mermaid that any Mermaid renderer accepts.

## 1.3 Goals

| # | Goal | Measure |
|---|---|---|
| G1 | Support **every** diagram syntax listed on mermaid.js.org as its own diagram type (33 types, §12) | All 33 appear in the New Diagram gallery and pass round-trip tests |
| G2 | Lossless, standards-compliant Mermaid output | 100 % of exported files render with `mmdc` without error |
| G3 | Instant two-way sync | Canvas → code < 50 ms; code → canvas < 200 ms for 500 elements |
| G4 | A canvas with no size limit | Pan and zoom without bounds; 60 fps with 5,000 elements on a 2016 MacBook Pro |
| G5 | Native macOS behaviour | Document windows, tabs, menus, Undo/Redo, Retina, trackpad gestures, Dark Mode (10.14+) |
| G6 | Runs on macOS 10.12 Sierra | CI checks the binary's declared minimum statically (`cargo xtask check-minos`); a manual smoke test on a 10.12 machine gates each release (ADR-0002) |

## 1.4 Name and inspiration

The product is named **Alpana** (আলপনা, also spelt *alpona*). Alpana is a Bengali folk art, common in West Bengal and Bangladesh. Artists paint coloured motifs, patterns and symbols on floors and walls, usually with a white paste of rice flour and water, using their fingertips, a twig or a soaked cotton thread. The white lines stand out against a darker earthen floor. The designs are usually freehand, without stencils, and combine floral motifs (especially the lotus), geometric patterns and motifs from nature, such as a sheaf of rice. Alpana is related to *rangoli* and *kolam* in other parts of South Asia and is similar in technique, but it has its own motifs. The word comes from the Sanskrit *alimpana*, "plastering" or "coating". (Source: Wikipedia, "Alpana", https://en.wikipedia.org/wiki/Alpana.)

**Why the name fits:** an Alpana artist draws connected lines and motifs freehand on a large, open surface. This app does the same thing for software diagrams: a few white strokes on an open canvas become a structured picture. The brand uses that idea of a **freehand line on an open floor** in its icon, colours, empty states and motion. It never changes the Mermaid the app produces.

**App icon:** the icon is a **Hrudaya Kamalam kolam** ("lotus of the heart"), a traditional South Indian kolam of interlaced lines forming an eight-petalled lotus (Appendix F.6). The name comes from the Bengali tradition and the icon from its South Indian cousin. Together they honour the shared South Asian practice of drawing white line patterns on the floor.

**Naming note for the owner:** Alpana (Bengal), kolam (South India) and rangoli (pan-Indian) are related but separate traditions. The spec names each one correctly: the product is "Alpana", the icon is "a Hrudaya Kamalam kolam", and rangoli is mentioned only as a related tradition.

The full brand and design rules are in **Appendix F**. Engineers MUST follow them for the app icon, chrome colours, illustrations, the optional "Alpana" diagram theme preset (§13.4) and the copy that uses the name.

## 1.5 Non-goals (v1)

- Real-time multi-user collaboration (the data model must not rule it out, see §5.6).
- Cloud storage or accounts. Files live on disk; iCloud Drive works through normal file access.
- Windows, Linux, iOS or web builds.
- Executing JavaScript callbacks from Mermaid `click` statements. They are kept as data and never run (§15.4).
- Being a general whiteboard. Every object on a canvas maps to Mermaid. Free-floating sticky notes, images and pen strokes that cannot be expressed in Mermaid are not offered, except where a diagram type supports them (for example flowchart `text` and `img` shapes, and notes).

---

# 2. Users, use cases and user journeys

## 2.1 Personas

- **Priya, backend developer.** Writes architecture docs in Markdown in her repository. She wants to sketch a flowchart or sequence diagram visually and paste the Mermaid into a PR description.
- **Marco, solution architect.** Produces C4, architecture and ER diagrams. He opens existing `.mmd` files from repositories, fixes the layout visually and saves them back without his teammates' hand-written code being mangled.
- **Lena, technical writer.** Receives Mermaid from engineers and needs to check it renders, tidy it up and change the theme.

## 2.2 Core use cases

| ID | Use case |
|---|---|
| UC1 | Create a new diagram of any of the 33 types from the gallery |
| UC2 | Drag shapes from the palette onto the canvas, connect them, label them |
| UC3 | Switch to the Mermaid Code tab at any moment and see up-to-date code |
| UC4 | Paste Mermaid code into the Mermaid Code tab and see it drawn on the canvas automatically |
| UC5 | Open a `.mmd` / `.mermaid` / `.md` file (File > Open, drag onto the Dock icon or window, Finder double-click) and see it drawn |
| UC6 | Save as `.mmd`, Save As, Export as Markdown, Copy Mermaid to the clipboard |
| UC7 | Edit diagram-level settings (title, theme, look, layout, accessibility title/description, diagram-specific config) through an inspector, producing YAML frontmatter |
| UC8 | Auto-Adjust (re-layout) the diagram, or Redraw Canvas from the code (CR-007) |
| UC9 | Fix syntax errors with inline diagnostics in the Mermaid Code tab |
| UC10 | Export the canvas as SVG / PNG / PDF (SHOULD) |

## 2.3 Primary journey — "Draw, then export"

1. The user launches the app. The **New Diagram gallery** appears (§7.2) with 33 cards in categories.
2. The user picks **Flowchart**. A new untitled document window opens on the **Canvas** tab. The left palette shows flowchart shapes. The Mermaid Code tab already contains `flowchart TD`.
3. The user drags **Process** (rectangle) onto the canvas. It appears under the cursor with its label in edit mode. The user types "Receive order" and presses Return.
4. The user hovers the node. Four **connection handles** appear (N/E/S/W). The user drags from the east handle into empty space and releases. A **quick-add popover** offers recent shapes. The user picks **Decision**. A diamond is created and connected with `-->`.
5. The user clicks the **Mermaid Code** tab (or presses ⌘2). The editor shows:

   ```mermaid
   flowchart TD
       n1["Receive order"] --> n2{"In stock?"}
   ```

6. The user presses ⌘S and saves `order-flow.mmd`. The file contains the code above plus, if the preference is on, a trailing layout-metadata comment (§11.4) that keeps the canvas positions without affecting how Mermaid renders it.

## 2.4 Secondary journey — "Paste, then refine"

1. The user copies Mermaid from a GitHub README and presses ⌘N > Blank (auto-detect), or simply ⌘V into the Mermaid Code tab of any open document.
2. The parser detects the diagram type from the first meaningful line. If the type differs from the current document's type, the document switches type, and the palette and inspector update.
3. The canvas re-renders (debounced 150 ms after the last keystroke). Nodes are auto-laid out (§10.5) because pasted code has no positions.
4. The user drags nodes to tidy them. The code does not change (positions are not Mermaid), but the layout metadata updates.
5. If the user renames a node on the canvas, only that label changes in the code. Comments and formatting elsewhere are kept (§10.3).

## 2.5 Error journey

1. The user types an invalid line in the Mermaid Code tab.
2. Within 150 ms, the line gets a red squiggle and a gutter marker. The status bar shows "1 error". Hovering shows the message, for example: `Line 4, col 12: expected '-->' or '---' after node 'A'`.
3. The canvas keeps showing the **last valid** model, dimmed by 30 % with a banner "Code has errors — showing last valid diagram". Canvas editing is locked (read-only) until the code is valid again, so the two sides cannot diverge. The banner has a "Go to error" button.

---

# 3. Platform and technology stack

## 3.1 Operating system support

| Requirement | Detail |
|---|---|
| Minimum OS (Intel, x86_64) | **macOS 10.12 Sierra**. `LSMinimumSystemVersion = 10.12` in `Info.plist`; build with `MACOSX_DEPLOYMENT_TARGET=10.12` |
| Minimum OS (Apple Silicon, arm64) | **macOS 11.0 Big Sur**. This is a hardware limit: no Apple Silicon Mac runs anything older |
| Distribution binary | **Universal 2** (`lipo` of `x86_64-apple-darwin` and `aarch64-apple-darwin`) |
| Rust toolchain | Stable. Rust's own minimum for `x86_64-apple-darwin` is macOS 10.12, so Sierra is the lowest Rust supports. Pin the toolchain in `rust-toolchain.toml` |
| Dark Mode | Follow the system appearance on 10.14+. On 10.12/10.13 default to Light, with a manual "Dark canvas" option in Preferences |
| Graphics | OpenGL 3.2 Core through `glow` (works on every Mac running 10.12+). Do **not** require Metal-only APIs: `wgpu`'s Metal backend effectively needs 10.13+ and some Sierra-era Macs have limited Metal support. A `wgpu` backend MAY be added behind a feature flag for 10.15+ |
| Retina | Render at the window's backing scale factor; all geometry in logical points |

> **Constraint for the AI assistant:** before adding any crate, check its minimum supported macOS. CI verifies the declared minimum statically with `cargo xtask check-minos`, because no hosted runner is older than macOS 13; a manual smoke test on 10.12 gates each release (§16.6, ADR-0002). If a crate's newer release drops 10.12, pin the last compatible version and record it in `docs/adr/`.

## 3.2 Recommended crates

| Concern | Crate(s) | Notes |
|---|---|---|
| Windowing / event loop | `winit` via `eframe` | Trackpad pinch (`TouchpadMagnify`), smart zoom and two-finger scroll events are required |
| Immediate-mode UI (panels, inspector, gallery, code editor) | `egui`, `eframe` (glow backend) | Fast to build, GPU-drawn, good for a custom canvas. Apply a macOS-like visual theme (§7.9) |
| Native menu bar | `muda` | Real macOS menu bar with standard roles (About, Services, Hide, Quit, Window, Help) |
| Native open/save panels | `rfd` | Uses `NSOpenPanel` / `NSSavePanel` |
| macOS integration | `objc2`, `objc2-app-kit`, `objc2-foundation` | `application:openFiles:` (Finder double-click, Dock drop), window tabbing, appearance change notifications, `NSDocumentController` recent items |
| Clipboard | `arboard` | Plain text plus `public.svg-image` / PNG on copy-as-image |
| Geometry | `kurbo` | Béziers, path ops, hit testing, arc length |
| Tessellation of non-convex shapes | `lyon` | Convert shape paths to `egui::Mesh` |
| Spatial index | `rstar` | R-tree for hit testing and viewport culling |
| Hand-drawn look | `roughr` (port of rough.js) | For `look: handDrawn` |
| Lexing | `logos` | One lexer per diagram family |
| Parsing | Hand-written recursive descent with error recovery | Gives precise diagnostics. A parser-combinator crate such as `chumsky` MAY be used per diagram if it keeps error quality |
| YAML frontmatter | `yaml-rust2` (or `saphyr`) | Must keep key order and comments for round-tripping |
| JSON / JSON5 (directives, metadata blocks) | `serde_json`, `json5` | `%%{init: {...}}%%` directives use relaxed JSON |
| SVG export | Own SVG writer (`svg` crate or hand-rolled) | Deterministic output |
| PNG export | `resvg` + `tiny-skia` | Render the exported SVG to a bitmap at 1x/2x/3x |
| PDF export | `svg2pdf` | Vector PDF |
| File watching | `notify` (FSEvents backend) | Reload when the file changes on disk |
| Paths / prefs locations | `directories` | `~/Library/Application Support/Alpana/` |
| Serialization | `serde` | Preferences, layout sidecar |
| Logging | `tracing`, `tracing-subscriber` | Logs in `~/Library/Logs/Alpana/` |
| Errors | `thiserror` (libraries), `anyhow` (app) | |
| Unique IDs | `ulid` or a `u64` counter per document | Internal element IDs, never written into Mermaid |
| Tests | `insta` (snapshots), `proptest` (property tests), `criterion` (benchmarks) | |

## 3.3 Optional "Official renderer" preview (MAY)

A **Preview** pane at the right of the Code tab (CR-005; there is no third tab) MAY show the diagram drawn by the real Mermaid JavaScript library inside a `WKWebView` (through `objc2-web-kit`). This is a fidelity check and is not needed for the core loop.

- Bundle a pinned `mermaid.min.js` (and `@mermaid-js/mermaid-zenuml`) in the app. **No network access.**
- The 10.15 gate no longer applies: ADR-0018 sets the minimum to macOS 12, and every WebKit API used (`callAsyncJavaScript`, `WKContentWorld`, `WKContentRuleList`) exists on macOS 11 or earlier.
- Run with `securityLevel: 'strict'` (the default) and no JavaScript bridge other than "render this text" and "return the SVG or error".
- Fidelity deviation: the web view is off-screen and the SVG it returns is rasterized in egui (`resvg`), which cannot draw `foreignObject`. The page therefore forces `htmlLabels: false`, and if any `foreignObject` remains the pane says that some labels are not shown. The Preview is Mermaid's layout with SVG text labels, not a pixel-identical browser rendering.
- **Deferred to M9, see ADR-0022** (design, rejected options and kill criteria).

## 3.4 Build, signing and distribution

- A Cargo workspace (§4.2) plus a `xtask` crate for `cargo xtask bundle`. It builds both architectures, runs `lipo`, assembles `Alpana.app`, writes `Info.plist`, copies resources (including the app icon from `resources/brand/icon/`, Appendix F.6), code-signs with the hardened runtime and notarizes with `notarytool`.
- `Info.plist` MUST declare `CFBundleName = Alpana`, `CFBundleIconFile = AppIcon`, document types and UTIs for `.mmd`, `.mermaid` (custom UTI `in.alpana.mermaid`, conforming to `public.plain-text`) and register as a viewer/editor for `net.daringfireball.markdown` (`.md`).
- Deliver a signed, notarized `.dmg`. Auto-update (Sparkle-style) MAY come later.
- App Sandbox: SHOULD be enabled, with `com.apple.security.files.user-selected.read-write` and security-scoped bookmarks for Recent Files.

---

# 4. System architecture

## 4.1 Layered view

```
┌──────────────────────────────────────────────────────────────────────┐
│ alp-app       macOS shell: event loop, menus, windows, file events   │
├──────────────────────────────────────────────────────────────────────┤
│ alp-ui        Gallery · Toolbar · Palette · Inspector · Tabs · Status│
│               Code editor widget · Diagnostics panel · Brand theme   │
├───────────────────────────────┬──────────────────────────────────────┤
│ alp-canvas                    │ alp-sync                             │
│ camera, tools, hit-testing,   │ canvas⇄code engine, debouncing,      │
│ selection, handles, snapping  │ minimal text edits, conflict rules   │
├───────────────────────────────┴──────────────────────────────────────┤
│ alp-core  Document · Commands · Undo/Redo · Selection · IDs · Events │
├──────────────────────────────────────────────────────────────────────┤
│ alp-diagrams  one module per diagram type (33) implementing          │
│               DiagramKind: model, parser, serializer, palette,       │
│               inspector schema, layout adapter, renderer adapter     │
├──────────────────────┬───────────────────────┬───────────────────────┤
│ alp-mermaid-common   │ alp-layout            │ alp-render            │
│ frontmatter, config, │ layered (Sugiyama),   │ scene graph, themes,  │
│ directives, comments,│ tree, radial, force,  │ looks (classic/neo/   │
│ acc*, classDef/style,│ grid, lane, timeline, │ handDrawn), egui      │
│ markdown strings,    │ chart layouts, edge   │ painter, SVG writer   │
│ entity codes, CST    │ routing               │                       │
├──────────────────────┴───────────────────────┴───────────────────────┤
│ alp-io  file formats, layout metadata, watcher · alp-export svg/png/pdf│
└──────────────────────────────────────────────────────────────────────┘
```

## 4.2 Cargo workspace

```
alpana/
├─ Cargo.toml                (workspace)
├─ rust-toolchain.toml
├─ crates/
│  ├─ alp-app/               (bin)
│  ├─ alp-ui/
│  ├─ alp-canvas/
│  ├─ alp-sync/
│  ├─ alp-core/
│  ├─ alp-mermaid-common/
│  ├─ alp-diagrams/          (feature per diagram: "flowchart", "sequence", …)
│  │   └─ src/{flowchart,grid_layout,swimlane,sequence,class,state,er,journey,  (one .rs file each, ADR-0007)
│  │           gantt,pie,quadrant,requirement,usecase,gitgraph,c4,mindmap,
│  │           timeline,zenuml,sankey,xychart,block,packet,kanban,architecture,
│  │           radar,eventmodeling,treemap,venn,ishikawa,wardley,cynefin,
│  │           treeview,agentflow}.rs + registry.rs
│  ├─ alp-layout/
│  ├─ alp-render/
│  ├─ alp-io/
│  ├─ alp-export/
│  └─ alp-testkit/           (corpus, round-trip harness, mmdc oracle)
├─ corpus/                   (Mermaid samples per diagram type, see §16.2)
├─ resources/                (brand assets incl. app icon, fonts, templates, Info.plist template)
├─ docs/adr/                 (architecture decision records)
└─ xtask/
```

## 4.3 Threading model

- **UI thread:** input, egui frame, canvas painting, applying committed model changes.
- **Worker pool** (a small `std::thread` pool or `rayon`): parsing code, auto-layout, SVG/PNG/PDF export.
- Every job carries a **generation number**. Results with an older generation than the document's current one are thrown away, so typing fast never shows stale results.
- The model is changed only on the UI thread through `Command`s (§5.5). Workers get immutable snapshots (`Arc<Model>`).

## 4.4 Event flow (canvas edit)

```
Mouse drag ends ─▶ Tool emits Command::MoveElements
               ─▶ Document.apply(cmd) → model + layout sidecar change, inverse pushed to undo
               ─▶ alp-sync: semantic change? ─ no ─▶ update layout-metadata only
                                             └ yes ─▶ compute minimal text edits → Source updated
               ─▶ Code tab redraws (if visible); dirty flag set; autosave timer restarted
```

## 4.5 Event flow (code edit)

```
Keystroke ─▶ Source text changed ─▶ debounce 150 ms ─▶ worker: parse(src, gen)
         ─▶ Ok(model)  ─▶ reconcile with previous model (match elements by Mermaid id, §10.4)
                        ─▶ new elements get auto-layout positions; existing keep theirs
                        ─▶ canvas updates
         ─▶ Err(diags) ─▶ diagnostics shown; canvas shows last valid model, read-only
```

## 4.6 Architecture decision records

Record each significant choice in `docs/adr/NNNN-title.md` (context, decision, consequences). ADR-0001 to ADR-0005 MUST cover: UI toolkit (egui/eframe + glow), the minimum macOS policy, parser approach, layout-metadata storage (§11.4), and the CST/minimal-edit strategy (§10.3). ADR-0006 covers the app-icon variant policy (modern vs legacy icon, Appendix F.6).

---

# 5. Core data model

## 5.1 Document

```rust
pub struct Document {
    pub id: DocumentId,
    pub file: Option<FileRef>,            // path + security-scoped bookmark
    pub kind: DiagramTypeId,              // e.g. DiagramTypeId::Flowchart
    pub source: SourceText,               // the Mermaid text (rope) + CST
    pub model: Arc<dyn DiagramModel>,     // last valid semantic model
    pub preamble: Preamble,               // frontmatter + directives + leading comments
    pub layout: LayoutSidecar,            // canvas geometry, not Mermaid
    pub view: ViewState,                  // camera, active tab, selection, panel sizes
    pub diagnostics: Vec<Diagnostic>,
    pub history: UndoStack,
    pub dirty: bool,
    pub generation: u64,
}
```

## 5.2 Identity

- Each element (node, edge, participant, message, task, slice and so on) has an **internal `ElementId`** (`u64`, unique within the document, never written to Mermaid).
- Elements that have a **Mermaid identifier** (for example the flowchart node id `A`, a class name or a sequence participant) also store `mermaid_id: String`.
- **Generated Mermaid ids:** when the user creates an element on the canvas, generate a readable, valid id. Default strategy (configurable, §14): a prefix by kind plus a counter (`n1`, `n2`, `e1`, `sg1`, …). Alternative strategy: slug of the label (`receive_order`), de-duplicated with `_2`, `_3`. Ids MUST avoid reserved words for the diagram type (for example flowchart `end`, `graph`, `subgraph`, `style`, `class`, `classDef`, `click`, `linkStyle`, `direction`) and MUST match the identifier grammar of that diagram type.
- Renaming a Mermaid id in the inspector updates every reference in the model (edges, `class`, `style`, `click`, placements) in one undoable command.

## 5.3 The `DiagramKind` trait (one implementation per diagram type)

```rust
pub trait DiagramKind: Send + Sync + 'static {
    fn id(&self) -> DiagramTypeId;                       // newtype over &'static str, not an enum (ADR-0007)
    fn display_name(&self) -> &'static str;              // "Flowchart"
    fn category(&self) -> GalleryCategory;               // §7.2
    fn status(&self) -> SyntaxStatus;                    // Stable | Beta
    fn header_keywords(&self) -> &'static [&'static str];// ["flowchart", "graph"]
    fn detect(&self, first_statement: &str) -> bool;
    fn templates(&self) -> &'static [Template];          // starter diagrams
    fn new_model(&self, t: &Template) -> Box<dyn DiagramModel>;
    fn parse(&self, src: &SourceText, cfg: &EffectiveConfig) -> ParseOutput;
    fn python_target(&self) -> PythonTarget;             // §9.8; default Unavailable
    fn palette(&self) -> Palette;                        // §7.4
    fn paradigm(&self) -> EditingParadigm;               // §5.4
    fn inspector_schema(&self) -> InspectorSchema;       // element + diagram properties
    fn config_schema(&self) -> ConfigSchema;             // diagram-specific config keys
    fn auto_layout(&self, m: &dyn DiagramModel, opts: &LayoutOptions) -> Geometry;
    fn build_scene(&self, m: &dyn DiagramModel, g: &Geometry, theme: &Theme) -> Scene;
    // Registry metadata implemented from M2: keywords() (statement keywords for highlighting and
    // completion), synonyms(), defaults() -> KindDefaults (config key, theme, look, layout; §6.4),
    // since() -> Since, docs_url(), grid_capable(), and parse(src) -> ParseOutcome.
    /// Minimal text edits for a command (§10.3); `None` falls back to canonical regeneration.
    fn plan_edits(&self, before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>>;
    // Structured kinds (derived geometry, ADR-0012); every default keeps FreeGraph behaviour.
    /// Rewrites a command made at canvas point `at` (palette drop, connector release) so it lands in the slot there.
    fn slot_command(&self, m: &dyn DiagramModel, g: &Geometry, cmd: &ModelCommand, at: Point, tm: TextMeasurerRef<'_>) -> Option<ModelCommand>; // default None
    /// The line where `moving` (or a palette item, `None`) would land at `at`.
    fn slot_indicator(&self, m: &dyn DiagramModel, g: &Geometry, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)>; // default None
    /// Which axes an element drags on and which sides resize.
    fn element_behaviour(&self, m: &dyn DiagramModel, id: ElementId) -> ElementBehaviour; // default: nodes Free + all sides, edges Locked
}

pub trait DiagramModel: Send + Sync {
    fn kind(&self) -> DiagramTypeId;
    fn serialize(&self, style: &SerializeStyle) -> String;   // canonical Mermaid
    fn apply(&mut self, cmd: &ModelCommand) -> Result<ModelCommand /*inverse*/, ModelError>;
    fn elements(&self) -> Box<dyn Iterator<Item = ElementRef<'_>> + '_>;
    fn validate(&self) -> Vec<Diagnostic>;
    fn source_spans(&self) -> &SpanMap;                       // element → CST span (§10.3)
    fn clone_box(&self) -> Box<dyn DiagramModel>;
}

pub struct ParseOutput {
    pub model: Option<Box<dyn DiagramModel>>,
    pub diagnostics: Vec<Diagnostic>,   // errors and warnings with line/col spans
    pub passthrough: Vec<Span>,         // statements understood syntactically but not modelled
}
```

`ChangeReport` (the result of a command) carries `refused: Option<String>`: the reason when a command made by `placement_command` or `slot_command` is rejected with `ModelError::Invalid`. The status bar shows it and the shapes snap back.

A **registry** (`DiagramRegistry`) holds all 33 kinds. Detection (§9.6) asks each kind in turn. Each kind is one file registered with one line (`register_kinds!`, ADR-0007), so a new diagram type changes no shared code.

## 5.4 Editing paradigms

Not every Mermaid diagram is a free graph. Each type declares one paradigm, which decides how the canvas behaves.

| Paradigm | Behaviour on canvas | Diagram types |
|---|---|---|
| **FreeGraph** | Nodes placed anywhere; edges drawn by the user between handles; containers (subgraphs/groups/namespaces/boundaries) by drag-in | Flowchart, Grid Layout, Swimlane, Class, State, ER, Requirement, Use Case, C4, Architecture, Agentflow, Block (column-constrained, see §12.21) |
| **Structured** | Elements snap to semantic slots (lifelines, lanes, time axes, columns). Dragging reorders or moves an element between slots rather than placing it freely | Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling, Packet |
| **Hierarchy** | Outline/tree editing: add child, add sibling, drag to re-parent or draw a **Branch** connector (CR-008); positions computed by a tree layout | Mindmap, Treemap, TreeView, Ishikawa |
| **DataChart** | Elements are data; direct manipulation changes values (drag a point, resize a bar, drag a slice boundary); a data grid in the inspector is the primary editor | Pie, XY Chart, Sankey, Radar, Quadrant Chart, Venn, Wardley, Cynefin |

Every paradigm still uses the same infinite canvas (pan, zoom, select, copy/paste, undo) and the same two-way code sync.

Structured kinds compute every position from the model (`derived_geometry()`), so a drag reaches the model only through `placement_command` and a palette drop or connector release through `slot_command` (ADR-0012). `element_behaviour` returns an `ElementBehaviour { drag: DragAxis, resize: ResizeEdges }`: `DragAxis` is `Free`, `Horizontal`, `Vertical` or `Locked`; `ResizeEdges` is a flag set of N, E, S and W. The canvas constrains the move delta to the allowed axes and offers only the allowed resize handles. An edge that is not `Locked` (a message row, a Gantt bar) can be dragged by its body and takes its rectangle from `Geometry::rects`.

## 5.5 Commands and undo

- All changes go through `Command` values (`AddElement`, `RemoveElements`, `MoveElements`, `ResizeElement`, `SetProperty`, `Connect`, `Reconnect`, `Reparent`, `Reorder`, `SetDiagramConfig`, `ReplaceSource`, `Batch(Vec<Command>)` and so on).
- `apply` returns the inverse command; the `UndoStack` stores them. Undo/redo works across canvas and code edits: a code edit is recorded as one `ReplaceSource` per debounced burst (coalesced like a text editor's typing undo).
- In a Hierarchy kind with a Branch connector (`DiagramKind::branch_connector()`, CR-008) `Connect { from, to }` is a `Reparent` of `to` under `from` (refused for self, cycles and no-ops), so no edge statement exists.
- `CanvasAction::Connect { from, to, at }` carries the release point `at` in world coordinates, so a Structured kind can read the row or time from it. `Reorder { id, before }` also accepts a `before` that names a sibling of the same kind in another container (a Kanban card to another column, a Timeline period to another section); `Reparent` moves to the end of the container.
- Drag operations coalesce into one undo step (mouse-down to mouse-up).
- Undo history is per document, capped at 500 steps (configurable).
- **Type switch** (ADR-0013): using a shape of another type from "Other Shapes" (§7.4) asks "Change diagram type?" (Cancel is the default; Esc cancels and nothing changes; a blank or header-only document switches without asking). On confirmation `DocumentEngine::change_kind` writes the target's header, keeps the preamble when the target still parses with it, and keeps every line of the old body as a `%% ` comment below the header; the shape is then added through the target's own insertion path. Switch and shape are one undo step, and undo restores the text byte for byte.
- Model changes are one serde `ModelCommand` enum shared by all types, with generic property keys taken from each type's inspector schema; moves and resizes are a separate `LayoutCommand` that only touches the sidecar. Because code is the source of truth, an undo entry stores the **inverse text edits plus the inverse sidecar change** rather than an inverse model command (ADR-0004).

## 5.6 Collaboration readiness

Do not implement collaboration, but keep it possible: commands are serializable (`serde`), ids are stable, and no command depends on UI state.

## 5.7 Layout sidecar (geometry)

```rust
pub struct LayoutSidecar {
    pub version: u32,                              // schema version, starts at 1
    pub positions: IndexMap<LayoutKey, Rect>,      // top-left + size in canvas points
    pub edge_routes: IndexMap<LayoutKey, EdgeRoute>,// optional manual waypoints / handle sides
    pub collapsed: IndexSet<LayoutKey>,            // UI-only collapse state
    pub viewport: Option<Camera>,                  // last camera
}
pub enum LayoutKey { Id(String) /* mermaid id */, Ordinal { kind: &'static str, index: u32 } }
```

Elements without a Mermaid id use `Ordinal` keys: flowchart edges `from→to#k` (`k` = index among parallel edges between the same endpoints), which survives inserting other edges. Kinds with derived geometry (all nine Structured kinds) store only the camera, so they need no ordinal keys. The sidecar is written into the `.mmd` file as a trailing comment (§11.4) or kept in memory only, depending on Preferences.

---

# 6. Mermaid common syntax (shared by all diagram types)

Implement these once in `alp-mermaid-common`. Every diagram parser calls the shared preamble parser first and then parses its own body.

## 6.1 Source structure

```
[YAML frontmatter]          optional, must be the very first thing in the text
[%%{init: …}%% directives]  optional, deprecated but MUST be parsed
[%% comments / blank lines]
<diagram header line>       e.g. "flowchart LR", "sequenceDiagram", "venn-beta"
<diagram body>
[%% @alpana layout metadata]   optional, written by this app (§11.4)
```

## 6.2 Frontmatter (preferred configuration mechanism)

```yaml
---
title: Hello Title
config:
  theme: base
  look: classic
  layout: elk
  themeVariables:
    primaryColor: "#00ff00"
  flowchart:
    curve: linear
---
flowchart
    Hello --> World
```

Rules:

- The block starts with `---` on the first line and ends with the next line that is exactly `---`.
- `title` is a top-level key. Every diagram type supports it as a rendered title.
- `config` may hold any Mermaid configuration key except the **secure keys**, which can only be set by `initialize`: `secure`, `securityLevel`, `startOnLoad`, `maxTextSize`, `suppressErrorRendering`, `maxEdges`. If a file sets them, the app MUST show a warning ("ignored by Mermaid") and keep them in the text unchanged.
- Settings can be scoped to one diagram type with its **config key** (for example `config.flowchart.look: handDrawn`). The config key is not always the header keyword: `sequence` for `sequenceDiagram`, `class` for `classDiagram`, `state` for `stateDiagram`, `er` for `erDiagram`, `requirement` for `requirementDiagram`, `journey` for `journey`, `gitGraph` for `gitGraph`, `xyChart` for `xychart`, `quadrantChart`, `usecase` for `usecase-beta`, `swimlane` for `swimlane-beta`, `venn` for `venn-beta`, `wardley-beta` for `wardley-beta`, and so on. Keep a single table of `DiagramTypeId → (header keywords, config key)` in the registry.
- The YAML must round-trip with key order and comments kept. The app reads it with a stricter YAML reader than Mermaid's; if it cannot read the block it shows a **warning** (not an error), keeps the text unchanged and does not apply the settings on the canvas (ADR-0008). When the user changes a value in the inspector, edit just that YAML node in place.

## 6.3 Directives (deprecated, read-only support)

```
%%{init: { "theme": "dark", "flowchart": { "curve": "linear" } } }%%
```

- Accept `init` and `initialize`. Several directives are merged in order; later values win.
- Payload is relaxed JSON (single quotes allowed); parse with `json5`.
- When saving, keep directives as written. Offer the action **"Convert directives to frontmatter"** (Code menu and a lightbulb in the gutter), which merges them into `config:` and deletes them.
- The canvas never creates new directives; it always writes frontmatter.

## 6.4 Configuration precedence (for the effective config the canvas renders with)

Highest first:

1. The diagram's own frontmatter `config` (diagram-scoped key beats global key).
2. Directives.
3. App "site config" (Preferences > Mermaid defaults), equivalent to `mermaid.initialize()`. This is **not** written to files unless the user chooses "Write defaults into file".
4. The per-diagram defaults of Mermaid v12 (below).
5. Global defaults: `theme: default`, `look: classic`; layout ELK for the graph diagrams below and dagre for the others. (The Mermaid theming page still names dagre as the global default while the layouts page names ELK as the v12 default for graph diagrams; follow the layouts page and re-check on each Mermaid upgrade.)

**Per-diagram defaults since v12.0** (theme `redux-color`, look `neo`): `agentflow`, `flowchart`, `swimlane`, `class`, `er`, `requirement`, `sequence`, `state`, `usecase`, `venn`. Every other type defaults to theme `default` and look `classic`.

**Default layouts:** ELK for flowchart, state, class, ER, requirement, use case, agentflow; `swimlane` for swimlane; `cose-bilkent` for mindmap; dagre otherwise.

## 6.5 Top-level configuration keys the inspector MUST expose

| Key | Values / type | Notes |
|---|---|---|
| `theme` | `default`, `base`, `dark`, `forest`, `neutral`, `neo`, `neo-dark`, `redux`, `redux-dark`, `redux-color`, `redux-dark-color`, `null` | Only `base` can be customised with `themeVariables` |
| `look` | `classic`, `neo`, `handDrawn` | |
| `handDrawnSeed` | number (0 = random) | |
| `layout` | `elk`, `elk.stress`, `elk.force`, `elk.mrtree`, `elk.sporeOverlap`, `elk.box`, `elk.rectpacking`, `dagre`, `grid`, `layered` (beta), `cose-bilkent`, `tidy-tree` | Which ones are valid depends on diagram type; see §12 |
| `themeVariables` | map | Editor with colour pickers; hex colours only (Mermaid ignores colour names in theme variables) |
| `themeCSS` | string | Multi-line editor |
| `darkMode` | bool | |
| `htmlLabels` | bool | Root level; `flowchart.htmlLabels` is deprecated — offer a fix-it |
| `fontFamily`, `altFontFamily`, `fontSize` | string / number | |
| `markdownAutoWrap` | bool | |
| `wrap` | bool | |
| `deterministicIds`, `deterministicIDSeed` | bool / string | Recommend `true` in Preferences for version-controlled docs |
| `maxTextSize` (default 50 000), `maxEdges` (default 500) | number | Secure keys. Show a warning when the diagram exceeds the default limits, because renderers using defaults will refuse it |
| `logLevel` | `trace`…`fatal` / 0–5 | |
| `elk`, `grid`, `layered` | objects | Layout options (§13.3) |
| Diagram-specific blocks | `flowchart`, `sequence`, `gantt`, … | Defined per type in §12 |

## 6.6 Comments

- `%%` starts a comment that runs to the end of the line. For most diagram types it must be on its own line; some types (packet, wardley, treeView) allow trailing `%%` comments. Each parser documents what it accepts.
- `%%{` … `}%%` is a directive, not a comment.
- ZenUML uses `//` comments instead (§12.18).
- Comments MUST be kept on round-trip and stay attached to the statement that follows them (leading trivia), so moving or deleting an element moves or deletes its comment block with it.

## 6.7 Accessibility statements

Every diagram type supports:

```
accTitle: Single-line accessible title
accDescr: Single-line description
accDescr {
  Multi-line
  description
}
```

The Diagram inspector has an **Accessibility** section with these two fields for every type. Empty fields are not written.

## 6.8 Text features

| Feature | Syntax | Where |
|---|---|---|
| Quoted labels | `A["Text (with) symbols"]` | Most graph types |
| Markdown strings | ``A["`**bold** *italic* multi-line`"]`` | Flowchart, mindmap, use case, swimlane, agentflow, ER, others noted in §12 |
| Line breaks | `<br>` / `<br/>` in plain labels; physical newline inside markdown strings | |
| Entity codes | `#quot;`, `#35;`, `#9829;`, `#40;`, `#41;`, `#91;`, `#93;`, `#96;`, HTML named entities | Decode for display; on save, **encode** characters that would break the syntax of that position |
| Font Awesome | `fa:fa-car`, prefixes `fa`, `fab`, `fas`, `far`, `fal`, `fad`, `fak` | Flowchart labels. Render with a bundled icon subset; unknown icons show a placeholder |
| Iconify packs | `pack:icon-name` (e.g. `logos:aws-s3`) | Architecture, flowchart icon shape, treeView, use case |
| Math (KaTeX) | `$$x^2$$` | Flowchart and sequence only. Render on canvas with a Rust TeX-to-paths renderer if available, otherwise show the raw `$$…$$` in a monospace "math" badge |

The **label editor** on the canvas (§8.8) MUST choose the right quoting automatically: plain text where the syntax allows it, `"…"` when the text has reserved characters, and entity codes for characters that cannot appear even inside quotes.

**Clearing a label.** A node or subgraph with no label shows its id, so an emptied label field (or in-place editor) MUST write an explicit empty label, never remove the label. Mermaid 12.3 rejects `""` (parse error) and accepts `" "`, which renders no text, so the serializer and edit planner write `A[" "]` (also `subgraph S [" "]`, `label: " "` in `@{ }`), and the parser reads a blank quoted label back as empty text (the written form is kept, so an unchanged file re-saves byte-identical). Edges differ: an edge without a label shows nothing, so clearing removes the `|text|` or `-- text -->` part (`A --> B`); it never leaves `||`. Block uses the same single-space form for blocks and arrows.

## 6.9 Styling statements (graph-like diagrams)

```
classDef className fill:#f9f,stroke:#333,stroke-width:4px;
classDef a,b font-size:12pt;
classDef default fill:#eee;            %% applies to all unclassed elements
class nodeId1,nodeId2 className;
A:::className
style id1 fill:#f9f,stroke:#333
linkStyle 3 stroke:#ff3,stroke-width:4px,color:red;   %% flowchart: by edge index or "default"
```

Supported by: flowchart, swimlane, agentflow, grid layout, class, state, ER, requirement, block, treemap, use case, quadrant (points), venn (`style` only), mindmap (`:::` classes), treeView (`:::`), C4 (`UpdateElementStyle`/`UpdateRelStyle` instead).

The inspector has a **Style** section: fill, stroke, stroke width, stroke dash, text colour, font size, font weight. Changing a style on one element writes or updates a `style` statement. "Save as class…" turns the current style into a `classDef` and applies it with `class`. "Apply class" offers existing classes. Commas inside values MUST be escaped as `\,`.

## 6.10 Element metadata blocks `@{ … }`

Used by flowchart, agentflow, swimlane, grid layout, kanban, use case and sequence participants. The payload is YAML-like (`key: value` pairs, single or multi-line). The parser keeps unknown keys and writes them back unchanged.

## 6.11 Version awareness

Preferences > Mermaid > **Target Mermaid version** (default `12.x`; options `11.x`, `12.x`, `13.x beta`). The serializer uses it to:

- Choose keyword variants (for example `agentflow` from 12.3, otherwise `agentflow-beta`; `xychart` vs `xychart-beta`).
- Warn when a feature is newer than the target (for example grid layout needs 12.3; flowchart `step` animation needs 12.3; use case, agentflow and the redux themes need 12.0; sequence half-arrows need 11.12.3; treemap/venn/ishikawa need their listed versions). Each feature in §12 has a "since" version stored in a table in code.

---

# 7. User interface specification

## 7.1 Application structure

- **Document-based app.** Each diagram is a document in its own window. Native window tabs (⌘T merges windows into tabs, using `NSWindow` tabbing, available from 10.12).
- **Launch behaviour:** on first launch show the welcome screen (§7.10); afterwards, if no documents are being restored, show the **New Diagram gallery** (§7.2). Restore previously open windows (Preferences, default on).
- **One diagram per document.** A Markdown file with several Mermaid blocks opens as one window per chosen block (§11.2).

## 7.2 New Diagram gallery

> CR-010: the three Enterprise presets add a third format, OpenTofu. See [docs/OPENTOFU.md](docs/OPENTOFU.md).

A modal sheet (⌘N) or start window, 880 × 620 pt. The header carries a thin creeper-border band and the small kolam motif (Appendix F.5).

```
┌───────────────────────────────────────────────────────────────────────────┐
│  ✿ Alpana · New Diagram                              [ Search diagrams… ]  │
├──────────────┬────────────────────────────────────────────────────────────┤
│ All          │  ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐     │
│ Recent       │  │ ▭→◇    │ │ ▦▦     │ │ ═══    │ │ ◆→▭    │ │ ▭▭▭    │     │
│ Flow &       │  │Flowchart│ │Grid    │ │Swim-   │ │Agent-  │ │Block   │     │
│  Process     │  │        │ │Layout  │ │lanes β │ │flow    │ │        │     │
│ Software     │  └────────┘ └────────┘ └────────┘ └────────┘ └────────┘     │
│  Design      │  …                                                          │
│ Architecture │                                                             │
│ Planning     │  Template: (•) Blank  ( ) Example  ( ) Tutorial              │
│ Data &       │                                                             │
│  Charts      │                                                             │
│ Thinking &   │                                                             │
│  Strategy    │   Under every card: Mermaid (magenta) and Python (cobalt)   │
│ Free Hand    │   labels; an incompatible format is greyed out.             │
├──────────────┴────────────────────────────────────────────────────────────┤
│ [Open File…]   [Paste Mermaid from Clipboard]          [Cancel]  [Create]  │
└───────────────────────────────────────────────────────────────────────────┘
```

**Categories (all 33 types):**

| Category | Diagram types |
|---|---|
| Flow & Process | Flowchart, Grid Layout, Swimlanes (β), Agentflow, Block, User Journey, Event Modeling |
| Software Design | Sequence, ZenUML, Class, State, Entity Relationship, Requirement, Use Case (β) |
| Architecture | C4, Architecture (β) |
| Planning | Gantt, Timeline, Kanban, GitGraph |
| Data & Charts | Pie, XY Chart, Quadrant Chart, Sankey, Radar (β), Treemap (β), Venn (β), Packet |
| Thinking & Strategy | Mindmap, Ishikawa (β), Wardley Map (β), Cynefin (β), TreeView (β) |
| Free Hand | **Free Hand Canvas** (CR#1): a mixed canvas (`.alpdiag`) of live Mermaid blocks of any type, free shapes, groups, links, cloud icons and colours (`docs/DAC_SPEC.md`). It is a gallery entry, not a diagram type, so the registry still holds 33 types. The category and its card appear every time New Diagram opens. File > New Mixed Canvas is removed; this card replaces it. |
| (in Architecture) | Three extra cards that create Architecture (β) documents: Amazon Web Services, Microsoft Azure, Google Cloud, each with two vendor starters (a *gallery variant*, ADR-0016; the cards are not extra types, so the table above still lists 33 types) |

- Each card shows a thumbnail of the type's first template, rendered by the app's own pipeline (the document engine and the kind's scene, in the Mermaid theme of the current appearance, fitted to the tile; labels too small to read become bars). Previews are built lazily, a few per frame, and cached per (type, variant, template, appearance); the selected card follows the chosen template. A type without a parser shows a hand-authored illustration of the type (`DiagramKind::gallery_art`), and a failed build shows the starter source. Each card also shows the name and a **β** badge for beta syntaxes (header keyword ends in `-beta`).
- **Format icons (CR#3).** Under every card sit two small text labels: **Mermaid** (magenta) and **Python** (cobalt blue), in the 11 pt label font, smaller than the card name. A label is drawn in its colour when the entry can produce that format and greyed out (with a tooltip saying why) when it cannot. Mermaid: every one of the 33 types is compatible; Free Hand Canvas is not (it has no single Mermaid text), so its Mermaid label is greyed. Python: compatible when the type's `DiagramKind::python_target()` is not `Unavailable` (§9.8): node-and-edge types give Graphviz Python (including Mindmap, Tree View and C4), Architecture gives Diagrams Python, Free Hand Canvas gives Diagrams Python; Sequence, Gantt, Pie and the other types without a node-and-edge model have the Python label greyed. Both labels come from the same capability queries the Code tab toggle (§7.6, §9.8) uses, so the card and the tab always agree.
- Search matches name, keyword and synonyms ("fishbone" → Ishikawa, "ERD" → Entity Relationship, "spider" → Radar, "folder tree" → TreeView).
- Templates per type: **Blank** (header only), **Example** (the canonical example from the Mermaid docs), **Tutorial** (MAY; an example with inline `%%` comments explaining the syntax).
- **Paste Mermaid from Clipboard** creates a document and auto-detects the type.
- Double-click on a card = Create with Blank.

## 7.3 Document window layout

**CR-011 · Approved canvas design, 17 December 2026.** The [light wireframe](docs/ui/Alpana-accent-light.png) and [dark wireframe](docs/ui/Alpana-accent-dark.png) show the same selection at the same zoom. The numbered annotations belong to the design review. The native window renders only the editor. See [UI direction](docs/UI_DIRECTION.md#cr-011-approved-canvas) for interaction and acceptance details.

| Region | Default size | Behaviour |
|---|---|---|
| Document toolbar | 44 pt high | Keep native traffic lights and window dragging. Show palette toggle, document name, edited indicator, Canvas / Code switch, undo, redo, Redraw Canvas, Auto-Adjust, Export and inspector toggle. Compact actions retain accessible names and tooltips. |
| Document tabs | 44 pt high | Keep document switching, edited indicators, close and new document available. Scroll horizontally when necessary. |
| Palette | 252 pt, resizable 180–380 | Shapes and Layers on Mermaid documents. Preserve search, recent items, all drag actions, other shapes and pinned connectors on Free Hand. |
| Drawing tools | Top centre of canvas | Select and Hand plus available shape, arrow and text shortcuts. Use the active palette and existing placement gestures. |
| Canvas / Code | Remaining space | Canvas content fills the space between docks. Code retains its Preview pane and Problems. |
| Inspector | 284 pt, resizable 240–420 | Underlined Element and Diagram tabs, collapsible sections and schema-driven fields. Preserve existing editing, validation and undo. |
| Navigation | Lower corners | Zoom out, percentage (actual size), zoom in and fit on the left. Prefer bottom right for the 136 × 92 pt minimap. Move it clear of content and controls or hide it if there is no room. |
| Status | 28 pt high | Kind, direction, count and current message on the left. Validity or Problems, grid snapping, minimap and appearance on the right. |

## 7.4 Palette

- Content comes from `DiagramKind::palette()`. Sections differ per type (§12 lists them).
- Each item: icon (drawn by the real renderer at small size), name, tooltip with the Mermaid syntax it produces (for example `id1[(Database)]`).
- **Interactions:**
  - Drag an item onto the canvas → creates the element at the drop point (the item's centre under the cursor). For Structured/Hierarchy/DataChart types the drop point is snapped to the nearest valid slot, and a ghost preview shows the target slot during the drag.
  - Click an item → arms the Shape tool with that item; the next click on the canvas places it. Esc disarms.
  - Double-click an item → places it in the centre of the viewport (or next to the selection, connected, for FreeGraph types).
  - Drag an item onto an **existing edge** (FreeGraph) → inserts the node into the edge (A→B becomes A→new→B).
  - Drag an item onto a **container** (subgraph, namespace, group, boundary, lane) → creates it inside that container.
- **Edges section** (FreeGraph types): choosing an edge style sets the default style for new connections; dragging an edge item onto the canvas creates a dangling connector that must be attached at both ends (dangling edges are not valid Mermaid and are highlighted red until attached; on save they are dropped with a warning).
- A **Recent** section shows the last 6 items used in this diagram type.
- Search filters across all sections, by name, alias and Mermaid short name (typing `cyl` finds Database).
- **Other Shapes**: below the type's own sections, a collapsed section lists the shapes of every other type that has a palette, grouped by gallery category (§7.2) and then by type; every level starts collapsed and remembers its state. Search covers it too (a match opens its sections for the search only; typing a type's name lists all its shapes). Using one of these shapes changes the diagram type after a confirmation (§5.5, ADR-0013); afterwards the new type's shapes are on top and the old type moves into Other Shapes.

## 7.5 Inspector

Schema-driven: each diagram type supplies an `InspectorSchema` of typed fields. Field types: text, multiline text, identifier (validated live), number (with range), boolean, enum (popup), colour (with hex field), date, duration, list (add/remove/reorder rows), key-value map, data grid (DataChart types), code (YAML/JSON/CSS).

**Element tab** (selection-dependent):

- **One element:** its properties (id, label, shape/type, type-specific fields, style, class, link/click, metadata keys).
- **Several elements of the same kind:** shared properties; mixed values show "—"; editing applies to all in one undo step.
- **Edge:** source, target, arrow type (start/end markers), line style (solid/dotted/thick/invisible), label, minimum length, id, animation, curve, step (flowchart).
- **Nothing selected:** shows the Diagram tab.

**Diagram tab** (always available):

- **General:** title, direction (where supported), diagram-type keyword variant.
- **Appearance:** theme (including the "Alpana (base)" preset, §13.4), look, font family/size.
- **Mermaid Settings (CR-006):** collapsed by default; keys that only change Mermaid's own rendering (hand-drawn seed, layout (only values valid for this type), and the other keys listed in CR-006), under the tip "💡 These settings change how Mermaid renders the diagram. They do not change the canvas." Field labels and drop-down values are Proper Case ("Theme", "Look", "Hand Draw Seed", "Layout", and the look values "Classic", "Neo", "Hand Drawn"); the Mermaid values written to the file (`handDrawn`, `classic`, ...) and Mermaid keywords are unchanged.
- **Theme variables:** only enabled when theme = `base` (button "Switch to base theme to customise"); grouped as in the Mermaid theming docs; colour pickers.
- **Diagram config:** every key of this type's config block (§12), with defaults shown as placeholders. Only non-default values are written to the frontmatter.
- **Accessibility:** accTitle, accDescr.
- **Classes:** list of `classDef`s with an editor (add, rename, edit properties, delete; deleting asks whether to remove the `class` assignments too).
- **Advanced:** raw frontmatter YAML editor; directives (read-only with "Convert to frontmatter").

Changes are applied on commit (Return, focus loss, picker close). Text fields show a live preview on the canvas while typing but create one undo step.

## 7.6 Tabs and view modes

> CR-010: the three Enterprise presets add a third format, OpenTofu. See [docs/OPENTOFU.md](docs/OPENTOFU.md).

| Tab | Shortcut | Content |
|---|---|---|
| **Canvas** | ⌘1 | The interactive canvas (§8) |
| **Mermaid Code** | ⌘2 | The code editor (§9). Always in sync with the canvas |
| **Split** | ⌘\\ | Canvas and code side by side (toggle). Split orientation in View menu |

**Mermaid / Python toggle (CR#2).** The Code tab of every document has a two-way toggle at its top: **Mermaid** and **Python**. For the 33 Mermaid types both sides are available and **Mermaid is the default**. The Mermaid side is the editable code editor (§9); the Python side shows the Python generated from the current model (§9.8) and is **editable**: Python can be typed or pasted, and is applied to the canvas only through the Redraw dialog (§9.9). If a type has no Python (`python_target() == Unavailable`), the Python side shows a one-line comment saying so. For a **Free Hand Canvas** the toggle is **fixed on Python and greyed out**: Python is the only code view and its Python side is also editable (a selected Mermaid block still opens its own Mermaid editor, titled with the block's type and id, see §9.8). The toggle choice is kept per document tab.

**Foreign shapes (CR-004, ADR-0028).** While a diagram carries a shape of another type (§8.3), the Mermaid option of the toggle is disabled (tooltip: only Python shows everything) and Python is shown. Deleting the shape, or undoing its addition, enables Mermaid again. Mermaid cannot draw such a diagram, so the preview pane (below) shows only the message "Mermaid cannot draw this diagram: it has shapes that are not Mermaid. Only the Python preview is available." and the Python preview.

**Preview pane (CR-005).** The Code tab of a Mermaid document has a resizable **Preview** pane at its right, beside the editor; the **Preview** toggle at the right end of the Mermaid / Python row and a ✕ in the pane header show and hide it (open by default, remembered per document). It follows the chosen side. **Mermaid:** Mermaid's own drawing (§3.3) of the applied text, with zoom (−, %, +, 1:1, Fit) and the notices of §3.3; a ⓘ explains that it is drawn by Mermaid's own library. **Python:** the Render preview (§9.8). A window narrower than about 640 pt hides the pane without closing it. A Free Hand Canvas has no pane here; its Render preview is as in §9.8.

Switching tabs MUST be instant (< 16 ms) — the code is always up to date in memory, so nothing is generated on switch (Python is built only while the Python side is shown, and cached by revision). The selection follows across tabs: an element selected on the canvas is highlighted in the code (its span is selected and scrolled into view); placing the caret in the code selects the matching element on the canvas.

## 7.7 Menus

**Alpana:** About Alpana, Preferences… (⌘,), Services, Hide Alpana, Hide Others, Show All, Quit Alpana.

**File:** New Diagram… (⌘N; the gallery's **Free Hand** category creates a mixed canvas, so there is no separate "New Mixed Canvas" item), New from Clipboard (⇧⌘N), Open… (⌘O), Open Recent ▸, Close (⌘W), Save (⌘S), Save As… (⇧⌘S), Duplicate (⇧⌘D), Rename…, Move To…, Revert To ▸ (Last Saved), Export ▸ (Mermaid `.mmd`…, Python `.py`… where the type has Python, Markdown `.md`…, SVG…, PNG…, PDF…), Copy Mermaid (⌥⌘C), Copy as Markdown Block, Page Setup / Print (⌘P — prints the canvas).

**Edit:** Undo (⌘Z), Redo (⇧⌘Z), Cut, Copy, Paste (⌘V — on canvas pastes elements; if the clipboard has Mermaid text, ask "Paste as new elements / Replace diagram"), Paste and Match Style, Duplicate (⌘D), Delete (⌫), Select All (⌘A), Select All of Kind ▸, Find… (⌘F, finds labels/ids on canvas and text in code), Find and Replace (⌥⌘F), Rename Id… (⌘R).

**Insert** (diagram-specific): every palette item, plus "Insert Node Connected to Selection" (⌥⌘→ / ← / ↑ / ↓).

**Arrange:** Bring to Front / Send to Back (only meaningful for overlapping free shapes; z-order is canvas-only metadata), Align ▸ (left, centre, right, top, middle, bottom), Distribute ▸ (horizontal, vertical), Group into Container (⌘G; creates subgraph / namespace / group / boundary as the type allows), Ungroup (⇧⌘G), Auto-arrange Diagram (⇧⌘L), Auto-arrange Selection, Lock/Unlock position.

**View:** Canvas / Mermaid Code / Split, Zoom In (⌘+), Zoom Out (⌘−), Actual Size (⌘0), Zoom to Fit (⇧⌘1), Zoom to Selection (⇧⌘2), Show Grid (⌘'), Snap to Grid (⇧⌘'), Show Minimap (⇧⌘M), Show Palette, Show Inspector, Show Problems (⇧⌘E), Enter Full Screen.

**Code:** Format Document (⇧⌥F), Convert Directives to Frontmatter, Toggle Comment (⌘/), Go to Line (⌘L), Go to Element Definition, Next Problem (F8), Previous Problem (⇧F8), Insert Snippet ▸.

**Window / Help:** standard; Help contains "Mermaid Syntax Reference for <current type>" (opens the docs URL from Appendix D in the default browser), "About the name Alpana and the kolam icon", Keyboard Shortcuts, Release Notes.

## 7.8 Empty, loading and error states

- **Empty canvas:** a faint version of the kolam lotus from the app icon (Appendix F.5, 6 % opacity, never exported) above a centred hint: "Drag a shape from the palette, or double-click to add a <default element>. ⌘2 shows the Mermaid code." For FreeGraph types, double-click on empty canvas creates the type's default element there.
- **Loading / long auto-layout:** the kolam is traced petal by petal as a progress indicator (Appendix F.8).
- **Parse error:** banner (§2.5), canvas dimmed and read-only, Problems panel lists all diagnostics.
- **Unsupported construct:** if a parser meets a valid Mermaid construct the model does not support (stored as *passthrough*), the canvas shows a small grey "⋯ 2 statements not shown on canvas" chip; clicking it jumps to them in the code. Passthrough text is always written back unchanged.
- **Large diagram:** above 2,000 elements, auto-layout runs with progress in the status bar and can be cancelled.

## 7.9 Visual design of the app chrome

Follow [CR-011](docs/UI_DIRECTION.md#cr-011-approved-canvas) for document windows. Use neutral surfaces and restrained indigo selection, teal success and amber warnings. Use the same geometry in both appearances. The shared semantic colours live in `resources/brand/tokens.json` (§F.4).

- Keep the native Rust and egui implementation, macOS fonts, keyboard access and VoiceOver labels. Use flat, flush docks with fine separators. Provide a visible focus ring and a second selection cue such as an underline, handle or outline.
- Preserve Mermaid themes and user-defined diagram colours. Wireframe node colours illustrate explicit style choices. Appearance changes must not edit a diagram, change its undo history or add colour declarations to exported Mermaid.
- Animations: 120–200 ms ease-out for panel toggles, zoom-to-fit and auto-arrange (elements glide to new positions). New connectors are drawn as if traced by a fingertip (the stroke reveals itself from source to target over 180 ms). Respect "Reduce motion": no stroke reveal, no bloom.
- Brand motifs (the kolam lotus, rice-sheaf border, concentric circles) appear only in brand surfaces: app icon, About window, gallery header, empty states, splash and the Preferences header. They MUST NOT appear inside diagrams or exports unless the user picks the "Alpana" theme preset (§13.4). The rules are in Appendix F.

## 7.10 Onboarding

- First launch: a welcome screen where the kolam icon draws itself petal by petal, then the Alpana wordmark and a one-line explanation of the name appear ("Named after আলপনা, the Bengali art of freehand white patterns on the floor. Icon: Hrudaya Kamalam kolam."). A "Learn more" link opens the Wikipedia article in the browser. Then a 4-step coach-mark tour (palette → canvas → Mermaid Code tab → save), skippable and re-openable from Help.
- Each diagram type's Tutorial template (MAY) teaches its syntax.

---

# 8. Canvas specification

## 8.1 Unlimited canvas

- **No size limit.** World coordinates are `f64` points in an unbounded plane. There is no page, border or maximum extent. Content can be placed at any coordinate; the canvas grows in every direction.
- To keep precision at huge coordinates, rendering subtracts the camera origin in `f64` before converting to `f32` for the GPU (camera-relative rendering).
- **Zoom range:** 2 % to 6,400 %. Zoom steps for ⌘+/⌘−: 10, 25, 33, 50, 67, 75, 100, 125, 150, 200, 300, 400, 800, 1600, 3200, 6400 %.
- **Culling:** only elements whose bounds intersect the viewport (plus a 10 % margin) are tessellated and drawn, using the R-tree (`rstar`). Level of detail: below 25 % zoom labels are drawn as grey bars; below 8 % elements are drawn as plain rectangles.
- **Coordinates for new documents:** diagrams start at origin (0, 0). Zoom to Fit frames the content bounds with 48 pt padding.

## 8.2 Navigation

| Input | Action |
|---|---|
| Two-finger scroll (trackpad) / scroll wheel | Pan |
| Pinch (trackpad) | Zoom around the pinch centre |
| ⌘ + scroll wheel | Zoom around the cursor |
| Space + drag, middle-mouse drag, Hand tool (H) | Pan |
| Smart zoom (two-finger double tap) | Toggle between Zoom to Fit and 100 % around the pointer |
| ⌘0 / ⇧⌘1 / ⇧⌘2 | 100 % / Fit / Selection |
| Minimap drag | Pan |
| Arrow keys (nothing selected) | Pan 40 pt (⇧: 200 pt) |

Panning has inertia on trackpads (follow system momentum events). The camera position is saved in the layout sidecar.

## 8.3 Tools

| Tool | Key | Behaviour |
|---|---|---|
| Select | V | Default. Click selects; drag on empty canvas = marquee (touch-select; ⌥ = fully-enclosed only); ⇧-click toggles |
| Hand | H | Pan only |
| Shape | S | Places the armed palette item (last used if none) |
| Connector | C | Drag from any element or draw freely on the canvas when an edge style is armed; endpoints snap-connect to shapes (CR-002). In Hierarchy types the armed **Branch** connector joins two existing nodes (re-parent) or adds a child, and has no free end (CR-008) |
| Text | T | Places a text element where the type has one (flowchart `text` shape, notes) |

**Shapes of other types (CR-004, ADR-0028).** Dropping a palette item from "Other Shapes" on a document that has content does not change its type when the type has Python: after "Adding <Shape> breaks Mermaid standards, but Python (Diagrams) code will still be available. Is that okay?" (Yes / No, No focused), the shape is kept in the layout block (`foreign`, `foreign_links`), the Mermaid text is untouched, and connectors to it are kept too. A type without Python (Sequence, Gantt, Pie, ...) refuses the drop with a message. A blank or header-only document, an edge style and insert-in-edge still switch the type (ADR-0013).

The Hand tool selects and moves a shape under the pointer, so a shape can be moved while an edge style is armed; on blank canvas it pans the canvas. The Select tool draws an armed edge from a shape, except that a press on the body of an already-selected shape moves it.

Esc always returns to Select and cancels any in-progress operation.

## 8.4 Selection and manipulation (FreeGraph)

- **Move:** drag selected elements. Containers move with their children. Arrow keys nudge 1 pt (⇧: 10 pt). Moving is geometry-only (no code change) **unless** the element is dropped into or out of a container, which re-parents it (a code change).
- **Resize:** 8 handles. Shapes keep minimum size to fit their label. ⇧ keeps aspect ratio; ⌥ resizes from the centre. Size is geometry-only, except where the diagram stores size (flowchart image/icon `w`/`h`, block column span `:n`).
- **Re-parent:** dragging an element over a container highlights the container; dropping makes the element its child. Dragging out to empty canvas moves it to the top level (or to the parent container).
- **Duplicate:** ⌘D or ⌥-drag. New ids are generated; internal edges between duplicated elements are duplicated too.
- **Delete:** ⌫. Deleting a node deletes its attached edges. Deleting a container asks: "Delete container only (keep contents)" or "Delete container and contents" (default: container only).
- **Lock:** locked elements cannot be moved by drag (canvas-only metadata).
- **Z-order:** canvas-only, only for overlapping elements.

## 8.5 Connecting (FreeGraph)

- Hovering an element shows **connection handles** on its four sides (N, E, S, W). Shapes such as diamonds and circles put handles on their outline.
- **Drag from a handle** → a rubber-band connector follows the pointer:
  - Release on another element → creates an edge using the current default edge style. The target highlights while hovered; the nearest side is chosen automatically, or exactly the handle under the pointer if the pointer is over one.
  - Release on empty canvas → **quick-add popover** with the 6 most common shapes for this type plus search. Choosing one creates the node at the release point, connected. Esc cancels (no dangling edge is created).
  - Release on the source element itself → creates a self-loop where the type supports it.
- **Quick connect:** with one node selected, ⌥⌘ + arrow key creates a new node of the same kind in that direction (offset by the layout spacing) and connects it. Repeating continues the chain.
- **Reconnect:** drag either end of a selected edge to another element.
- **Edge label:** double-click an edge to edit its label; the label sits at the midpoint and can be dragged along the path (canvas-only offset).
- **Interactive edge bending (CR-001):** Selecting an edge displays its endpoint handles without moving segments on plain drags; double-clicking an edge activates bend-editing mode on that edge (`bend_editing`), revealing draggable interior bend vertex handles and segment midpoint handles. Dragging a segment midpoint or line inserts a bend waypoint; dragging a bend vertex adjusts it (with grid snapping and undo); double-clicking an interior bend vertex (or choosing **Reset Edge Route** / running **Auto-arrange** with that edge selected) removes manual bends and straightens/re-routes only that edge. Stored manual routes persist in `@alpana` `edge_routes` (`route`), re-anchoring endpoints to attached node outlines when connected nodes move. Running **Auto-arrange** with shapes selected arranges only the selected shapes; running **Auto-arrange** with nothing selected arranges the whole diagram.
- **Armed edge-draw mode & freehand connectors (CR-002):** Selecting any item from the `Edges` / relations palette category (`Arrow`, `Thick line`, `Dotted line`, etc.) visually arms Edge Drawing mode on the canvas (crosshair cursor + subtle canvas mode banner + highlighted palette item) and lets the user freely draw a connector anywhere on the canvas before snap-connecting either end to a shape:
  - Dragging from a shape or handle to another shape creates a valid Mermaid connection immediately.
  - Drawing onto empty canvas (one or both ends unattached) creates an editable, bendable **draft connector** on the canvas rather than blocking the user. While any draft connector remains unattached, the bottom status bar clears `"Valid Mermaid"` and surfaces an error chip/Problems entry, and the Code tab displays the Mermaid validity warning while keeping the canvas fully editable so the user can finish connecting both ends.
  - In Hierarchy types (Mindmap, Tree View, Treemap, Ishikawa) the armed connector is **Branch** (CR-008): drag from a parent node onto another node to re-parent it, or onto blank canvas to open the shape list and add a child. It must start on a node, never makes a draft connector, and writes only indentation.
  - Snap-dragging the free end(s) onto shapes promotes the draft connector into a real Mermaid statement in the active style, clears the error, restores `"Valid Mermaid"`, and syncs the Code tab immediately.
- **Edge routing on canvas:** orthogonal routing with rounded corners (radius 5 pt) by default, avoiding nodes; straight and curved options in Preferences. Users **MUST** be able to add, move, and remove waypoints by clicking/dragging on edge segments or bend handles (CR-001). The canvas route never changes the Mermaid output, because Mermaid lays out edges itself.
- **Type-specific edges:** the edge palette and the inspector only offer edge kinds valid for the diagram (for example class relations, ER cardinalities, architecture port sides). Invalid connections (for example a use case `include` between two actors) are refused with a short tooltip explaining why.

## 8.6 Snapping, guides and grid

- Grid: 20 pt dots; Snap to Grid toggle (⇧⌘'). Holding ⌘ while dragging temporarily inverts snapping.
- Smart guides: alignment lines to other elements' edges and centres, equal-spacing indicators, within 6 screen pixels.
- **Grid Layout diagram type:** snapping is to grid **cells** (row/column tracks), not to points (§12.2).

## 8.7 Containers

Container kinds by type: flowchart/grid/agentflow `subgraph`/`flow`; swimlane lanes; class `namespace`; state composite states; ER subgraphs; C4 boundaries; architecture `group`; use case `systemBoundary`; block composite `block … end`; sequence `box`; requirement none.

- Containers auto-grow to fit children plus 24 pt padding (they never shrink below their children).
- Title bar on top; double-click to rename.
- Collapse/expand (where Mermaid supports `@{ view: collapsed }` — flowchart and agentflow — the collapsed state is written to code; elsewhere it is canvas-only).

## 8.8 In-place text editing

- Double-click any element (or press Return with one element selected) to edit its label in place. Typing with a single element selected starts editing and replaces the label (like Whimsical).
- Return commits; ⇧Return inserts a line break (written as `<br>` in plain labels, or as a newline inside a markdown string if the label is already a markdown string); Esc cancels.
- Tab commits and, in Hierarchy types, creates a child; Return in Hierarchy types creates a sibling (outline-style editing, as in mind-mapping tools).
- Rich text: ⌘B / ⌘I convert the label to a markdown string (`` "`**…**`" ``) where the type supports markdown strings.

## 8.9 Clipboard

- **Copy** puts three representations on the pasteboard: an internal format (exact elements and geometry), plain text Mermaid of the selection (a valid standalone diagram including the header), and PNG/SVG of the selection.
- **Paste** of the internal format pastes elements with new ids at the pointer (or offset +20 pt). Paste of Mermaid text: see Edit > Paste (§7.7). Pasting across diagram types is allowed only where elements are compatible (for example flowchart ⇄ swimlane ⇄ agentflow ⇄ grid layout nodes); otherwise the Mermaid text is pasted into the code editor instead.

## 8.10 Context menus

Right-click on element: Edit Label, Change Shape ▸, Style ▸ (Apply Class, Save Style as Class, Clear Style), Connect To… (search popup), Insert Node in Edge (on edges), Reverse Edge, Edge Type ▸, Group into Container, Bring to Front/Send to Back, Lock, Copy Mermaid of Selection, Reveal in Code (jumps to the Code tab with the span selected), Delete.

Right-click on empty canvas: Paste, Add <palette items> here, Auto-arrange, Zoom to Fit, Diagram Settings.

## 8.11 Rendering pipeline

`DiagramModel + Geometry + EffectiveConfig → Scene → (egui painter | SVG writer)`

- `Scene` is a retained list of primitives: paths (with fill, stroke, dash, opacity), text runs (font, size, weight, colour, alignment, wrap width), images, icons, markers (arrowheads, crow's feet, diamonds, circles, crosses, half-arrows), and clip groups.
- The same `Scene` is used for the canvas and for SVG/PNG/PDF export, so exports match the canvas exactly.
- Text measurement uses the same font metrics in both paths. Label boxes are sized from measured text plus padding (Mermaid defaults: `padding 15`, node spacing 50, rank spacing 50 unless the diagram config says otherwise).
- Selection, hover, handles, guides and brand motifs are drawn in an overlay layer that is never exported.
- The canvas is a **faithful approximation** of what Mermaid draws, not a pixel copy: shapes, markers, colours from themes, and fonts should match closely; layout positions are the user's (or our auto-layout).

## 8.12 Performance budgets (canvas)

| Scenario | Budget |
|---|---|
| Pan/zoom with 5,000 elements | 60 fps on a 2016 13" MacBook Pro (Intel Iris 550), 120 fps on Apple Silicon ProMotion |
| Drag 200 selected elements | 60 fps |
| Drop shape → code updated | < 50 ms |
| Idle CPU | < 1 % (redraw only on input, animation or model change) |

---

# 9. Mermaid Code tab specification

## 9.1 Editor

- Monospaced font (SF Mono where available, else Menlo), 12 pt default, adjustable (⌘+ / ⌘− while the editor has focus).
- Line numbers, current-line highlight, matching-bracket highlight for `[ ] ( ) { } " "`, indentation guides, soft wrap toggle.
- Undo/redo shared with the document stack (§5.5).
- Tab inserts 4 spaces (configurable 2/4/tab). Auto-indent after block openers (`subgraph`, `loop`, `alt`, `{`, `namespace`, `block`, `section`, `box`, `flow`, `systemBoundary`, …). Typing `end` or `}` outdents.
- Handles at least 50,000 characters (Mermaid's default `maxTextSize`) with no visible lag; beyond that shows a non-blocking warning that most Mermaid renderers will reject the diagram.

## 9.2 Syntax highlighting

Token classes: header keyword, frontmatter (YAML highlighting), directive, comment, keyword (statement keywords such as `subgraph`, `participant`, `section`, `class`, `style`), identifier, label/string, markdown string, arrow/operator, number, date, colour literal (shows a small swatch), metadata block `@{…}`, error. Each diagram type's lexer provides the tokens; highlighting is incremental per line. Default colour scheme uses the brand tokens (Appendix F.3) on rice paper (light) and earth floor (dark).

## 9.3 Diagnostics

- Errors and warnings with line/column spans, shown as squiggles, gutter icons, hover popovers and the Problems panel (⇧⌘E).
- Messages must be actionable: say what was expected and what was found, for example `Expected ':' after task name in journey (line 5)`.
- **Quick fixes** (lightbulb, ⌘.) where possible: quote a label containing reserved characters; capitalise a node named `end`; replace a deprecated keyword (`flowchart-elk` → `flowchart` + `layout: elk`; `flowchart.htmlLabels` → root `htmlLabels`; `defaultRenderer` removed in v12); convert directive to frontmatter; add missing `end`; replace a `-beta` keyword or remove it according to the target version.
- Warnings (not errors) for: secure config keys in frontmatter, features newer than the target Mermaid version, exceeding `maxTextSize`/`maxEdges`, unknown metadata keys, unused `classDef`s, references to undeclared ids where the type does not auto-create them.

## 9.4 Auto-completion

Context-aware completions from the diagram type: statement keywords, existing ids (after an arrow), shape short names inside `@{ shape: … }`, config keys inside frontmatter (from the schema, with value enums), theme variable names, class names after `:::` and `class`, participant names in sequence messages, branch names in gitGraph `checkout`/`merge`, task ids after `after` in Gantt. Snippets for each type (Insert Snippet menu and completion list).

## 9.5 Automatic rendering

- **There is no Render button.** Every change re-parses after a **150 ms debounce** (configurable 0–1000 ms). A paste is parsed immediately.
- When the parse succeeds, the canvas updates (§10.4). When it fails, see §2.5.
- Opening a file or pasting into an empty editor triggers **auto-layout** of all elements; later edits only lay out newly added elements next to their neighbours.

## 9.6 Diagram type detection

1. Skip frontmatter, directives, blank lines and `%%` comments.
2. Read the first token of the first statement, ignoring a trailing `:` or `;` (`gitGraph:`), and match against the registry's header keywords (case-sensitive as Mermaid is): `flowchart`, `graph`, `swimlane-beta`, `sequenceDiagram`, `classDiagram`, `classDiagram-v2`, `stateDiagram`, `stateDiagram-v2`, `erDiagram`, `journey`, `gantt`, `pie`, `quadrantChart`, `requirementDiagram`, `usecase-beta`, `gitGraph`, `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment`, `mindmap`, `timeline`, `zenuml`, `sankey` / `sankey-beta`, `xychart` / `xychart-beta`, `block` / `block-beta`, `packet` / `packet-beta`, `kanban`, `architecture-beta`, `radar-beta`, `eventmodeling`, `treemap-beta` (also accept `treemap`), `venn-beta`, `ishikawa-beta`, `wardley-beta`, `cynefin-beta`, `treeView-beta`, `agentflow` / `agentflow-beta`.
3. **Grid Layout** is detected when the header is one of the grid-capable types (flowchart, agentflow, state, class, ER, requirement, use case, mindmap) **and** the effective config has `layout: grid`. The document then opens as the Grid Layout type (§12.2), whose underlying syntax is the base type's.
4. If nothing matches, show "Unknown diagram type" with a list of supported keywords, and keep the canvas empty.
5. If the detected type differs from the document's current type, switch the document type (undoable), and update palette and inspector. Show a brief toast "Switched to Sequence diagram".

## 9.7 Formatting

**Format Document** (⇧⌥F) rewrites the code in the canonical style of the serializer (§10.2): consistent indentation (4 spaces), one statement per line, normalised arrow spacing (`A --> B`), and quoting only where needed. Comments are kept. Formatting is never automatic unless "Format on save" is on (default off), so hand-written code is respected.

## 9.8 Generated Python (CR#2, CR#3)

> CR-010: the three Enterprise presets add a third format, OpenTofu. See [docs/OPENTOFU.md](docs/OPENTOFU.md).

The Code tab's Python side (§7.6) and File > Export > Python show a program generated from the validated model.

- **Per-type capability.** `DiagramKind::python_target() -> PythonTarget { Unavailable, Graphviz, Diagrams }` (default `Unavailable`; one line in the kind's own file, ADR-0007). The gallery's Python icon (§7.2) and the toggle read the same value.
- **Graphviz** (the `graphviz` package): Flowchart, Grid Layout, Swimlanes, Agentflow, Class, State, Entity Relationship, Requirement, Use Case, Block, C4, Mindmap and Tree View. The program is built from `DiagramModel::elements()` (label, parent, endpoints, container flag) by a shared generator that never names a kind. Two properties add detail: a Class `members` or ER `attributes` property makes the node a Graphviz `record` (title over left-aligned lines, record characters escaped), and a type whose paradigm is Hierarchy (Mindmap, Tree View) is drawn left to right with one edge from each entry to its children. A `title` element is not drawn. **Diagrams** (the `diagrams` package): Architecture (cloud icons through the pinned icon map) and Free Hand Canvas (free shapes, groups and links; blocks are listed as skipped, as in `docs/DAC_SPEC.md`). **Unavailable**: Sequence, ZenUML, Gantt, Timeline, Kanban, GitGraph, User Journey, Event Modeling, Packet, Pie, XY Chart, Quadrant, Sankey, Radar, Treemap, Venn, Ishikawa, Wardley and Cynefin show `# Python is not available for <Name> diagrams: Alpana generates Python only for node-and-edge types.` (a type moves to Graphviz by changing one file).
- **Edited code is parsed, never executed.** The Python side can be edited or pasted over; the text is read as a safe subset (§9.9), never run. While the Mermaid code has errors the generated Python comes from the last valid model, under the header `# Generated from the last valid diagram`.
- **Safety.** Generated from the validated model only, never from document text. Every string is a quoted ASCII literal; a node keeps its Mermaid id as its Python name when that is a plain ASCII identifier that is not a Python keyword, not a name the program uses (`Cluster`, `Diagram`, `Edge`, an imported class) and not already taken, otherwise it is `n0`, `n1`, … (so ids survive a round trip through Python); class names come from a fixed allowlist. Nothing is executed on open: a program runs only when the user presses **Render preview**, with the process rules of `docs/DAC_SPEC.md` (direct argv, no shell, temp directory, timeout, output cap). **Render preview (ADR-0027).** For a type whose `python_target()` is Graphviz or Diagrams, the Python side has a **Render preview** button. It runs the program regenerated from the model at the moment of the click, never the text in the pane: edited or pasted Python is not run, and the tab says so while the pane is edited. The picture appears in a resizable panel on the right, with a note when the diagram has changed since; a missing Python runtime, a missing Graphviz, a timeout (30 s) or a failure shows a message that names the fix. The same runtime as the Free Hand preview is used (`tools/setup-preview-runtime.sh`, `ALPANA_PYTHON`).
- **Foreign shapes (CR-004, ADR-0028).** Shapes of other types placed on a Mermaid diagram (§8.3) are written as one node each, and their connectors as edges, after the nodes of the model (`alp_sync::python::for_document`). They are in no other output: the Mermaid text, the Mermaid side of the preview pane and Mermaid/Markdown export leave them out (export of Mermaid is disabled while any exist).
- **Free Hand blocks.** On a Free Hand Canvas the toggle is fixed on Python (§7.6). With a Mermaid block selected, the Code tab opens that block's Mermaid editor (titled with its type and id) and hides the toggle, since the block's code can be edited nowhere else.

---

## 9.9 Paste and redraw

1. **Paste asks before it redraws.** After code is pasted into the Code tab (Mermaid or Python side), if the paste adds a line break or at least 40 bytes, a modal dialog asks "Redraw the canvas from the new code?" with **Redraw** (Return) and **Keep old code** (Escape). Until it is answered nothing reaches the document, and saving writes the old text. Keep puts back exactly the old text and caret. Redraw applies the code as one undo step. Small pastes and typing apply live, as before.
2. **Python is parsed, never executed.** Pasted Python is read by a small parser (`alp-sync` `python_parse`). Accepted:
   - `from graphviz import Digraph` or `Graph`, `import graphviz`, `Digraph(...)` with `graph_attr` rankdir, `g.node`, `g.edge`, `g.edges`, `g.attr(rankdir|label)`, `with g.subgraph(name="cluster_*")`; `render` and `view` are no-ops.
   - `from diagrams import Diagram, Cluster, Edge`, `from diagrams.<pkg> import Class`, `with Diagram(..., direction=)`, `with Cluster(...)`, node construction, chains with `>>`, `<<`, `-`, `Edge(label=)`, and lists on either side.
   Everything else (def, class, for, if, while, calls to unknown functions such as `exec`, `eval`, `os.system`, `__import__`, f-strings, comprehensions) is skipped and counted in the dialog as "N statements are left out". Caps: 10 MB input, nesting 64, 2,000 nodes, 5,000 edges.
3. **A parsed graph is drawn as the type of the document.** The graph replaces the document text (the old frontmatter and directives are kept). `DiagramKind::import_graph` lets a type write the graph: Flowchart, Class, State, Entity Relationship, Architecture, Mindmap and Tree View do. Every other type, and a type whose text would not parse, gets a Flowchart; the dialog says so when the document type changes.
   - Flowchart, State, Class and ER: nodes and edges. Class and ER read the lines of a Graphviz `record` label as members and attributes (title first); ER also draws groups as `subgraph`; Class and State leave groups out.
   - Architecture: nodes are services (icon from the icon class, else `server`), groups are groups, edges connect right to left (bottom to top for a top-to-bottom graph); edge labels are left out.
   - Mindmap and Tree View: edges make a tree (a node reached twice stays under its first parent; several roots hang under one root in a Mindmap).
   - A node's Python name becomes its id when it is a valid, unreserved id for that type.
4. **Pasted Mermaid** shows the detected type, element count and error count. With errors the canvas keeps the last valid diagram.
5. **Typed edits on the Python side** show a banner "Python edited. [Apply to canvas] [Discard]". Apply opens the same dialog.

# 10. Canvas ⇄ Code synchronisation engine

## 10.1 Principles

1. **Code is the single source of truth for semantics.** The model is always what the current code parses to.
2. **The layout sidecar is the source of truth for geometry.** Mermaid has no positions (except Grid Layout placements, block columns and a few data positions such as Wardley coordinates, which are semantics).
3. **Respect hand-written code.** A canvas edit changes only the text spans affected by that edit. Formatting, comments, ordering and unknown statements elsewhere stay byte-for-byte identical.
4. **Never diverge.** If the code does not parse, the canvas is read-only until it does.

## 10.2 Canonical serializer

Each `DiagramModel::serialize` produces canonical code, used for new documents, for newly inserted statements, for Format Document and for exports with "Normalise code" ticked. Canonical style rules:

- Header first (after preamble), then declarations in creation order, then relationships in creation order, then `classDef`s, then `class` assignments, then `style`/`linkStyle`, then `click`/links, then accessibility statements at the top of the body (after header).
- 4-space indentation per nesting level.
- Labels quoted only when required. Ids generated per §5.2.
- Output MUST be deterministic: the same model always gives the same text.

## 10.3 Minimal text edits (canvas → code)

The parser builds a lossless **CST** (concrete syntax tree): a token stream that concatenates back to the source exactly, plus an arena of statement nodes with leading trivia (whitespace and comments), built through a shared `CstBuilder` (ADR-0005; no `rowan`). Spans cover every statement and token. Each model element maps to the CST spans that define it (`SpanMap`).

When a canvas command changes semantics:

| Change | Text edit |
|---|---|
| Add element | Insert a new canonical statement after the last statement of the same kind (or at the end of the target container block), with the indentation of its siblings |
| Delete element | Delete its statement(s) and their leading comment trivia. If an element is defined inline in a chained statement (`A --> B --> C`), rewrite just that statement |
| Rename label / change shape / change property | Replace just the token span of the label/shape/property |
| Connect / reconnect / change edge type | Insert/replace the edge statement or the operator token |
| Re-parent | Move the statement into the target block (cut + insert) |
| Reorder (Structured types) | Move statements |
| Diagram config change | Edit the YAML node in the frontmatter (create the frontmatter block if missing) |

After every edit the engine re-parses the new text and **asserts** that the resulting model equals the expected model (debug builds: panic; release: fall back to full canonical regeneration of the body and log a warning). This keeps minimal editing safe.

## 10.4 Reconciliation (code → canvas)

When new code parses successfully:

1. Match new elements to old ones: by Mermaid id first; then for id-less elements (edges, messages, tasks) by (kind, endpoints, label) and finally by ordinal position.
2. Matched elements keep their geometry.
3. New elements get positions from **incremental auto-layout**: placed near their connected neighbours, in the diagram's direction, avoiding overlaps.
4. Removed elements disappear (with a 120 ms fade).
5. If more than 50 % of elements are new (for example a large paste), run a full auto-layout instead.

**Selection follows the tab.** Switching from Canvas to Code (button, shortcut or menu) moves the caret to the primary selected element's statement, scrolls it into view and shows it as the current line; a statement that spans several lines is selected whole. It happens once per switch, so it never fights the caret afterwards, and nothing is moved when nothing is selected, the code has errors, or the kind has no span map. Switching back selects the element whose statement (innermost first) contains the caret, but only if the caret was moved in the Code tab.

## 10.5 Auto-layout

`Arrange > Auto-Adjust Diagram` (⇧⌘L) runs the type's layout and animates elements to the result. The menu also offers the algorithm when several are valid: **Layered** (Sugiyama; default for FreeGraph), **Grid**, **Tree** (Reingold–Tilford/Walker; Hierarchy types), **Radial** (mindmap), **Force-directed** (architecture), **Type-specific** (all Structured and DataChart types always use their own layouts). Layout direction follows the diagram's `direction` (TB/TD/BT/LR/RL).

The layered layout in `alp-layout` MUST implement: cycle breaking, rank assignment (network simplex or longest path + tightening), crossing minimisation (barycenter / median, 24 sweeps max), coordinate assignment (Brandes–Köpf), container (cluster) support, respect for edge minimum length (extra dashes), label-aware spacing, and orthogonal edge routing.

## 10.6 Canvas-only vs semantic changes (summary)

| Canvas action | Changes code? |
|---|---|
| Move / resize / route edge / z-order / lock / collapse (non-Mermaid) / camera | No (layout sidecar only) |
| Add / delete / connect / reconnect / label / shape / style / class / re-parent / reorder / data value | Yes |
| Grid Layout: move to another cell | Yes (`row`/`column` placement) |
| Block: change column span | Yes (`id:n`) |
| Wardley / Quadrant / XY / Pie / Radar / Sankey / Venn value drags | Yes (coordinates/values are semantics) |

---

# 11. Files: open, save, import, export

## 11.1 Supported file types

| Extension | Read | Write | Notes |
|---|---|---|---|
| `.mmd`, `.mermaid` | ✓ | ✓ (default) | Plain Mermaid text, UTF-8, LF line endings (keep CRLF if the file had them) |
| `.md`, `.markdown` | ✓ | ✓ (export, and save-back) | Mermaid inside ```` ```mermaid ```` fenced blocks |
| `.svg`, `.png`, `.pdf` | — | ✓ (export) | From the canvas Scene |
| `.txt` | ✓ | — | Treated as Mermaid if it parses |

## 11.2 Opening

- File > Open, Open Recent, Finder double-click, drag a file onto the Dock icon or onto any window, or `open -a Alpana file.mmd`.
- **Markdown files:** scan for fenced blocks with info string `mermaid` (also `mmd`). If there is one, open it. If there are several, show a picker with thumbnails ("Open block 1 of 4…", "Open all"). On save, write the block back into the same position in the Markdown file, leaving the rest of the file byte-for-byte unchanged.
- Dropping a file onto a canvas that already has content asks: "Open in new window" (default) or "Replace this diagram".
- Encoding: UTF-8 (with or without BOM; keep the BOM if present). Reject binary files with a clear message.
- **External changes:** watch the open file (FSEvents). If it changes on disk and the document has no unsaved changes, reload silently, keeping geometry through reconciliation (§10.4). If there are unsaved changes, show "The file was changed by another application. Keep my version / Reload".

## 11.3 Saving

- ⌘S saves to the document's file; an untitled document opens a Save panel with format popup (`Mermaid (.mmd)` default, `Mermaid (.mermaid)`, `Markdown (.md)`).
- **What is written:** exactly the current Mermaid Code tab text, plus (optionally) the layout-metadata comment (§11.4). The saved file must render in any Mermaid renderer.
- Autosave and Versions: SHOULD support macOS-style autosave (in-place save after 5 s idle when the document has a file; untitled documents autosaved to `~/Library/Application Support/Alpana/Autosave/`). File > Revert To shows saved versions.
- Saving with errors is allowed (the code is the user's) but shows a warning sheet the first time: "This diagram has syntax errors and will not render in Mermaid. Save anyway?" (with "Don't ask again").

## 11.4 Layout metadata (keeping canvas positions in a Mermaid file)

Mermaid has no node positions, but users expect their arrangement to survive closing and reopening. The app stores geometry in a **Mermaid comment block** at the end of the file, which Mermaid ignores:

```mermaid
flowchart TD
    n1["Receive order"] --> n2{"In stock?"}

%% @alpana v1
%% eyJ2IjoxLCJwb3MiOnsibjEiOlswLDAsMTQwLDQ4XSwibjIiOlsyMDAsMCwxMDAsMTAwXX19
%% @end
```

- Payload: JSON (Appendix E), compressed with deflate and base64-encoded, wrapped at 100 characters per line, each line prefixed with `%% `. A human-readable JSON mode MAY be offered (Preferences).
- Preferences > Files > **Store canvas layout in file**: *Always* (default) / *Ask* / *Never*. With *Never*, a sidecar `<name>.mmd.layout.json` MAY be written next to the file instead (option), or the layout is regenerated by auto-layout on each open.
- **Save As Plain Mermaid** / **Export Mermaid** always omit the block unless the user ticks "Include canvas layout".
- On open, a missing, corrupt or out-of-date block is ignored (with a log line) and auto-layout is used for elements without positions.
- The block is never shown in the Mermaid Code tab by default (it is folded into a single grey line "canvas layout data" that can be expanded). It is not part of the undo history.

## 11.5 Export

| Export | Options |
|---|---|
| Mermaid `.mmd` | Include frontmatter (on), include canvas layout (off), normalise code (off), target Mermaid version |
| Markdown `.md` | As above, wrapped in ```` ```mermaid ```` with an optional heading = diagram title |
| Copy Mermaid (⌥⌘C) | Plain text to clipboard, no layout block |
| Copy as Markdown block | Fenced block to clipboard |
| SVG | Whole diagram or selection; background transparent/white/theme; embed fonts as paths (off); include accessibility `<title>`/`<desc>` from accTitle/accDescr |
| PNG | Scale 1×/2×/3×/custom DPI; background; max 16,384 px per side (tile-render larger diagrams or refuse with a message) |
| PDF | Vector; page = diagram bounds or fit to A4/Letter |

## 11.6 Recent files and state

Use `NSDocumentController` recent documents (security-scoped bookmarks when sandboxed). Per-document view state (active tab, split, panel widths, camera) is kept in the layout block (camera) and in `~/Library/Application Support/Alpana/state.json` keyed by file bookmark (UI state).

---

# 12. Diagram type specifications

Each subsection follows the same structure: **Identity** (header keyword, config key, status, Mermaid version, paradigm, docs URL) · **Syntax** · **Model** · **Palette** · **Canvas behaviour** · **Inspector** · **Config keys** · **Validation** · **Example output**. The syntax summaries are condensed from the official documentation (Appendix D); implementers MUST read the official page for each type and add every example on it to the test corpus (§16.2).

Overview:

| # | Diagram type | Header keyword(s) | Config key | Status | Paradigm |
|---|---|---|---|---|---|
| 12.1 | Flowchart | `flowchart`, `graph` | `flowchart` | Stable | FreeGraph |
| 12.2 | Grid Layout | base type + `layout: grid` | `grid` | Stable (12.3+) | FreeGraph (cell-snapped) |
| 12.3 | Swimlanes | `swimlane-beta` | `swimlane` | Beta (11.16+) | FreeGraph (lanes) |
| 12.4 | Sequence | `sequenceDiagram` | `sequence` | Stable | Structured |
| 12.5 | Class | `classDiagram`, `classDiagram-v2` | `class` | Stable | FreeGraph |
| 12.6 | State | `stateDiagram-v2`, `stateDiagram` | `state` | Stable | FreeGraph |
| 12.7 | Entity Relationship | `erDiagram` | `er` | Stable | FreeGraph |
| 12.8 | User Journey | `journey` | `journey` | Stable | Structured |
| 12.9 | Gantt | `gantt` | `gantt` | Stable | Structured |
| 12.10 | Pie | `pie` | `pie` | Stable | DataChart |
| 12.11 | Quadrant Chart | `quadrantChart` | `quadrantChart` | Stable | DataChart |
| 12.12 | Requirement | `requirementDiagram` | `requirement` | Stable | FreeGraph |
| 12.13 | Use Case | `usecase-beta` | `usecase` | Beta (12.0+) | FreeGraph |
| 12.14 | GitGraph | `gitGraph` | `gitGraph` | Stable | Structured |
| 12.15 | C4 | `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment` | `c4` | Experimental | FreeGraph |
| 12.16 | Mindmap | `mindmap` | `mindmap` | Stable | Hierarchy |
| 12.17 | Timeline | `timeline` | `timeline` | Stable | Structured |
| 12.18 | ZenUML | `zenuml` | `zenuml` | Stable (external plug-in) | Structured |
| 12.19 | Sankey | `sankey` (`sankey-beta`) | `sankey` | Stable (10.3+) | DataChart |
| 12.20 | XY Chart | `xychart` (`xychart-beta`) | `xyChart` | Stable | DataChart |
| 12.21 | Block | `block` (`block-beta`) | `block` | Stable | FreeGraph (column grid) |
| 12.22 | Packet | `packet` (`packet-beta`) | `packet` | Stable (11.0+) | Structured |
| 12.23 | Kanban | `kanban` | `kanban` | Stable | Structured |
| 12.24 | Architecture | `architecture-beta` | `architecture` | Beta (11.1+) | FreeGraph (ports) |
| 12.25 | Radar | `radar-beta` | `radar` | Beta (11.6+) | DataChart |
| 12.26 | Event Modeling | `eventmodeling` | `eventmodeling` | Stable (11.15+) | Structured |
| 12.27 | Treemap | `treemap-beta` | `treemap` | Beta | Hierarchy |
| 12.28 | Venn | `venn-beta` | `venn` | Beta (11.12.3+) | DataChart |
| 12.29 | Ishikawa | `ishikawa-beta` | `ishikawa` | Beta (11.12.3+) | Hierarchy |
| 12.30 | Wardley Map | `wardley-beta` | `wardley-beta` | Beta (11.14+) | DataChart (positional) |
| 12.31 | Cynefin | `cynefin-beta` | `cynefin` | Beta (11.16+) | DataChart (fixed regions) |
| 12.32 | TreeView | `treeView-beta` | `treeView` | Beta (11.14+) | Hierarchy |
| 12.33 | Agentflow | `agentflow` (`agentflow-beta` before 12.3) | `agentflow` | Stable (12.0+) | FreeGraph |

---

## 12.1 Flowchart

**Identity:** header `flowchart <dir>` (canonical) or `graph <dir>` (keep whichever the file uses). Directions `TB`, `TD`, `BT`, `RL`, `LR` (default `TB`). Docs: `/syntax/flowchart.html`. v12 defaults: theme `redux-color`, look `neo`, layout `elk`.

**Syntax:**

- **Nodes:** `id`, `id[Text]`, plus the classic shapes: `(round)`, `([stadium])`, `[[subroutine]]`, `[(cylinder)]`, `((circle))`, `>asymmetric]`, `{rhombus}`, `{{hexagon}}`, `[/parallelogram/]`, `[\parallelogram alt\]`, `[/trapezoid\]`, `[\trapezoid alt/]`, `(((double circle)))`.
- **Expanded shapes (v11.3+):** `id@{ shape: <name>, label: "…" }` with the shape names and aliases in Appendix A (53 entries as of v12.3).
- **Special shapes:** icon `id@{ icon: "fa:user", form: square|circle|rounded, label: "…", pos: t|b, h: 48 }`; image `id@{ img: "url", label, pos, w, h, constraint: on|off }`.
- **Labels:** plain, `"quoted"`, markdown strings ``"`**md**`"``, entity codes, `fa:fa-icon` inline icons, `$$math$$`.
- **Edges:** see Appendix B.1 — `-->`, `---`, `-.->`, `-.-`, `==>`, `===`, `~~~` (invisible), `--o`, `--x`, `<-->`, `o--o`, `x--x`; labels `A-- text -->B` or `A-->|text|B`; extra dashes/dots/equals for minimum length; chaining `A --> B --> C`; fan `A & B --> C & D`.
- **Edge ids and metadata:** `A e1@--> B`, then `e1@{ animate: true }`, `e1@{ animation: fast|slow }`, `e1@{ curve: linear|basis|… }`, `e1@{ step: 3 }` (v12.3, ordered flow animation).
- **Subgraphs:** `subgraph id [Title] … end`, nested; `direction TB|…` inside; edges to/from subgraph ids; `id@{ view: collapsed }` (v11.17).
- **Interaction:** `click id callback "tooltip"`, `click id call callback()`, `click id "https://…" "tooltip" _blank`, `click id href "…" _self|_blank|_parent|_top`.
- **Styling:** `classDef`, `class`, `:::`, `style`, `linkStyle <n|n,n|default> <css>` (also `interpolate <curve>`), `classDef default`.
- **Comments:** `%%` on its own line. Statements may end with `;` (optional).

**Model:** `Flowchart { direction, nodes: IndexMap<Id, Node>, edges: Vec<Edge>, subgraphs: Tree<Subgraph>, class_defs, class_assignments, styles, link_styles, clicks, passthrough }`. `Node { id, label: Label, shape: ShapeRef, meta: Map, classes }`. `Edge { id: Option, from: EndRef, to: EndRef, line: Solid|Dotted|Thick|Invisible, start_marker, end_marker: None|Arrow|Circle|Cross, label, min_len, meta }`.

**Palette:**

- *Basic:* Process `[ ]`, Event/rounded `( )`, Terminal/stadium `([ ])`, Decision `{ }`, Database `[( )]`, Subprocess `[[ ]]`, Circle `(( ))`, Hexagon `{{ }}`, Input/Output `[/ /]`, Output/Input `[\ \]`, Priority (trapezoid) `[/ \]`, Manual operation `[\ /]`, Double circle, Asymmetric `> ]`, Text block.
- *Extended (Mermaid 11.3+):* all Appendix A shapes not above (Document, Multi-document, Delay, Display, Manual input, Card, Paper tape, Stored data, Internal storage, Disk storage, Direct access storage, Data store, Lined process, Tagged process, Divided process, Multi-process, Fork/Join, Junction, Collate, Extract, Manual file, Loop limit, Summary, Small start, Framed stop, Com link, Comment left/right/both, Bang, Cloud, Browser, Bucket, Console, Folder, Person, Tagged document, Lined document, Odd).
- *Special:* Icon, Image.
- *Containers:* Subgraph.
- *Edges:* Arrow, Open line, Dotted arrow, Dotted line, Thick arrow, Thick line, Invisible, Circle end, Cross end, Bidirectional arrow/circle/cross.

**Canvas behaviour:** FreeGraph (§8.4–8.7). Changing shape keeps the label and uses classic syntax when the shape has one, otherwise `@{ shape: … }` (Preference: "Prefer classic shape syntax", default on). Double-click empty canvas creates a Process node. Edge animation and `step` are previewed on the canvas (dot travelling along the edge), respecting Reduce Motion.

**Inspector (element):** id, label (with markdown toggle), shape (visual picker of all shapes), icon/image fields when relevant, classes, style, click (type: none/URL/callback, URL, tooltip, target). Edge: line style, start/end markers, label, length (1–5), id, animate/animation, curve, step. Subgraph: id, title, direction, collapsed.

**Config keys (`flowchart`):** `curve` (basis, bumpX, bumpY, cardinal, catmullRom, linear, monotoneX, monotoneY, natural, step, stepAfter, stepBefore, rounded), `nodeSpacing` (50), `rankSpacing` (50), `padding`, `diagramPadding` (8), `useMaxWidth` (true), `titleTopMargin` (25), `subGraphTitleMargin`, `wrappingWidth`, `arrowMarkerAbsolute`, `inheritDir`, `stepDuration` (1 s), `stepNumbers` (false); plus root `htmlLabels`, `markdownAutoWrap`, `layout`.

**Validation:** warn when a node id or label is lowercase `end` (suggest `End`); warn when an id after `---`/`-->` starts with `o` or `x` immediately after the operator (would become a circle/cross edge — the serializer MUST insert a space); unknown shape names are errors; `linkStyle` indexes beyond the edge count are warnings; images with remote URLs are shown as placeholders unless Preferences allow loading remote images (§15.4).

**Example output:**

```mermaid
---
title: Order handling
---
flowchart LR
    start([Start]) --> check{"In stock?"}
    check -->|Yes| ship[Ship order]
    check -->|No| wait@{ shape: delay, label: "Back-order" }
    subgraph wh [Warehouse]
        ship --> done(((Done)))
    end
    classDef warn fill:#fff2cc,stroke:#d6a500
    class wait warn
```

---

## 12.2 Grid Layout

> **Status in Mermaid 12.3.0:** the pinned release accepts the grid syntax but registers no `grid` layout, so it lays the diagram out with dagre (the grid renderer comes after 12.3.0). The oracle can confirm only that the syntax is accepted, not where cells are placed; the Grid Layout corpus is hand-written.

Grid Layout is a **layout mode** in Mermaid (`config.layout: grid`, v12.3+), not a separate header keyword. The app offers it as its own diagram type because it is listed on the Mermaid site and needs a different canvas: elements snap to **rows and columns**, and those placements are written to Mermaid, so the canvas arrangement is preserved by every Mermaid renderer.

**Identity:** frontmatter `config.layout: grid` + one of the supported base types: flowchart (default), agentflow, state, class, ER, requirement, use case, mindmap. Docs: `/syntax/grid-layout.html`.

**Creating:** the gallery card asks for the **base type** (popup, default Flowchart). The palette and element syntax are those of the base type.

**Placement syntax:**

- **Inline** (flowchart and agentflow only, nodes and expanded subgraphs): `A@{ row: 1, column: 2, horizontalAlign: right, verticalAlign: bottom }`.
- **Placement map** (all supported types):
  ```yaml
  config:
    layout: grid
    grid:
      placements:
        A: { row: 1, column: 1 }
        service:              # repeated authored id → array in source order
          - { row: 1, column: 1 }
          - { row: 1, column: 2 }
  ```
- Inline metadata wins over the map for the same property. Map keys beginning with `__` are stripped by Mermaid — for such ids use inline placement or refuse with a diagnostic.
- Coordinates are **safe integers**, may be 0 or negative, are **local to the direct parent group**, and are sparse but collapsed (rows 1 and 100 render as adjacent tracks). Strings, fractions, `null` are invalid (`GRID_INVALID_COORDINATE`).
- Omitted coordinates are auto-placed: explicit cells first; row-only → first free column; column-only → first free row; neither → row-major scan with `grid.columns` (or `ceil(sqrt(n))`). Siblings in the same explicit cell stack vertically in declaration order; their `verticalAlign` must agree (`GRID_CELL_ALIGNMENT_CONFLICT`).
- Diagram direction does not rotate the grid. No row/column spanning, no manual edge waypoints. If no route exists, Mermaid reports `GRID_ROUTE_NOT_FOUND`.

**Canvas behaviour:**

- The canvas shows **track guides** (light lines) for occupied rows and columns plus one empty track on each side; an empty "+" track appears while dragging so a new row/column can be created.
- Dragging an element snaps to a cell; dropping writes its `row`/`column` (inline for flowchart/agentflow when Preference "Inline placements" is on, otherwise in `grid.placements`). Dropping on an occupied cell stacks the element (shows a stacking indicator).
- Nested subgraphs show their own local grid.
- Row/column numbers are renumbered compactly (1…n) on "Normalise grid" (Arrange menu), as Mermaid collapses them anyway.
- Edges are routed orthogonally like Mermaid's grid router (avoid nodes, rounded corners using `edgeCornerRadius`, line hops at crossings per `lineHops`).

**Inspector:** element: row, column, horizontal align, vertical align. Diagram: base type (changing it converts where possible), `grid` config.

**Config keys (`grid`):** `placements` ({}), `columns` (0 = auto), `rowGap` (50), `columnGap` (50), `cellGap` (20), `containerPadding` (20), `titleGap` (8), `horizontalAlign` (center: left|center|right), `verticalAlign` (center: top|center|bottom), `curve` (rounded; any flowchart curve), `edgeCornerRadius` (5), `lineHops` (`arc` | `gap` | `false`).

**Example output:**

```mermaid
---
config:
  layout: grid
  grid:
    columnGap: 40
---
flowchart TB
    A["Alpha"]@{ row: 1, column: 1 } --> B["Beta"]@{ row: 1, column: 2 }
    B --> C["Gamma"]@{ row: 2, column: 2, horizontalAlign: right }
```

---

## 12.3 Swimlanes (beta)

**Identity:** `swimlane-beta [TB|TD|BT|LR|RL]` (default TB). Config key `swimlane`. v11.16+. Defaults: theme `redux-color`, look `neo`, layout `swimlane`. Docs: `/syntax/swimlanes.html`.

**Syntax:** top-level `subgraph <id> [<Label>] … end` blocks are **lanes**. Nodes and edges use flowchart syntax (shapes, labels, `-->`, `---`, `-->|label|`, `-.->`, `==>`, chaining, `classDef`/`class`/`style`). A node belongs to the first lane that lists it; a later lane emptied only because of that is removed by Mermaid (warning). A subgraph nested inside a lane is drawn as a plain box. `accTitle`/`accDescr` supported.

**Palette:** Lane; flowchart *Basic* shapes (Task `[ ]`, Step `( )`, Start/End `([ ])`, Decision `{ }`, Connector `(( ))`) plus "More shapes…" (full flowchart catalogue); edges as flowchart.

**Canvas behaviour:** lanes are full-width (LR/RL) or full-height (TB/BT) bands drawn with headers. Dragging a node to another lane moves its statement into that lane's block. Dragging a lane header reorders lanes (moves the block). New lanes get ids `lane1…` and label "Lane". Cross-lane edges are highlighted as hand-offs; the inspector suggests a label ("Label cross-lane handoffs").

**Inspector:** lane id, label, order; node/edge as flowchart.

**Validation:** warn on a node listed in two lanes; warn on nested subgraphs ("drawn as plain box, not a lane").

**Example output:**

```mermaid
swimlane-beta LR
    subgraph customer [Customer]
        request[Request service]
    end
    subgraph support [Support]
        triage{Known issue?}
        answer[Send answer]
    end
    request --> triage
    triage -->|Yes| answer
```

---

## 12.4 Sequence diagram

**Identity:** `sequenceDiagram`. Config key `sequence`. Defaults v12: theme `redux-color`, look `neo`. Docs: `/syntax/sequenceDiagram.html`.

**Syntax:**

- **Participants:** `participant A`, `actor A`, `participant A as Alice`, typed participants `participant A@{ "type": "boundary" | "control" | "entity" | "database" | "collections" | "queue" }`, inline alias `@{ "type": "…", "alias": "…" }`, combined with `as`. Creation/destruction: `create participant B`, `create actor B`, `destroy B` (before the message that creates/destroys).
- **Boxes:** `box [color] [Label] … end` grouping participants (`box Aqua Group`, `box rgb(…) …`, `box transparent …`).
- **Messages:** `A->>B: text`. Arrow table in Appendix B.2: `->`, `-->`, `->>`, `-->>`, `<<->>`, `<<-->>`, `-x`, `--x`, `-)`, `--)`, half-arrows `-|\`, `-|/`, `/|-`, `\|-` and stick arrows with doubled characters `-\\`, `-//`, `//-`, `\\-` (v11.12.3+), central connections `A->>()B`, `A()->>B`, `A()->>()B` (v11.12.3+; `()` together with `+`/`-` is rejected). Activation shorthand `+`/`-` after the arrow.
- **Activations:** `activate A`, `deactivate A`, stacked.
- **Notes:** `Note right of A: text`, `Note left of A: …`, `Note over A,B: …`.
- **Fragments:** `loop text … end`, `alt text … else text … end`, `opt text … end`, `par text … and text … end`, `critical text … option text … end`, `break text … end`, `rect <color> … end` (background highlight). Fragments nest.
- **Numbering:** `autonumber`, `autonumber <start> <increment>` (at most two decimals, v11.15+), `autonumber off`.
- **Links/menus:** `link A: Label @ https://…`, `links A: {"Label": "url", …}`.
- Line breaks `<br>`; entity codes; `%%` comments; math `$$…$$`.
- `;` separates statements (write `#59;` for a literal one). `#` starts a comment in message, note and fragment text. A line that starts with a keyword is that statement.

**Model:** `Sequence { participants: Vec<Participant>, boxes, statements: Vec<Stmt> }` where `Stmt` = Message | Note | Activate | Deactivate | Create | Destroy | Fragment{kind, label, branches: Vec<(label, Vec<Stmt>)>} | Rect{color, body} | Autonumber | Link.

**Palette:** *Participants:* Participant, Actor, Boundary, Control, Entity, Database, Collections, Queue. *Messages:* Sync (`->>`), Reply (`-->>`), Async (`-)`), Open line (`->`), Dotted (`-->`), Lost/cross (`-x`), Bidirectional (`<<->>`), Half-arrows (sub-menu). *Fragments:* Loop, Alt/Else, Opt, Par/And, Critical/Option, Break, Highlight (rect). *Other:* Note, Activation, Box, Create/Destroy, Autonumber.

**Canvas behaviour (Structured):**

- Participants sit in a row at the top; lifelines run down. Time flows downward; every statement has a row.
- Drag a participant header horizontally to reorder participants (reorders declarations; if participants were implicit, explicit `participant` lines are inserted at the top to fix the order).
- **Create a message:** drag from one lifeline to another (or to itself for a self-message). The vertical drop position decides the insertion index between existing statements (an insertion line shows the target row). The message label editor opens.
- Drag an existing message up/down to reorder it; drag an end to another lifeline to change sender/receiver.
- Drop a fragment from the palette at a row and drag its bottom edge to enclose rows. Branches of `alt`/`par`/`critical` are added by dropping a branch inside the fragment. "Surround with" and moving a branch on its own are deferred (Appendix G.1).
- Activations are drawn as bars; toggling "Activate receiver" on a message writes `+`/`-`.
- Notes: drop on a lifeline (right of / left of by drop side) or across two lifelines (`over A,B`).
- Geometry is entirely computed (no free positions) — the layout sidecar stores nothing except camera.

**Inspector:** participant (id, alias/label, type, box, links, created/destroyed), message (from, to, arrow type, text, activation +/−, central-connection ends), note (position, participants, text), fragment (kind, labels per branch), diagram (autonumber start/increment, mirror actors…).

**Config keys (`sequence`):** `mirrorActors`, `showSequenceNumbers`, `actorMargin`, `width`, `height`, `boxMargin`, `boxTextMargin`, `noteMargin`, `messageMargin`, `messageAlign` (left|center|right), `rightAngles`, `wrap`, `wrapPadding`, `hideUnusedParticipants`, `activationWidth`, `diagramMarginX`, `diagramMarginY`, `bottomMarginAdj`, `useMaxWidth`, `actorFontSize/Family/Weight`, `noteFontSize/Family/Weight`, `messageFontSize/Family/Weight`, `forceMenus`.

**Validation:** `end` closes the innermost fragment; unmatched → error; `else` only inside `alt`; `and` only in `par`; `option` only in `critical`; `activate` or `deactivate` of an unknown participant → error; `deactivate` of a non-active participant → warning `inactive-participant`; `destroy` must be immediately followed by a message to/from that participant; `create` must be followed by a message *to* the created participant; a `box` inside a fragment → error.

**Verified against `mmdc` 12.3.0:** `deactivate` of a non-active participant is a hard error in Mermaid (we warn so the canvas stays editable); `activate` or `deactivate` of an unknown participant crashes it; a `box` inside a fragment renders broken.

**Example output:**

```mermaid
sequenceDiagram
    autonumber
    actor U as User
    participant API@{ "type": "boundary" } as Public API
    participant DB@{ "type": "database" }
    U->>+API: POST /orders
    API->>DB: insert order
    alt stock ok
        DB-->>API: id
        API-->>-U: 201 Created
    else out of stock
        API--x U: 409 Conflict
    end
    Note over API,DB: Transaction boundary
```

---

## 12.5 Class diagram

**Identity:** `classDiagram` (also accept `classDiagram-v2`). Config key `class`. v12 defaults: `redux-color`, `neo`, `elk`. Docs: `/syntax/classDiagram.html`.

**Syntax:**

- **Classes:** `class Animal`, `class Animal["Display label"]`, generics `class Square~Shape~`, `List~int~`; members either `Animal : +int age` / `Animal : +isMammal() bool` or a block `class Animal { +String name; +eat(food) void }` (one member per line). Visibility `+` `-` `#` `~`; classifiers `$` (static) and `*` (abstract) at the end of a method or field.
- **Relations:** `<|--` inheritance, `*--` composition, `o--` aggregation, `-->` association, `--` solid link, `..>` dependency, `..|>` realization, `..` dashed link; reversed forms (`--|>`, `--*`, `--o`, …); two-way `<|--|>`, `*--*`, etc.; labels `A --> B : uses`; cardinality `A "1" --> "*" B` (values `1`, `0..1`, `1..*`, `*`, `n`, `0..n`, `1..n`); lollipop interfaces `bar ()-- foo`, `foo --() bar`.
- **Namespaces:** `namespace Name { … }`, labels `namespace Auth["Authentication Service"] { … }` (v11.15), nested by dot notation `namespace A.B.C` or by syntactic nesting (v11.15).
- **Annotations:** `<<Interface>> Shape` or inside the class block; common values `<<Interface>>`, `<<Abstract>>`, `<<Service>>`, `<<Enumeration>>`.
- **Notes:** `note "text"`, `note for ClassName "text"`.
- **Direction:** `direction TB|BT|LR|RL`.
- **Interaction:** `link A "url" "tooltip"`, `callback A "fn" "tooltip"`, `click A href "url"`, `click A call fn()`.
- **Styling:** `classDef`, `class A,B cls`, `A:::cls`, `style A fill:…`, `cssClass "A,B" cls`.

**Palette:** *Classifiers:* Class, Interface (class + `<<Interface>>`), Abstract class, Enumeration, Service. *Containers:* Namespace. *Annotations:* Note, Note for class. *Relations:* Inheritance, Composition, Aggregation, Association, Link, Dependency, Realization, Dashed link, Lollipop interface.

**Canvas behaviour:** class boxes with three compartments (name/annotation, attributes, methods). Click "+" in a compartment to add a member; members are edited inline as text (`+getName() String`) and parsed live; drag members to reorder or between compartments. Relation ends show cardinality labels that are edited by double-click. Dropping a class into a namespace re-parents it.

**Inspector:** class name (id), label, generic type, annotation, members table (visibility, name, type/params, return type, static, abstract), notes, link/callback, style/classes. Relation: kind (visual picker), direction, both cardinalities, label.

**Config keys (`class`):** `hierarchicalNamespaces` (true), `hideEmptyMembersBox`, `padding`, `diagramPadding`, `nodeSpacing`, `rankSpacing`, `titleTopMargin`, `arrowMarkerAbsolute`, `dividerMargin`, `textHeight`, `useMaxWidth`.

**Example output:**

```mermaid
classDiagram
    direction LR
    namespace Shop["Shop domain"] {
        class Order {
            +String id
            +addItem(Item item) void
            +total() Money
        }
        class Item
    }
    class Payable {
        <<Interface>>
        +pay() bool
    }
    Order "1" *-- "1..*" Item : contains
    Order ..|> Payable
```

---

## 12.6 State diagram

**Identity:** `stateDiagram-v2` (canonical; also accept `stateDiagram`). Config key `state`. v12 defaults: `redux-color`, `neo`, `elk`. Docs: `/syntax/stateDiagram.html`.

**Syntax:** states `Idle`, `state "Long description" as s2`, `s2 : description`; transitions `s1 --> s2`, `s1 --> s2 : label`; start/end `[*] --> s1`, `s1 --> [*]`; composite `state Moving { … }` (nested to any depth, with transitions between composites); `state c <<choice>>`, `state f <<fork>>`, `state j <<join>>`; notes `note right of s1 : text`, `note left of s1` … `end note`; concurrency `--` separating regions inside a composite; `direction LR` (diagram or inside composite); `classDef`, `class a,b cls`, `a:::cls` (not on start/end); `%%` comments; spaces in names via `state "A name" as id`.

**Palette:** State, Start `[*]`, End `[*]`, Composite state, Choice, Fork, Join, Note, Concurrency divider, Transition.

**Canvas behaviour:** FreeGraph. Start/end are filled/bullseye circles; each `[*]` used in a scope is a separate canvas element (Mermaid treats `[*]` per composite scope). Dropping a Concurrency divider into a composite splits it into regions (writes `--`). Drag a state into a composite → moves its declarations/transitions into the block when all of its transitions are internal; otherwise keep them at the outer level (Mermaid allows cross-scope transitions) and only move the declaration.

**Inspector:** id, description, kind (normal/choice/fork/join/composite), note (side, text), classes; transition label.

**Config keys (`state`):** `nodeSpacing`, `rankSpacing`, `padding`, `diagramPadding`, `titleTopMargin`, `dividerMargin`, `sizeUnit`, `textHeight`, `noteMargin`, `forkWidth`, `forkHeight`, `miniPadding`, `fontSizeFactor`, `fontSize`, `labelHeight`, `edgeLengthFactor`, `compositTitleSize`, `radius`, `useMaxWidth`.

**Example output:**

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Review : submit
    state Review {
        [*] --> Checking
        Checking --> Approved
        Checking --> Rejected
    }
    state decision <<choice>>
    Review --> decision
    decision --> Published : approved
    decision --> Draft : changes requested
    Published --> [*]
    note right of Draft : Authors edit here
```

---

## 12.7 Entity Relationship diagram

**Identity:** `erDiagram`. Config key `er`. v12 defaults: `redux-color`, `neo`, `elk`. Docs: `/syntax/entityRelationshipDiagram.html`.

**Syntax:**

- **Entities:** `CUSTOMER`, quoted/unicode names `"Customer Account"`, markdown names, aliases `p[Person]`, `a["Customer Account"]`.
- **Attributes:** block `CUSTOMER { string name PK "comment" }`. Type begins with a letter and may contain digits, `-`, `_`, `()`, `[]`; may end with `?` (optional type, v11.16). Name may start with `*`. Keys `PK`, `FK`, `UK`, combined `PK, FK`. Comment in double quotes.
- **Relationships:** `<first> <cardinality><line><cardinality> <second> : <label>`. Cardinality markers: `|o` / `o|` zero or one, `||` exactly one, `}o` / `o{` zero or more, `}|` / `|{` one or more. Line `--` identifying (solid), `..` non-identifying (dashed). Word aliases: `one or zero`, `zero or one`, `one or more`, `one or many`, `many(1)`, `1+`, `zero or more`, `zero or many`, `many(0)`, `0+`, `only one`, `1`; `to` (identifying), `optionally to` (non-identifying). Label is a word or `"quoted text"` (`""` for empty).
- **Layout:** `direction TB|BT|LR|RL`; subgraphs with their own `direction`.
- **Styling:** `style`, `classDef`, `class`, `:::`.

**Palette:** Entity, Entity with alias, Subgraph; Relations: one-to-one, one-to-many, zero-or-one-to-many, many-to-many, each identifying or non-identifying (toggle).

**Canvas behaviour:** entity boxes with an attribute table (type | name | keys | comment). Inline add/edit rows; drag rows to reorder. Relations render with crow's-foot markers; clicking a relation end cycles its cardinality; ⌥-click toggles identifying/non-identifying.

**Inspector:** entity id, alias, attributes grid, style; relation: left cardinality, right cardinality, identifying, label.

**Config keys (`er`):** `diagramPadding`, `layoutDirection`, `minEntityWidth`, `minEntityHeight`, `entityPadding`, `stroke`, `fill`, `fontSize`, `nodeSpacing`, `rankSpacing`, `useMaxWidth`.

**Serializer rule:** emit symbolic cardinalities (`||--o{`) by default; keep word aliases if the source used them.

**Example output:**

```mermaid
erDiagram
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ LINE_ITEM : contains
    CUSTOMER {
        string id PK
        string email UK
        string? nickname
    }
    ORDER {
        string id PK
        string customer_id FK "references CUSTOMER"
    }
```

---

## 12.8 User Journey

**Identity:** `journey`. Config key `journey`. Docs: `/syntax/userJourney.html`.

**Syntax:** `title <text>` (anywhere; the last one wins); `section <name>`; tasks `Task name: <score>: <actor>, <actor>`; `#` and `%%` comment lines. Tasks may come before the first section and may have no actors. A name that starts like a statement (`title x`, `section x`) cannot be a task.

**Palette:** Section, Task, Actor.

**Canvas behaviour (Structured):** sections are column groups across the top; tasks are columns in order; each task shows a face whose vertical position is the score (1 low … 5 high). **Drag a task** up/down to change its score (the face moves with the task; snaps to integers 1–5) and sideways to reorder it or move it into another section. Actors appear in a legend with colours; drag an actor chip onto a task to add it.

**Inspector:** task name, score, actors (token list); section name; title.

**Config keys (`journey`):** `diagramMarginX`, `diagramMarginY`, `leftMargin`, `width`, `height`, `boxMargin`, `boxTextMargin`, `noteMargin`, `messageMargin`, `messageAlign`, `bottomMarginAdj`, `rightAngles`, `taskFontSize`, `taskFontFamily`, `taskMargin`, `activationWidth`, `textPlacement`, `actorColours`, `sectionFills`, `sectionColours`, `useMaxWidth`.

**Validation:** the score is any JavaScript number (0, 7, 3.5, -2 and NaN are accepted by Mermaid); outside 1–5 or not an integer → warning, drawn off the scale. Text after a second colon is ignored (warning). `;` is rejected.

**Example output:**

```mermaid
journey
    title My working day
    section Go to work
        Make tea: 5: Me
        Do work: 1: Me, Cat
    section Go home
        Sit down: 5: Me
```

---

## 12.9 Gantt

**Identity:** `gantt`. Config key `gantt`. Docs: `/syntax/gantt.html`.

**Syntax:** `title`, `dateFormat <dayjs format>` (default `YYYY-MM-DD`), `axisFormat <d3 time format>`, `tickInterval <n><millisecond|second|minute|hour|day|week|month>`, `weekday <monday…sunday>`, `excludes weekends|<dates>|<weekday names>`, `todayMarker off|<css>`, `section <name>`; tasks `Task name :[tags,] [id,] <start>, <end|duration>` where tags are `done`, `active`, `crit`, `milestone`, `vert` (vertical marker), start is a date or `after id1 [id2 …]`, end is a date, a duration (`3d`, `24h`, `2w`, `5m`, …) or `until id`. Interaction `click id call fn(args)` / `click id href "url"`. `%%` comments. Accessibility statements.

**Palette:** Section, Task, Critical task, Milestone, Vertical marker, Dependency (after), Exclusion rule.

**Canvas behaviour (Structured):** a time axis (scale follows `axisFormat`/`tickInterval`, zoomable), sections as row groups, one row per task.

- Drag a bar horizontally → changes its start. If the task's start is `after X` (or it follows the previous task), the drag is refused with a reason in the status bar and the bar snaps back; change the start in the inspector.
- Drag a bar's right edge → changes duration (or end date if it had one), snapping to the tick unit; weekends/excluded days are shaded and skipped when `excludes` applies.
- Drag a bar vertically → reorder or move to another section.
- Drag from a bar's end handle to another bar → `after` dependency (arrow drawn).
- Milestones are diamonds; vertical markers span the whole chart.
- Dates are computed with the same semantics as Mermaid (excludes, `after` with several ids = latest end, `until`), in UTC (Mermaid uses the browser's zone).

**Inspector:** task name, id, tags (checkboxes), start (date picker | after…), end (date | duration | until…), click; diagram: dateFormat, axisFormat, tickInterval, weekday, excludes editor, todayMarker, displayMode.

**Config keys (`gantt`):** `titleTopMargin`, `barHeight`, `barGap`, `topPadding`, `rightPadding`, `leftPadding`, `gridLineStartPadding`, `fontSize`, `sectionFontSize`, `numberSectionStyles`, `axisFormat`, `tickInterval`, `topAxis`, `displayMode` (`compact`), `weekday`, `useMaxWidth`.

**Validation:** dates must match `dateFormat`; a circular `after` chain → error; an unknown `after`/`until` id → warning; a duplicate task id → warning; a duration that does not parse → warning.

**Verified against `mmdc` 12.3.0:**

- The `topAxis` statement fails in 12.3.0 ("yy.TopAxis is not a function"); the `topAxis` config key works.
- An unknown `after`/`until` id makes the task start today. A circular `after` renders `NaN` positions. Duplicate ids are accepted. A bad duration renders a zero-length bar.
- `tickInterval 1decade` is ignored. An uppercase `GANTT` header is not detected as Gantt.
- Duration units are `ms s m h d w M y`.

**Example output:**

```mermaid
gantt
    title Release plan
    dateFormat YYYY-MM-DD
    excludes weekends
    section Build
        Design      :done, des, 2026-01-05, 5d
        Implement   :active, imp, after des, 10d
    section Ship
        QA          :crit, qa, after imp, 4d
        Release     :milestone, rel, after qa, 0d
        Code freeze :vert, frz, 2026-01-23, 1d
```

---

## 12.10 Pie chart

**Identity:** `pie [showData] [title <text>]` (title may also be on its own line). Config key `pie`. Docs: `/syntax/pie.html`.

**Syntax:** slices `"Label" : <positive number, ≤ 2 decimals>`, drawn clockwise in order. Values must be > 0.

**Palette:** Slice. (DataChart: the inspector data grid is the main editor.)

**Canvas behaviour:** drag the boundary between two adjacent slices to move value from one to the other (total stays the same; values rounded to 2 decimals). Drag a slice outward to "highlight" it (sets `highlightSlice`). Reorder slices by dragging legend entries. Double-click a slice to edit the label; the value field appears next to it.

**Inspector:** data grid (label, value, % computed); showData toggle; title; config.

**Config keys (`pie`):** `textPosition` (0.75; 0–1), `donutHole` (0; 0–0.9, v11.16), `legendPosition` (`right`; top|bottom|left|right|center, v11.16), `highlightSlice` (label or `hover`, v11.16), `useMaxWidth`. Theme variables `pie1`…`pie12`, `pieTitleTextSize`, `pieTitleTextColor`, `pieSectionTextSize`, `pieSectionTextColor`, `pieLegendTextSize`, `pieLegendTextColor`, `pieStrokeColor`, `pieStrokeWidth`, `pieOuterStrokeWidth`, `pieOuterStrokeColor`, `pieOpacity`.

**Example output:**

```mermaid
---
config:
  pie:
    donutHole: 0.4
---
pie showData
    title Pets adopted by volunteers
    "Dogs" : 386
    "Cats" : 85
    "Rats" : 15
```

---

## 12.11 Quadrant chart

**Identity:** `quadrantChart`. Config key `quadrantChart`. Docs: `/syntax/quadrantChart.html`.

**Syntax:** `title <text>`; `x-axis <left text> [--> <right text>]`; `y-axis <bottom text> [--> <top text>]`; `quadrant-1 <text>` (top-right), `quadrant-2` (top-left), `quadrant-3` (bottom-left), `quadrant-4` (bottom-right); points `Name: [x, y]` with 0 ≤ x, y ≤ 1; point styling `Name: [x, y] radius: 12, color: #ff3300, stroke-color: #10f0f0, stroke-width: 5px`; classes `Name:::cls: [x, y]` with `classDef cls color: #109060, radius: 10, stroke-color: …, stroke-width: …`. Precedence: direct > class > theme.

**Palette:** Point.

**Canvas behaviour:** a square plot area. Drop a point anywhere inside → `Point N: [x, y]` from the drop position (rounded to 2 decimals). Drag points to move them (values update live; clamped to 0–1). Double-click axis/quadrant labels to edit. Point size/colour by inspector or by resizing the point circle (writes `radius`).

**Inspector:** point name, x, y, radius, colour, stroke colour, stroke width, class; diagram: title, axis texts, quadrant texts.

**Config keys (`quadrantChart`):** `chartWidth` (500), `chartHeight` (500), `titlePadding`, `titleFontSize`, `quadrantPadding`, `quadrantTextTopPadding`, `quadrantLabelFontSize`, `quadrantInternalBorderStrokeWidth`, `quadrantExternalBorderStrokeWidth`, `xAxisLabelPadding`, `xAxisLabelFontSize`, `xAxisPosition` (top|bottom), `yAxisLabelPadding`, `yAxisLabelFontSize`, `yAxisPosition` (left|right), `pointTextPadding`, `pointLabelFontSize`, `pointRadius`. Theme variables `quadrant1Fill`…`quadrant4Fill`, `quadrant1TextFill`…`quadrant4TextFill`, `quadrantPointFill`, `quadrantPointTextFill`, `quadrantXAxisTextFill`, `quadrantYAxisTextFill`, `quadrantInternalBorderStrokeFill`, `quadrantExternalBorderStrokeFill`, `quadrantTitleFill`.

**Example output:**

```mermaid
quadrantChart
    title Reach and engagement of campaigns
    x-axis Low Reach --> High Reach
    y-axis Low Engagement --> High Engagement
    quadrant-1 We should expand
    quadrant-2 Need to promote
    quadrant-3 Re-evaluate
    quadrant-4 May be improved
    Campaign A: [0.3, 0.6]
    Campaign B:::hot: [0.78, 0.34] radius: 10
    classDef hot color: #ff3300
```

---

## 12.12 Requirement diagram

> **Values:** the official docs write `risk` and `verifymethod` values in lowercase (`risk: high`, `verifymethod: test`). Alpana parses them case-insensitively, keeps the source spelling, and writes lowercase for new values.

**Identity:** `requirementDiagram`. Config key `requirement`. v12 defaults: `redux-color`, `neo`, `elk`. Docs: `/syntax/requirementDiagram.html`.

**Syntax:**

```
<type> <name> {
    id: <user id>
    text: <text>
    risk: <Low|Medium|High>
    verifymethod: <Analysis|Inspection|Test|Demonstration>
}
element <name> {
    type: <user type>
    docref: <user ref>
}
<source> - <relationship> -> <destination>
<destination> <- <relationship> - <source>
```

Requirement types: `requirement`, `functionalRequirement`, `interfaceRequirement`, `performanceRequirement`, `physicalRequirement`, `designConstraint`. Relationship types: `contains`, `copies`, `derives`, `satisfies`, `verifies`, `refines`, `traces`. Also `direction TB|BT|LR|RL`, `style`, `classDef`, `class`, `:::`. Names/texts may be quoted; markdown strings allowed in text.

**Palette:** Requirement, Functional, Interface, Performance, Physical, Design constraint, Element; relations: contains, copies, derives, satisfies, verifies, refines, traces.

**Canvas behaviour:** FreeGraph. Requirement boxes show «type», name, id, text, risk, verify method; risk shown as a coloured badge. Changing a requirement's type in the inspector rewrites the block keyword only.

**Inspector:** type, name, id, text, risk, verify method; element: name, type, docref; relation: type, direction.

**Example output:**

```mermaid
requirementDiagram
    direction LR
    functionalRequirement checkout {
        id: 1
        text: "Customers can complete an order"
        risk: high
        verifymethod: test
    }
    element storefront {
        type: service
        docref: "checkout"
    }
    storefront - satisfies -> checkout
```

---

## 12.13 Use Case diagram (beta)

**Identity:** `usecase-beta`. Config key `usecase`. v12.0+. Defaults: `redux-color`, `neo`, `elk`. Docs: `/syntax/usecase.html`. **One statement per physical line** (no `;` separators).

**Syntax:**

- `direction TD|TB|BT|LR|RL`.
- **Actors:** `actor Customer`, `actor Admin("Main administrator")`; variants `@{ type: hollow }`, `@{ type: awesome }`, `@{ icon: "fa:user" }`; `@{ business: true }` (normal/hollow actors and ellipse use cases only). Actor metadata keys are limited to `type`, `icon`, `business` — anything else is an error.
- **Use cases:** `Login("Sign in")` (ellipse), `Report[Generate report]` (rectangle), `"Reset password"` (id derived by replacing non-word chars with `_`). Undeclared relationship endpoints become ellipse use cases; actors are never inferred.
- Identifiers match `[A-Za-z0-9_]+` and share one namespace (actors, use cases, boundaries, JSON nodes, edge ids).
- **Stereotype:** `<<Core>>` after metadata, before `:::class`.
- **System boundaries:** `systemBoundary <id>["Title"]@{ type: rect|package }:::cls … end`; one level deep; only actor/use case declarations inside; an element belongs to at most one boundary.
- **Relationships:** associations `-->`, `<--`, `--`, `--o`, `o--`, `--x`, `x--`; labelled `A -- "label" --> B`; include `A ..> : include B`; extend `A ..> : extend B`; generalization `A --|> B`. Extra dashes on point/markerless associations increase minimum length. Edge ids `A e1@--> B`, then `e1@{ animate: true | animation: fast|slow }`.
- **Notes:** `note for <target> "text"` (actor or use case only).
- **JSON tables:** `json Payload@{ …strict JSON object… }:::cls` at top level; only plain associations may connect to them.
- **Labels:** unquoted (single line, no reserved delimiters), plain strings, markdown strings; entity codes for reserved characters; backslash escapes are **not** processed.
- **Styling:** `classDef`, `class`, `style`, `:::`; commas in values escaped `\,`; semicolons rejected.
- **Accessibility:** `accTitle:`, `accDescr:` or `accDescr { … }`.

**Palette:** Actor, Hollow actor, Awesome actor, Icon actor, Business actor; Use case (ellipse), Use case (rectangle), Business use case; System boundary (rect), Package boundary; Note; JSON table; relations: Association, Directed association, Circle end, Cross end, Include, Extend, Generalization.

**Canvas behaviour:** FreeGraph. Connection rules enforced on drop: include/extend only between use cases; generalization only actor→actor or use case→use case; nothing but plain associations to JSON tables; notes only to actors/use cases. Boundaries accept only actors and use cases (dropping anything else shows a "not allowed" cursor).

**Inspector:** actor (id, label, variant, icon, business, stereotype, classes), use case (id, label, shape, business, stereotype), boundary (id, title, type), relation (kind, label, length, id, animation), JSON table (JSON editor with validation).

**Config keys (`usecase`):** `actorFontSize` (14), `actorFontFamily`, `actorFontWeight`, `usecaseFontSize` (12), `usecaseFontFamily`, `usecaseFontWeight`, `nodeSpacing` (50), `rankSpacing` (50), `diagramPadding` (20), `colorScheme` (`role` | `rotate`), `useMaxWidth`. Theme variables `usecaseActorBkg`, `usecaseActorBorder`, `usecaseBkg`, `usecaseBorder`, `usecaseBoundaryBkg`, `usecaseBoundaryBorder`, `usecaseIncludeLine`, `usecaseExtendLine`.

**Example output:**

```mermaid
usecase-beta
direction LR
actor Customer
actor Staff("Order staff")@{ type: hollow }
systemBoundary ordering["Ordering System"]@{ type: package }
  Browse("Browse products")
  Checkout("Checkout") <<Core>>
  Payment("Process payment")
end
note for Checkout "Validates the cart before payment"
Customer --> Browse
Customer --> Checkout
Checkout ..> : include Payment
Staff --> Checkout
```

---

## 12.14 GitGraph

**Identity:** `gitGraph` optionally followed by an orientation `LR:` (default), `TB:` or `BT:` (v11+). The colon is required: `gitGraph LR:`. `gitGraph:` alone is also valid. Config key `gitGraph`. Docs: `/syntax/gitgraph.html`.

**Syntax:** `commit [id: "…"] [msg: "…"] [type: NORMAL|REVERSE|HIGHLIGHT] [tag: "…"]` (`msg` is accepted only on `commit`); `branch <name> [order: <n>]`; `checkout <name>` (`switch <name>` is identical); `merge <name> [id: "…"] [tag: "…"] [type: …]`; `cherry-pick id: "<commit id>" [parent: "<parent id>"] [tag: "…"]` (`parent` is required when cherry-picking a merge commit). Attribute keys take no space before the colon (`order: 2`, not `order : 2`); `type` words are upper case; strings use single or double quotes without escapes and a bare id is a syntax error. A branch name may be bare when it starts with a letter or `_`, continues with letters, digits and `_ - . /`, ends with a letter, digit, `_` or `-`, and is not a keyword; otherwise quote it.

**Palette:** Commit, Highlight commit, Reverse commit, Tag, Branch, Checkout, Merge, Cherry-pick.

**Canvas behaviour (Structured):** branches are horizontal lanes (vertical for TB/BT), commits are dots in chronological order (or parallel columns when `parallelCommits: true`).

- Drop a Commit onto a lane → inserts `checkout <branch>` (if needed) and `commit` at the right point of the history; drop a Branch onto a lane to fork there.
- Drag from a commit onto a lane → `merge` or `cherry-pick`, as the connector chosen in the palette says (Merge is the default). The ⌥-drag gesture is not used, because ⌥-drag duplicates elsewhere.
- Drag-to-empty-space to create a branch is deferred (use the Branch palette item).
- Drag commits along the history to reorder (only when this keeps a valid history; otherwise the drop is refused with a reason).
- The model is a statement list; the canvas replays it like Mermaid does (current branch pointer, commit ordering) to place dots, so invalid sequences (merging a branch into itself, checkout of an unknown branch, duplicate commit ids) are caught and shown as diagnostics.

**Inspector:** commit (id, message, type, tag), branch (name, order), merge (source branch, id, tag, type), cherry-pick (commit, parent); a `connector` property on a commit-to-lane connection switches it between `merge` and `cherry-pick`; diagram: orientation, main branch name, config.

**Verified against `mmdc` 12.3.0:** the grammar facts above; Mermaid does not draw `msg`; mmdc draws a syntax-error SVG with exit 0 for malformed input (Appendix G.2).

**Config keys (`gitGraph`):** `showBranches` (true), `showCommitLabel` (true), `mainBranchName` (`main`), `mainBranchOrder` (0), `rotateCommitLabel` (true), `parallelCommits` (false), `titleTopMargin`, `diagramPadding`, `useMaxWidth`. Theme variables `git0`…`git7`, `gitBranchLabel0`…`gitBranchLabel7`, `gitInv0`…`gitInv7`, `commitLabelColor`, `commitLabelBackground`, `commitLabelFontSize`, `tagLabelColor`, `tagLabelBackground`, `tagLabelBorder`, `tagLabelFontSize`.

**Example output:**

```mermaid
gitGraph
    commit id: "init"
    branch develop
    checkout develop
    commit id: "feature-a"
    commit id: "feature-b" type: HIGHLIGHT
    checkout main
    merge develop tag: "v1.0"
    commit
```

---

## 12.15 C4 diagram

**Identity:** one of `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment` (the gallery card asks which; the inspector can switch between them). Config key `c4`. Marked experimental by Mermaid (PlantUML-C4-compatible syntax). Docs: `/syntax/c4.html`.

**Syntax (macro calls, parameters positional or `$name=` keyword):**

- `title <text>`.
- **People/systems:** `Person(alias, label, ?descr, ?sprite, ?tags, ?link)`, `Person_Ext`, `System`, `SystemDb`, `SystemQueue`, `System_Ext`, `SystemDb_Ext`, `SystemQueue_Ext`.
- **Containers:** `Container(alias, label, ?techn, ?descr, …)`, `ContainerDb`, `ContainerQueue`, `Container_Ext`, `ContainerDb_Ext`, `ContainerQueue_Ext`.
- **Components:** `Component`, `ComponentDb`, `ComponentQueue`, `Component_Ext`, `ComponentDb_Ext`, `ComponentQueue_Ext`.
- **Boundaries (blocks with `{ … }`):** `Boundary(alias, label, ?type)`, `Enterprise_Boundary`, `System_Boundary`, `Container_Boundary`.
- **Deployment:** `Deployment_Node(alias, label, ?type, ?descr, …) { … }`, `Node`, `Node_L`, `Node_R`.
- **Relationships:** `Rel(from, to, label, ?techn, ?descr)`, `BiRel`, `Rel_U`/`Rel_Up`, `Rel_D`/`Rel_Down`, `Rel_L`/`Rel_Left`, `Rel_R`/`Rel_Right`, `Rel_Back`, `RelIndex(index, from, to, label)` (dynamic).
- **Styling/layout:** `UpdateElementStyle(alias, $bgColor, $fontColor, $borderColor, $shadowing, $shape, $sprite, $techn, $legendText, $legendSprite)`, `UpdateRelStyle(from, to, $textColor, $lineColor, $offsetX, $offsetY)`, `UpdateLayoutConfig($c4ShapeInRow, $c4BoundaryInRow)`.

**Important layout note:** Mermaid places C4 elements **in statement order** in rows (`c4ShapeInRow`, default 4; `c4BoundaryInRow`, default 2), not by a graph layout. The canvas lets users place elements freely, and offers **Arrange > Order statements by canvas position** (row-major reading order, per boundary) so that Mermaid's output is as close as possible to the canvas. The preference "Keep C4 statement order in sync with canvas" (default off) does this automatically on every move.

**Palette:** Person, External person, System, System DB, System queue, External system (and DB/queue), Container (+ DB/queue/external), Component (+ DB/queue/external), Enterprise boundary, System boundary, Container boundary, Generic boundary, Deployment node, Node (L/R); relations Rel, BiRel, Rel Up/Down/Left/Right, Rel Back, RelIndex (dynamic only). The palette only shows elements valid for the chosen C4 level.

**Inspector:** alias, label, description, technology, sprite, tags, link; element style overrides (writes `UpdateElementStyle`); relation: label, technology, description, direction variant, style overrides (writes `UpdateRelStyle`); diagram: C4 level, title, shapes per row, boundaries per row.

**Config keys (`c4`):** `diagramMarginX`, `diagramMarginY`, `c4ShapeMargin`, `c4ShapePadding`, `width`, `height`, `boxMargin`, `c4ShapeInRow`, `c4BoundaryInRow`, font settings per element type (`personFont`, `systemFont`, `containerFont`, `componentFont`, `boundaryFont`, `messageFont`, …), colour settings per element type, `wrap`, `wrapPadding`, `nextLinePaddingX`, `useMaxWidth`.

**Example output:**

```mermaid
C4Context
    title System Context for Online Shop
    Person(customer, "Customer", "Buys products")
    Enterprise_Boundary(b0, "Shop Inc.") {
        System(shop, "Online Shop", "Lets customers order")
        SystemDb(db, "Orders DB")
    }
    System_Ext(pay, "Payment Provider")
    Rel(customer, shop, "Uses", "HTTPS")
    Rel(shop, db, "Reads/Writes")
    Rel(shop, pay, "Charges cards")
    UpdateRelStyle(shop, pay, $lineColor="red")
```

---

## 12.16 Mindmap

**Identity:** `mindmap`. Config key `mindmap`. Default layout `cose-bilkent` (radial); `tidy-tree` (separate package in Mermaid) and `grid` also possible. Docs: `/syntax/mindmap.html`.

**Syntax:** hierarchy by **indentation** (relative to previous lines; unclear indentation resolves to the nearest less-indented ancestor). Node shapes: `id[square]`, `id(rounded)`, `id((circle))`, `id))bang((`, `id)cloud(`, `id{{hexagon}}`, plain text = default shape. Icons on the next line `::icon(fa fa-book)`; classes `:::urgent large`; markdown strings ``id["`**bold**`"]``; `<br/>` breaks.

**Palette:** Nodes (shapes), then Edges (**Branch**); Root, Child topic, Sibling topic, shapes (Square, Rounded, Circle, Bang, Cloud, Hexagon, Default), Icon, Class.

**Canvas behaviour (Hierarchy):** Whimsical-style mind map editing.

- Select a node: **Tab** adds a child, **Return** adds a sibling, **⇧Tab** promotes (outdent), ⌫ deletes the node and asks about children (default: delete subtree).
- Drag a node onto another node → re-parent; between siblings → reorder (an insertion indicator shows the target).
- **Branch connector (CR-008):** the palette's Edges section has **Branch**. Armed, drag from a parent to another node to re-parent it under the parent, or to blank canvas to pick a shape and add it as a child. Only indentation changes; a cycle is refused with a message.
- Collapse/expand branches with the disclosure dot (canvas-only).
- Layout: radial by default (matches cose-bilkent's look), tidy tree or left/right "logical" layout as canvas options; positions computed, but the user MAY drag a node to offset it (canvas-only offset, kept in the sidecar).
- Serializer writes 2-space indentation per level (keeps the source indentation unit if the file had one).

**Inspector:** id, label, shape, icon class, classes; diagram: layout, `colorBy` (branch|depth, v12.2).

**Config keys (`mindmap`):** `padding`, `maxNodeWidth`, `colorBy` (`branch` | `depth`), `useMaxWidth`; root `layout`.

**Example output:**

```mermaid
mindmap
  root((Release))
    Plan
      Scope
      ::icon(fa fa-book)
    Build[Build]
      Test
    Deploy)Ship it(
```

---

## 12.17 Timeline

**Identity:** `timeline [LR|TD]` (direction v11.14+; LR default). Config key `timeline`. Docs: `/syntax/timeline.html`.

**Syntax:** `title <text>`; `section <name>` (groups following periods until the next section); `<time period> : <event> [: <event> …]`; continuation lines starting with `:` add more events to the previous period. Text is free-form (not only numbers); `<br>` forces line breaks (also in section names). Events split at `: ` (a colon followed by a space). A period cannot contain `#` or `:` and cannot start with `title`, `section`, `timeline` or `acc`; a section name cannot contain `:`. `timeline TB` is not a direction: Mermaid reads `TB` as a period on the header line, so only `LR` and `TD` are accepted.

**Palette:** Section, Time period, Event.

**Canvas behaviour (Structured):** periods are columns (LR) or rows (TD) in order; events are stacked cards under each period. Drag periods to reorder; drag events between periods or reorder them within a period; drag periods into another section. Double-click to edit. Section `i` uses `cScale[i % 12]`. `disableMulticolor` matters only when there are no sections (one colour per period otherwise). Mermaid does not draw periods that come before the first section when sections exist; Alpana keeps them, draws them dashed and warns.

**Inspector:** period text, events list, section name; diagram: title, direction, disable multicolor.

**Config keys (`timeline`):** `disableMulticolor`, `padding`, `useMaxWidth`, plus theme variables `cScale0`…`cScale11`, `cScaleLabel0`…`cScaleLabel11`.

**Example output:**

```mermaid
timeline
    title History of Social Media
    section 2000s
        2002 : LinkedIn
        2004 : Facebook : Google
             : Flickr
    section 2010s
        2010 : Instagram
```

---

## 12.18 ZenUML

**Identity:** `zenuml`. ZenUML is a different syntax for sequence diagrams. In Mermaid it is an external diagram (`@mermaid-js/mermaid-zenuml`) that a host must register; the pinned `mmdc` registers it, so it renders there. The app MUST show an info note in the Diagram inspector: "ZenUML renders only where the ZenUML plug-in is registered (for example mermaid.live). GitHub and some other hosts may not render it." Docs: `/syntax/zenuml.html`.

**Syntax:** `title <text>`; participants declared implicitly or explicitly (`Bob`, `Alice` on their own lines, in display order); annotators `@Actor Alice`, `@Database Bob` (the docs show the full annotator icon set; accept any `@Name` annotator and keep unknown ones); aliases `A as Alice`; messages: sync `A.method(args)` with nested block `{ … }`, async `Alice->Bob: text`, creation `new A1(args)`, reply `a = A.method()`, `Type a = A.method()`, `return x` inside a block, `@return` / `@reply` before an async message; comments `// text` (rendered above the next message, markdown allowed); fragments `while(cond) {…}`, `for(…)`, `forEach(…)`, `loop(…)`, `if(c) {…} else if(c) {…} else {…}`, `opt {…}`, `par {…}`, `try {…} catch {…} finally {…}`.

**Palette:** Participant, annotator participants (Actor, Database, Boundary, Control, Entity and the rest of the ZenUML set), Sync message, Async message, Create (`new`), Return, Comment, Loop (while/for/forEach/loop), If/Else, Opt, Par, Try/Catch/Finally.

**Canvas behaviour (Structured):** same lifeline canvas as Sequence (§12.4), but nesting is by block: dropping a sync message inside an activation of the receiver nests it in the caller's `{ }` block. Code is written with 4-space indentation inside blocks.

**Inspector:** participant (name, alias, annotator), message (kind, from, to, method/text, args, assigned variable and type), fragment (kind, condition).

**Oracle limits:** `mmdc` never fails on ZenUML syntax errors: it prints ANTLR errors to stderr, draws an error SVG and exits 0. The corpus therefore has no `INVALID` list; instead the canonical output of every corpus file is self-checked by re-parsing it with zero diagnostics. A participant line (`@Actor`) after the first message is the diagnostic `late-declaration`. Expressions, arguments and conditions are kept as opaque text.

**Example output:**

```mermaid
zenuml
    title Order flow
    @Actor Client
    @Database DB
    Client->API.placeOrder(cart) {
        if(inStock) {
            id = DB.insert(order)
            return id
        } else {
            @return
            API->Client: out of stock
        }
    }
```

---

## 12.19 Sankey

**Identity:** `sankey` (v12 docs use `sankey`; accept and preserve `sankey-beta`). Config key `sankey`. v10.3+. Docs: `/syntax/sankey.html`.

**Syntax:** after the header, CSV with exactly **3 columns**: `source,target,value`. Empty lines allowed. Fields containing commas are double-quoted; a double quote inside a quoted field is doubled (`""`). `%%` comments.

**Palette:** Node, Link (flow).

**Canvas behaviour (DataChart):** nodes are laid out in columns by the Sankey algorithm (`nodeAlignment`), links have thickness proportional to value. Drag from one node to another (or to empty space to create a new target node) → creates a link and asks for the value. Select a link and drag its thickness handle, or type the value, to change it. Rename nodes by double-click (renames in every row). The inspector data grid (source, target, value) is the main editor and supports pasting CSV from a spreadsheet.

**Config keys (`sankey`):** `width`, `height`, `linkColor` (`source` | `target` | `gradient` | hex), `nodeAlignment` (`justify` | `center` | `left` | `right`), `showValues`, `prefix`, `suffix`, `labelStyle` (`legacy` | `outlined`, v11.15), `nodeWidth` (10), `nodePadding` (12), `nodeColors` (map name → CSS colour, v11.15), `useMaxWidth`.

**Validation:** exactly three fields per non-empty line; value must be a positive number; cycles are an error (Sankey must be acyclic).

**Example output:**

```mermaid
---
config:
  sankey:
    showValues: false
    linkColor: gradient
---
sankey
Electricity grid,Industry,342.165
Electricity grid,"Heating and cooling, homes",113.726
Solar,Electricity grid,59.901
```

---

## 12.20 XY Chart

**Identity:** `xychart [horizontal|vertical]` (accept and preserve `xychart-beta`; vertical default). Config key `xyChart`. Docs: `/syntax/xyChart.html`.

**Syntax:** `title "text"`; `x-axis "title" [cat1, "cat 2", cat3]` (categorical) or `x-axis "title" min --> max` (numeric); `y-axis "title" min --> max` or `y-axis "title"` (auto range); series `bar [v1, v2, …]`, `line [v1, …]`, named `bar "name" […]` / `line "name" […]` (named series appear in the legend, v11.17); per-point labels on lines `line [540 "PaLM", 65, 7 "Mistral"]` (v11.16; ignored on bars). Single-word text needs no quotes.

**Palette:** Bar series, Line series, Category, Data point.

**Canvas behaviour (DataChart):** drag the top of a bar or a line point vertically to change its value (snap to "nice" steps, ⌥ for free values); drag a category label horizontally to reorder categories (reorders every series' values); double-click axis titles/categories to edit. The data grid (rows = categories, columns = series) is the main editor.

**Config keys (`xyChart`):** `width` (700), `height` (500), `titlePadding`, `titleFontSize`, `showTitle`, `showLegend`, `legendFontSize`, `legendPadding`, `chartOrientation`, `plotReservedSpacePercent`, `showDataLabel` (v11.14), `showDataLabelOutsideBar`, `xAxis`/`yAxis` (`showLabel`, `labelFontSize`, `labelPadding`, `showTitle`, `titleFontSize`, `titlePadding`, `showTick`, `tickLength`, `tickWidth`, `showAxisLine`, `axisLineWidth`, `labelRotation`). Theme variables under `xyChart`: `backgroundColor`, `titleColor`, `dataLabelColor`, `legendTextColor`, `xAxisLabelColor`, `xAxisTitleColor`, `xAxisTickColor`, `xAxisLineColor`, `yAxis…` equivalents, `plotColorPalette`.

**Validation:** every series must have as many values as there are categories (categorical x-axis).

**Example output:**

```mermaid
xychart
    title "Sales Revenue"
    x-axis [jan, feb, mar, apr]
    y-axis "Revenue (in $)" 4000 --> 11000
    bar "2025" [5000, 6000, 7500, 8200]
    line "Target" [5500, 6500, 7000, 9000]
```

---

## 12.21 Block diagram

**Identity:** `block` (accept and preserve `block-beta`). Config key `block`. Docs: `/syntax/block.html`. Block diagrams give the **author** control of placement through columns, which makes them a natural fit for a canvas.

**Syntax:** `columns <n>` (or `auto`, the default); blocks listed in reading order, several per line (`a b c`); width span `id:<n>` (`b:2`); labels `a["A label"]`; shapes as flowchart (`("round")`, `(["stadium"])`, `[["subroutine"]]`, `[("cylinder")]`, `(("circle"))`, `>"asymmetric"]`, `{"rhombus"}`, `{{"hexagon"}}`, `[/"parallelogram"/]`, `[\"…"\]`, `[/"trapezoid"\]`, `[\"…"/]`, `((("double circle")))`); composite blocks `block:<id>[:<span>] … end` with their own `columns`; space blocks `space` / `space:<n>`; block arrows `id<["label"]>(right|left|up|down|x|y|x, down)`; edges `A --> B`, `A --- B`, `A -- "label" --> B`; `style`, `classDef`, `class`; `%%` comments.

**Palette:** Block, block shapes (same as flowchart classic shapes), Composite block, Space, Block arrow (right/left/up/down/x/y), Edge, Line.

**Canvas behaviour (column grid):** the canvas shows the current column grid of each container. Dragging a block snaps it to a cell; the app rewrites the statement order of that container (and inserts/removes `space` blocks) so that Mermaid's reading-order placement reproduces the canvas exactly. Resizing a block horizontally snaps to whole columns and writes `:n`. Changing a container's column count (inspector or dragging its right edge) re-flows its children. Edges are drawn but do not affect placement.

**Inspector:** id, label, shape, span, arrow direction (block arrows); container: id, columns, span; diagram: top-level columns.

**Config keys (`block`):** `padding`, `useMaxWidth`.

**Example output:**

```mermaid
block
    columns 3
    Frontend blockArrowId6<[" "]>(right) Backend
    space:2 down<[" "]>(down)
    Disk left<[" "]>(left) Database[("Database")]
    classDef back fill:#969,stroke:#333;
    class Backend,Database back
```

---

## 12.22 Packet diagram

**Identity:** `packet` (accept and preserve `packet-beta`; the plain `packet` header works in 12.3). Config key `packet`. v11+. Docs: `/syntax/packet.html`.

**Syntax:** optional `title <text>` (or frontmatter `title`; a `title` statement may appear anywhere and the last one wins); fields `start: "Name"` (single bit), `start-end: "Name"` (range), or `+<count>: "Name"` (relative to the end of the previous field, v11.7); mixing allowed; `%%` comments may trail a line.

**Palette:** Field (1 bit), Field (8 bits), Field (16 bits), Field (32 bits), Field (custom).

**Canvas behaviour (Structured):** rows of `bitsPerRow` bits with bit numbers. Fields are boxes over their bit range. Drag a field's end-bit edge (east, or west for descending order) to change its width (snaps to bits). Later fields shift: `+n` lines keep their text, absolute ranges are rewritten. Drag a field to reorder (rewrites the ranges of every field after the move); drop a new field on a row to insert it, or after the last one. Deleting a field closes the gap. A wrapped field is drawn as one box per row; only its last box is a hit target (Appendix G.1).

**Inspector:** name, start bit, end bit / bit count, notation (absolute or `+n`); diagram: title, bits per row, show bits, bit order.

**Config keys (`packet`):** `bitsPerRow` (32), `bitWidth`, `rowHeight`, `paddingX`, `paddingY`, `showBits`, `bitOrder` (`ascending` | `descending`, v12.0), `useMaxWidth`.

**Validation (parse errors, because `mmdc` 12.3.0 rejects them):** the first field must start at bit 0 and fields must be contiguous and non-overlapping (`not-contiguous`, so gaps and overlaps cannot be shown); declared lowest bit first (`7-0` is `bad-range`); `+0` is `zero-bits`. Alpana also rejects more than 65,536 bits (`bit-too-large`).

**Verified against `mmdc` 12.3.0:** `bitOrder: descending` mirrors each row. `#` comments, semicolons and leading zeros are rejected. A syntax error draws an error SVG and exits 0 (Appendix G.2).

**Example output:**

```mermaid
packet
    title UDP Packet
    +16: "Source Port"
    +16: "Destination Port"
    32-47: "Length"
    48-63: "Checksum"
    64-95: "Data (variable length)"
```

---

## 12.23 Kanban

**Identity:** `kanban`. Config key `kanban`. Docs: `/syntax/kanban.html`.

**Syntax:** columns `columnId[Column Title]` (or bare `Todo`, or `[In progress]`); tasks indented under a column `taskId[Task description]` (id optional: `[Create docs]`); task metadata `@{ assigned: 'knsv', ticket: MC-2037, priority: 'Very High' | 'High' | 'Low' | 'Very Low' }`. The `@{` must directly follow the closing bracket. A plain title cannot contain `(`, `)`, `]` or `}`; quote it (`["Fix (urgent)"]`).

**Palette:** Column, Task, Task with metadata.

**Canvas behaviour (Structured):** a classic board. Drag cards between and within columns (moves/reorders the indented lines); drag column headers to reorder columns; "+ Add task" at the bottom of each column; priority shown as a coloured stripe (Very High, High, Low, Very Low; `Medium` or any other value draws none); ticket drawn underlined when `ticketBaseUrl` is set (the link is recorded only and never opened). Columns lay out left to right; the board is placed at the canvas origin.

**Inspector:** column id, title; task id, description, assigned, ticket, priority.

**Config keys (`kanban`):** `ticketBaseUrl` (with `#TICKET#` placeholder), `padding`, `sectionWidth`, `useMaxWidth`.

**Validation:** `priority` accepts any value (unknown values draw no stripe). A duplicate id renders in Mermaid, so it is a warning.

**Example output:**

```mermaid
---
config:
  kanban:
    ticketBaseUrl: 'https://example.atlassian.net/browse/#TICKET#'
---
kanban
  todo[Todo]
    docs[Create documentation]
  doing[In progress]
    id6[Build renderer]@{ assigned: 'knsv', priority: 'High' }
  done[Done]
    id5[Define getData]@{ ticket: MC-2036 }
```

---

## 12.24 Architecture (beta)

**Identity:** `architecture-beta`. Config key `architecture`. v11.1+. Docs: `/syntax/architecture.html`.

**Syntax:**

- `group <id>(<icon>)[<Title>] [in <parentId>]`
- `service <id>(<icon>)[<Title>] [in <groupId>]`
- `junction <id> [in <groupId>]`
- Edges `<id>[{group}]:<T|B|L|R> [<]--[>] <T|B|L|R>:<id>[{group}]` — port side on each end, optional arrowheads, `{group}` modifier to start/end the edge at the boundary of the service's group.
- `align row <id> <id> …`, `align column <id> <id> …` (v11.16; at least two members; order must not contradict edge directions).
- Built-in icons: `cloud`, `database`, `disk`, `internet`, `server`; any Iconify icon as `pack:icon` once the pack is registered.

**Palette:** Service (cloud, database, disk, internet, server, custom icon…), Group, Junction, Edge, Arrow edge, Align row, Align column.

**Canvas behaviour (FreeGraph with ports):** services show four ports (T, B, L, R). Connecting snaps to the nearest port of each end and writes the port sides — so the canvas geometry directly determines the Mermaid port syntax. Moving a service so that an edge would be drawn from a different side offers (lightbulb) "Update ports to match layout". Selecting several services aligned on the canvas offers "Align as row/column" (writes `align`). Dropping into a group writes `in <group>`. Mermaid uses an fcose force layout seeded deterministically; the canvas uses its own layout but honours port sides and `align`.

**Inspector:** id, title, icon (searchable icon picker; offline Iconify subset bundled for `logos`, `mdi`, `fa`), parent group; edge: ports, arrows, group modifiers.

**Config keys (`architecture`):** `iconSize`, `fontSize`, `padding`, `randomize` (false), `nodeSeparation` (75), `idealEdgeLengthMultiplier` (1.5), `edgeElasticity` (0.45), `numIter` (2500), `seed` (1), `useMaxWidth`.

**Validation:** ids must be declared before use in edges and `align`; group ids cannot be edge endpoints (use `{group}` on a member service instead); `{group}` only on services inside a group.

**Example output:**

```mermaid
architecture-beta
    group api(cloud)[API]
    service db(database)[Database] in api
    service disk1(disk)[Storage] in api
    service server(server)[Server] in api
    db:L -- R:server
    disk1:T --> B:server
```

---

## 12.25 Radar (beta)

**Identity:** `radar-beta`. Config key `radar`. v11.6+. Docs: `/syntax/radar.html`.

**Syntax:** `title <text>`; axes `axis id1["Label"], id2, …` (several lines allowed); curves `curve id["Label"]{v1, v2, …}` (ordered by axes) or `curve id{ axisId: v, … }` (keyed); several curves per line; options `showLegend true|false`, `max <n>`, `min <n>`, `graticule circle|polygon`, `ticks <n>`.

**Palette:** Axis, Curve (series).

**Canvas behaviour (DataChart):** drag a curve's vertex along its axis to change the value (snap to tick fractions, ⌥ free); add an axis with "+" between existing axes; reorder axes by dragging their labels (reorders values in ordered curves). Data grid (rows = axes, columns = curves) is the main editor.

**Config keys (`radar`):** `width` (600), `height` (600), `marginTop`/`marginBottom`/`marginLeft`/`marginRight` (50), `axisScaleFactor` (1), `axisLabelFactor` (1.05), `curveTension` (0.17). Theme: `cScale0…`, and under `themeVariables.radar`: `axisColor`, `axisStrokeWidth`, `axisLabelFontSize`, `curveOpacity`, `curveStrokeWidth`, `graticuleColor`, `graticuleOpacity`, `graticuleStrokeWidth`, `legendBoxSize`, `legendFontSize`.

**Example output:**

```mermaid
radar-beta
    title Restaurant comparison
    axis food["Food"], service["Service"], price["Price"], ambiance["Ambiance"]
    curve a["Restaurant A"]{4, 3, 2, 4}
    curve b["Restaurant B"]{3, 4, 3, 3}
    graticule polygon
    max 5
```

---

## 12.26 Event Modeling

**Identity:** `eventmodeling`. Config key `eventmodeling`. v11.15+. Docs: `/syntax/eventmodeling.html`.

**Syntax:** two interchangeable notations — compact and relaxed.

- **Time frames:** `tf <nn> <type> <EntityId> [extras]` or `timeframe <nn> <type> <EntityId>`. A frame number has one to three digits and is only an id: frames are laid out in source order, whatever their numbers. Statements may span several lines. Types: `ui`; `pcr`/`processor`; `cmd`/`command`; `rmo`/`readmodel`; `evt`/`event`.
- **Reset frame:** `rf <nn> …` / `resetframe <nn> …` stops the inferred relation from the previous frame.
- **Explicit relations:** `->> <nn>` (repeatable): `tf 01 rmo CartUI ->> 02 ->> 03`.
- **Inline data:** `{ description: string }` on the frame line, optionally prefixed with a type in backticks: `` `json`{ "name": "foo" } ``.
- **Data blocks:** `data <Id> [`type`] { … }`, referenced as `[[Id]]` on a frame.
- **Namespaces:** `Namespace.Entity` puts the entity in its own swimlane (namespace × type); lane order follows first appearance.
- Data types: `json`, `jsobj`, `figma`, `salt`, `uri`, `md`, `html`, `text`.

**Model:** frames (number, reset flag, type, namespace, entity, inline data, data ref, explicit relations), data blocks, derived swimlanes (UI/Automation, Command/Read Model, Events by default).

**Palette:** UI, Processor, Command, Read model, Event, Reset frame, Relation, Data block.

**Canvas behaviour (Structured):** horizontal timeline; three default swimlanes (UI/Automation, Command/Read Model, Events) plus one per namespace × type. Dropping an entity in a lane at a timeline position creates a frame with the next free number and inserts its line before the frame to the right of the drop point. Drag a frame horizontally to reorder it; dragging it to another lane is deferred (set the namespace in the inspector). Inferred relations are drawn as arrows between consecutive frames (dashed when inferred, solid when explicit). Drag from one frame to an earlier one to add `->> nn`. Toggle "reset" on a frame to break the inference. Notation preference: compact (default) or relaxed; the serializer keeps whichever the file uses.

**Inspector:** frame number (unique, validated), type, namespace, entity, reset, inline data (code editor) or data block reference, explicit relations; data block editor.

**Validation:** duplicate frame numbers → error (the only input `mmdc` 12.3.0 rejects); an unknown `->>` or `[[ref]]` target → warning (Mermaid draws it anyway). `title`, `accTitle` and `accDescr` in the body are syntax errors in 12.3. A syntax error draws an error SVG and exits 0 (Appendix G.2).

**Example output:**

```mermaid
eventmodeling
tf 01 ui CartUI
tf 02 cmd AddItem [[AddItem01]]
tf 03 evt ItemAdded { description: string }
rf 04 evt External.InventoryChanged
tf 05 pcr InventoryProcessor
data AddItem01 {
  description: 'john'
  price: 20.4
}
```

---

## 12.27 Treemap (beta)

**Identity:** `treemap-beta` (also accept `treemap`). Config key `treemap`. Docs: `/syntax/treemap.html`.

**Syntax:** hierarchy by indentation; section nodes `"Section name"`; leaf nodes `"Leaf": <value>`; classes `"Name":::cls` / `"Leaf": 20:::cls`; `classDef`.

**Palette:** Section, Leaf.

**Canvas behaviour (Hierarchy):** nested rectangles sized by value (squarified layout). Tab/Return outline editing as in Mindmap; drag rectangles into other sections to re-parent; a side **outline panel** (tree) mirrors the hierarchy for easy drag-reordering. Values edited inline or in the inspector; section totals are computed.

- **Branch connector (CR-008):** the Edges section has **Branch**; drag from a section onto a tile to move it in, or onto blank canvas to add a child. A leaf is refused as a parent ("a leaf cannot hold other tiles").

**Config keys (`treemap`):** `useMaxWidth`, `padding` (10), `diagramPadding` (8), `showValues` (true), `nodeWidth` (100), `nodeHeight` (40), `borderWidth` (1), `valueFontSize` (12), `labelFontSize` (14), `valueFormat` (`,`; d3-format, plus `$0,0`, `$.2f`, `$,.2f`, `.1%` and similar).

**Validation:** leaf values must be non-negative numbers; sections must not have values.

**Example output:**

```mermaid
treemap-beta
"Budget"
    "Operations"
        "Salaries": 700000
        "Equipment": 200000
    "Marketing":::important
        "Advertising": 400000
classDef important fill:#f96,stroke:#333,stroke-width:2px;
```

---

## 12.28 Venn (beta)

**Identity:** `venn-beta`. Config key `venn`. v11.12.3+. Defaults v12: `redux-color`, `neo`. Docs: `/syntax/venn.html`.

**Syntax:** `title <text>`; `set <Id>["Label"][:size]`; `union <Id>,<Id>[,<Id>…]["Label"][:size]` (ids must be declared by earlier `set` lines; higher-arity unions imply pairwise overlaps); indented `text <Id>["Label"]` lines attach to the most recent set or union; `style <id>[,<id>] fill:…, color:…, stroke:…, stroke-width:…, fill-opacity:…`. Identifiers may be bare words or quoted strings.

**Palette:** Set, Union (overlap), Text item.

**Canvas behaviour (DataChart):** circles arranged by an area-proportional Venn layout from sizes. Drop a Set to add a circle; select 2+ sets and press "Create union" (or drag one circle over another) to add a `union`; drop Text items into a region to attach them. Resize a circle to change its size (writes `:N`).

**Inspector:** id, label, size, member sets (unions), text items, style.

**Example output:**

```mermaid
venn-beta
    title What makes a good feature
    set Desirable
    set Feasible
    set Viable
    union Desirable,Feasible["Buildable"]
    union Desirable,Feasible,Viable["Ship it"]
        text s1["MVP"]
    style Desirable fill:#ff6b6b
```

---

## 12.29 Ishikawa (fishbone, beta)

**Identity:** `ishikawa-beta`. Config key `ishikawa`. v11.12.3+. Docs: `/syntax/ishikawa.html`.

**Syntax:** the first line after the header is the **event (problem)**; following lines are causes; nesting by **indentation** (category → cause → sub-cause, any depth).

**Palette:** Problem (head), Category (bone), Cause, Sub-cause.

**Canvas behaviour (Hierarchy):** classic fishbone: head on the right, spine, category bones alternating above/below, causes as ribs. Outline editing (Tab = child cause, Return = sibling); drag causes between bones to re-parent. Layout computed.

- **Branch connector (CR-008):** the Edges section has **Branch**; drag from a category or cause onto a cause to nest it, or onto blank canvas to add a child. Nothing nests under the effect and a category cannot be moved under anything; both are refused with a message.

**Inspector:** label; diagram: problem text.

**Example output:**

```mermaid
ishikawa-beta
    Blurry Photo
    Process
        Out of focus
        Shutter speed too slow
    Equipment
        Lens
            Dirty lens
    Environment
        Too dark
```

---

## 12.30 Wardley Map (beta)

**Identity:** `wardley-beta`. Config key `wardley-beta`. v11.14+. Docs: `/syntax/wardley.html`. Hand-drawn look is not supported by Mermaid for this type (disable the option).

**Syntax (OnlineWardleyMaps format):**

- `title <text>`, `size [width, height]` (default `[1100, 600]`).
- **Coordinates are `[visibility, evolution]`** — first value is the Y axis (0 bottom → 1 top), second is the X axis (0 genesis → 1 commodity). This is the reverse of (x, y); the app MUST convert carefully and have tests for it.
- `anchor <Name> [vis, evo]`; `component <Name> [vis, evo] [label [offX, offY]] [(build|buy|outsource|market)] [(inertia)]`. Names may contain spaces and hyphens; quote names starting with a non-letter or containing unusual characters.
- Links: `A -> B`, `A --> B`, `A -> B; annotation`, `A -.-> B` (dashed), flows `A +> B`, `A +< B`, `A +<> B`, `A +'text'> B`.
- `evolve <Name> <targetEvolution>`; trend `Name -.- (x, y)` (**standard x, y order**).
- `pipeline <Parent> { component "Name" [evo] … }`.
- `evolution Stage1 -> Stage2 -> Stage3 -> Stage4`, with optional widths `Genesis@0.2 -> …` and dual labels `A / B`.
- `note "text" [vis, evo]`; `annotations [x, y]`; `annotation <n>,[x, y] "text"`; `accelerator "text" [vis, evo]`, `deaccelerator "text" [vis, evo]`.
- `%%` comments, also trailing.

**Palette:** Anchor, Component, Component (build/buy/outsource/market), Inertia, Link, Flow link, Evolve arrow, Pipeline, Note, Annotation, Accelerator, Deaccelerator, Evolution stages.

**Canvas behaviour (DataChart, positional):** the map area with the evolution axis (stages from `evolution` or the defaults Genesis / Custom / Product / Commodity) and value-chain axis. Every element's canvas position **is** its Mermaid coordinate — dragging writes `[vis, evo]` rounded to 2 decimals. Dragging a component's label writes `label [offX, offY]`. Drag from a component to another to link; ⌥-drag horizontally from a component creates `evolve`. Pipeline children move only horizontally.

**Inspector:** name, visibility, evolution, sourcing decorator, inertia, label offset; link kind and annotation; evolve target; note text and position; stage editor (names, widths).

**Example output:**

```mermaid
wardley-beta
title Tea Shop Value Chain
anchor Business [0.95, 0.63]
component Cup of Tea [0.79, 0.61]
component Kettle [0.43, 0.35] (build)
component Power [0.10, 0.70] (market)
Business -> Cup of Tea
Cup of Tea -> Kettle
Kettle -> Power
evolve Kettle 0.62
note "Standardising power lets kettles evolve" [0.30, 0.49]
```

---

## 12.31 Cynefin (beta)

**Identity:** `cynefin-beta`. Config key `cynefin`. v11.16+. Docs: `/syntax/cynefin.html`. Hand-drawn look not supported.

**Syntax:** `title <text>`; domain blocks opened by the fixed keywords `complex`, `complicated`, `clear`, `chaotic`, `confusion`, each followed by quoted item lines `"Item label"`; transitions at top level `complex --> complicated : "label"`. Domain positions are fixed (Complex top-left, Complicated top-right, Chaotic bottom-left, Clear bottom-right, Confusion centre) whatever the declaration order. Self-transitions are ignored. Confusion shows at most 3 items plus "+N more".

**Palette:** Item, Transition.

**Canvas behaviour (fixed regions):** the five regions are drawn with wavy boundaries and the Clear/Chaotic "cliff". Drop an item into a region → appended to that domain's block (block created if missing). Drag items between regions to move them. Drag from one region to another to create a transition (asks for a label). Reordering within a region reorders the lines.

**Config keys (`cynefin`):** `width` (800), `height` (600), `padding` (40), `showDomainDescriptions` (true), `boundaryAmplitude` (8), `seed` (0). Theme variables under `themeVariables.cynefin`: `complexBg`, `complicatedBg`, `clearBg`, `chaoticBg`, `confusionBg`, `boundaryColor`, `boundaryWidth`, `cliffColor`, `cliffWidth`, `arrowColor`, `arrowWidth`, `labelColor`, `textColor`, `domainFontSize`, `itemFontSize`.

**Example output:**

```mermaid
cynefin-beta
  title Incident Response
  complex
    "Investigate root cause"
  complicated
    "Analyze performance data"
  clear
    "Restart service"
  chaotic
    "Page on-call immediately"
  complex --> complicated : "Pattern identified"
```

---

## 12.32 TreeView (beta)

**Identity:** `treeView-beta`. Config key `treeView`. v11.14+. Docs: `/syntax/treeView.html`.

**Syntax:** hierarchy by **indentation** or by **box-drawing characters** (`├──`, `└──`, `│` and heavy `┣━━`, `┗━━`, `┃`; auto-detected; depth from the column of the branch character; tabs expanded to spaces). Labels bare or quoted; a trailing `/` marks a directory (bold). Annotations after the label, in any order: `:::class` (built-in `highlight`), `icon(pack:name)` / `icon(none)`, `## description` (rendered italic). `%%` comments.

**Palette:** Folder, File, Highlighted item, Description, Icon.

**Canvas behaviour (Hierarchy):** a file-explorer-style tree with connector lines. Outline editing (Tab/Return/⇧Tab), drag to re-parent/reorder, collapse (canvas-only). "Paste a file tree" accepts `tree` command output and box-drawing text. Serializer keeps the input style (indentation vs box-drawing) of the file; new documents use indentation.

- **Branch connector (CR-008):** the Edges section has **Branch**; drag from a folder (or a row with children) onto a row to move it in, or onto blank canvas to add a child. A file with no children is refused as a parent ("a file cannot hold other rows").

**Config keys (`treeView`):** `rowIndent` (10), `paddingX` (5), `paddingY` (5), `lineThickness` (1), `showIcons` (false), `defaultIconPack` (''), `filenameIcons` (map), `extensionIcons` (map). Theme variables under `themeVariables.treeView`: `labelFontSize`, `labelColor`, `lineColor`, `iconColor`, `descriptionColor`, `highlightBg`, `highlightStroke`.

**Example output:**

```mermaid
treeView-beta
    my-project/
        src/
            App.tsx :::highlight ## main component
            index.ts ## entry point
        package.json
        README.md
```

---

## 12.33 Agentflow

> **Header (Mermaid 12.3.0):** the pinned release rejects `agentflow` ("No diagram type detected") and renders `agentflow-beta`, which every docs example uses. Alpana accepts both, keeps the header as written, and writes `agentflow-beta` in new documents. Edge operators are only `-->`, `--->`, `-.-` and `--x`; other operators and the shapes `circle`, `stadium`, `cylinder`, `ellipse` and `odd` are rejected or replaced with a warning.

**Identity:** `agentflow [TB|TD|BT|LR|RL]` (v12.3+; `agentflow-beta` for 12.0–12.2 — the serializer picks by target version). Config key `agentflow`. Defaults: `redux-color`, `neo`, `elk`. Docs: `/syntax/agentflow.html` and the Agentflow guide pages (`/agentflow/…`: shapes, triggers, diagnostics, cheat sheet), which MUST all be read by the implementer.

**Syntax:**

- **Nodes:** flowchart node syntax with shape aliases in `@{ shape: … }`: `task` (roundedRect), `tool` (subroutine), `input` (lean-right), `decision` (diamond), `refdoc` (lin-doc), `action` (hexagon); any canonical flowchart shape name also works.
- **Edges:** `-->` sequence (control/data flow), `-.-` reference (consults; no control), `--x` failure path; labels `a -- yes --> b`; chaining.
- **Containers:** `flow <id>["Label"] … end` (nest to any depth); `global … end` keeps shared nodes at top level; `<id>@{ view: collapsed }`; per-container `@{ algorithm: "elk.rectpacking" }`.
- **Connectors:** `connector <id>["Label"]` with metadata `@{ protocol: "http", endpoint: "…" }`; tools reference them with `connectorRef: "github.create_issue"`.
- **Metadata** (YAML, single or multi-line) on nodes, edges and containers. Keys Mermaid acts on: `shape`, `label`, `labelType`, `view`, `algorithm`, `curve`, `animate`, `animation`. Convention keys kept and shown: `description`, `instruction`, `model`, `params`, `returns`, `value`, `example`, `connectorRef`, plus any unknown key (preserved). `__proto__`, `constructor`, `prototype` are stripped by Mermaid — the app warns.
- Grid layout placement keys `row`, `column`, `horizontalAlign`, `verticalAlign` (§12.2).

**Palette:** *Agent building blocks:* Task, Tool, Input, Decision, Reference doc, Action. *Containers:* Flow (agent), Global block. *Integration:* Connector. *Edges:* Sequence, Reference, Failure. *More shapes…* (full flowchart catalogue).

**Canvas behaviour:** FreeGraph like flowchart. Node badges show `model` and `connectorRef` when set. Connection rules follow the Agentflow semantics page (for example reference edges `-.-` should target `refdoc`/`connector`; show diagnostics rather than refusing, since Mermaid treats them as warnings).

**Inspector:** node: id, label, shape alias, description, instruction, model, params, returns, value, example, connectorRef (picker of declared connectors' capabilities), extra metadata (key-value editor). Flow: id, label, instruction, model, collapsed, ELK algorithm. Connector: id, label, protocol, endpoint.

**Config keys (`agentflow`):** `titleTopMargin` (25), `diagramPadding` (8), `nodeSpacing` (50), `rankSpacing` (50), `useMaxWidth` (true). Theme variable `flowContainerStroke`.

**Example output:**

```mermaid
agentflow-beta TB
  connector llm["LLM API"]
  llm@{ protocol: "http", endpoint: "https://api.example.com/chat" }
  flow reviewer["Review Agent"]
    changes["Gather changes"]@{ shape: input }
    analyse["Analyse diff"]@{ shape: task, model: "model-name" }
    lint["run_linter"]@{ shape: tool, connectorRef: "llm.chat" }
    ok["Clean?"]@{ shape: decision }
    changes --> analyse --> lint --> ok
  end
  lint --x analyse
```

---

# 13. Theming, looks and layouts on the canvas

## 13.1 Themes

Implement all Mermaid themes as `Theme` structs in `alp-render`: `default`, `base`, `dark`, `forest`, `neutral`, `neo`, `neo-dark`, `redux`, `redux-dark`, `redux-color`, `redux-dark-color`.

- Each theme defines the core variables (`background`, `primaryColor`, `primaryTextColor`, `primaryBorderColor`, `secondaryColor`, `tertiaryColor`, `lineColor`, `textColor`, `mainBkg`, `noteBkgColor`, `noteTextColor`, `fontFamily`, `fontSize`, `darkMode` …) and all derived diagram variables (flowchart, sequence, pie, git, cScale, quadrant, xyChart, radar, usecase, cynefin, treeView …).
- **Derivation rules** (for example `primaryBorderColor` derived from `primaryColor`) MUST follow Mermaid's `theme-*.js` logic (port the colour functions: darken, lighten, invert, adjust hue, transparentize). Reference the Mermaid source on GitHub for exact formulas.
- `themeVariables` overrides apply on top of `base` only (Mermaid ignores them for other themes, and so must the canvas, with an inspector hint).
- `redux-color` themes use a **categorical palette**: entities, actors, branches, classes, subgraph containers and chart series each get the next colour. Container numbering follows declaration order.
- Theme previews: the Diagram inspector's theme popup shows a swatch strip per theme.

## 13.2 Looks

| Look | Canvas rendering |
|---|---|
| `classic` | Mermaid's traditional shapes: sharp-ish rectangles, standard strokes |
| `neo` | Flatter, softer shapes: larger corner radii, lighter strokes, subtle shadow (the default for the v12 per-diagram list) |
| `handDrawn` | Sketchy strokes and hachure fills via `roughr`, seeded by `handDrawnSeed` (0 = random per render; the canvas uses a stable seed per document so shapes do not "wiggle" on every redraw). When the look is handDrawn, the canvas draws text in the first hand-written system font installed (Chalkboard, Comic Sans MS, Bradley Hand or Noteworthy); none is bundled, and without one the normal font stays. Exports are unchanged. Not available for Wardley and Cynefin |

## 13.3 Layouts

The `layout` key is written to the frontmatter; the canvas's own geometry is independent, but **Auto-arrange** uses the closest equivalent algorithm so the canvas looks like what Mermaid will produce:

| Mermaid layout | Canvas auto-arrange |
|---|---|
| `elk` (default for graph types), `elk.*` variants | Layered (Sugiyama) with ELK-like spacing and orthogonal routing; `elk.mrtree` → tree; `elk.force`/`elk.stress` → force-directed; `elk.box`/`elk.rectpacking` → box packing |
| `dagre` | Layered (Sugiyama) with dagre-like spacing and spline routing |
| `layered` (beta, 12.3) | Layered with `layered.edgeRouting` (`rounded` default, `curved`, `stepped`, `straight`) and `layered.lineHops` (`true`/`arc`, `gap`, `false`) |
| `grid` | Grid placement exactly as §12.2 |
| `cose-bilkent` | Force-directed / radial (mindmap) |
| `tidy-tree` | Tidy tree (Reingold–Tilford) |

Layout options exposed in the inspector: `elk` (`mergeEdges`, `nodePlacementStrategy`, `cycleBreakingStrategy`, `forceNodeModelOrder`, `considerModelOrder`), `layered` (`edgeRouting`, `lineHops`), `grid` (§12.2). Use the Mermaid configuration schema (Appendix D) for the exact option list and defaults.

## 13.4 "Alpana" theme preset (optional, brand-inspired)

Alpana adds one diagram **theme preset** to the Diagram inspector's theme menu, with two entries, **"Alpana: Rice on Earth (base)"** and **"Alpana: Festival (base)"**. The colours are built from the brand constants in code (`alp-ui/src/inspector/presets.rs`), and choosing one is a single undo step. It is not a new Mermaid theme. Mermaid only accepts its built-in theme names, so the preset writes **standard Mermaid**: `theme: base` plus `themeVariables`. That way every renderer shows the diagram correctly.

Two variants:

```yaml
# "Alpana — Rice on Earth" (dark: white line work on an earthen floor, like the app icon)
config:
  theme: base
  look: handDrawn          # optional; the preset offers "classic" or "handDrawn"
  themeVariables:
    darkMode: true
    background: "#2B2420"
    primaryColor: "#3A302A"
    primaryTextColor: "#FBF8F1"
    primaryBorderColor: "#FBF8F1"
    lineColor: "#FBF8F1"
    secondaryColor: "#4A3F37"
    tertiaryColor: "#2B2420"
    noteBkgColor: "#E3A21A"
    noteTextColor: "#2B2420"
    fontFamily: "trebuchet ms, verdana, arial, sans-serif"
```

```yaml
# "Alpana — Festival" (light: rice-paper ground with natural pigments)
config:
  theme: base
  themeVariables:
    background: "#FBF8F1"
    primaryColor: "#FBF8F1"
    primaryTextColor: "#2B2420"
    primaryBorderColor: "#C8372D"
    lineColor: "#7A4A2E"
    secondaryColor: "#F3D98B"
    tertiaryColor: "#E7F0E3"
    noteBkgColor: "#F3D98B"
    noteTextColor: "#2B2420"
    cScale0: "#C8372D"
    cScale1: "#E3A21A"
    cScale2: "#3E7B4F"
    cScale3: "#2E3A87"
    cScale4: "#7A4A2E"
    cScale5: "#D9822B"
    pie1: "#C8372D"
    pie2: "#E3A21A"
    pie3: "#3E7B4F"
    pie4: "#2E3A87"
    pie5: "#7A4A2E"
    pie6: "#D9822B"
```

Rules:

- The preset is never applied automatically. New diagrams use Mermaid's defaults unless the user sets "Alpana (base)" as the default in Preferences > Mermaid.
- After applying the preset, the user can still edit every variable. If any variable changes, the menu shows "Custom (base)".
- Contrast must be checked: both variants MUST meet WCAG AA (4.5:1) for node text on node fill. This is an automated test (§16).
- These hex values are a starting point. Final values come from the brand palette in Appendix F.3 once the designer signs it off.

---

# 14. Preferences

| Pane | Settings |
|---|---|
| General | Show gallery on launch; restore windows; default diagram type; default template; check for updates (if enabled) |
| Appearance | Use system accent colour instead of Sindoor Vermilion (off); show brand motifs on empty states (on); welcome animation (on) |
| Canvas | Grid on/off, grid size (10/20/40), snap, smart guides, edge routing (orthogonal/straight/curved), handle size, default zoom, scroll = pan or zoom, invert trackpad zoom, show minimap, reduce motion (follows system), dark canvas on 10.12/10.13 |
| Code | Font, size, tab width, soft wrap, debounce (ms), auto-closing brackets, format on save, show layout-data block (folded/hidden) |
| Mermaid | Target Mermaid version (11.x / 12.x / 13.x beta); id strategy (counter / slug); prefer classic shape syntax; inline grid placements; default theme/look/layout for new diagrams ("site config", including "Alpana (base)"); write defaults into file; deterministic ids recommendation; header keyword style (`flowchart` vs `graph`) |
| Files | Default save format (.mmd / .mermaid); store canvas layout in file (Always / Ask / Never); sidecar `.layout.json`; line endings (keep / LF); autosave; encoding (UTF-8) |
| Export | Default PNG scale; background; include accTitle/accDescr in SVG; font embedding |
| Privacy | Load remote images in flowchart `img` shapes (off); open links on ⌘-click only after confirmation (on) |
| Advanced | Log level; reset all preferences; reveal logs in Finder |

Preferences are stored as JSON in `~/Library/Application Support/Alpana/preferences.json` (or `NSUserDefaults` through `objc2`), with schema version and migration. The Preferences window header shows the concentric-rings motif (Appendix F.5).

---

# 15. Non-functional requirements

## 15.1 Performance

| Metric | Target |
|---|---|
| Cold launch to gallery | < 1.0 s (Apple Silicon), < 2.0 s (2016 Intel) |
| Open a 500-node `.mmd` and show it | < 500 ms including auto-layout |
| Parse 50,000-character source | < 50 ms |
| Canvas edit → code updated | < 50 ms |
| Code edit → canvas updated (after debounce) | < 200 ms for 500 elements |
| Auto-arrange 2,000 nodes | < 2 s, cancellable, off the UI thread |
| Memory | < 300 MB for a 5,000-element diagram |
| Frame rate | §8.12 |

## 15.2 Reliability

- No data loss: autosave, crash-safe writes (write to a temp file in the same directory, `fsync`, atomic rename), keep the previous version.
- The app must never write a file it cannot re-open: after saving, re-read and parse the file in debug builds and assert the model is the same.
- Panics are caught at the event-loop boundary; the document state is saved to the autosave location and the user is told.

## 15.3 Accessibility (of the app)

- Full keyboard operation: every palette item can be inserted with the keyboard (Insert menu, palette search + Return), elements can be selected with Tab/⇧Tab in reading order, moved with arrows, connected with ⌥⌘-arrows.
- VoiceOver: expose the canvas as an accessibility container (through `objc2` `NSAccessibility` protocols) with one accessibility element per diagram element (role, label, "connected to …"). The code editor must be readable by VoiceOver.
- Respect Increase Contrast and Reduce Motion; minimum 4.5:1 contrast for UI text.
- Encourage diagram accessibility: when saving a diagram without `accTitle`/`accDescr`, show a dismissible tip (off after first dismissal).

## 15.4 Security and privacy

- Treat every opened file and pasted text as **untrusted**.
- Never execute JavaScript from diagrams. `click … callback`/`call` statements are kept as data and shown as "callback: name" in the inspector; they do nothing on the canvas.
- Links (`click … href`, kanban tickets, sequence menus, C4 `$link`) open only on ⌘-click, after a confirmation that shows the full URL, and only for `http`, `https` and `mailto` schemes.
- No network access by default. Remote images (`img:` shapes) are not fetched unless the user enables it; icon packs are bundled offline.
- The optional Preview web view runs with no network, no file access, and `securityLevel: 'strict'`.
- Parsers must be robust against hostile input: fuzz them (`cargo-fuzz`) and cap recursion depth (1,000) and input size (10 MB hard limit, with a warning above Mermaid's 50,000-character default).
- No telemetry or analytics.

## 15.5 Localisation

- All UI strings in Fluent (`fluent-rs`) resource files; English first. Mermaid keywords are never translated. Layout must allow 30 % longer strings. The product name "Alpana" is never translated; the Bengali form আলপনা is used only where Appendix F.1 allows.

## 15.6 Code quality

- `cargo clippy -- -D warnings`, `cargo fmt --check`, `cargo deny` (licences and advisories) in CI.
- No `unsafe` outside `alp-app`'s `objc2` integration module; every `unsafe` block has a `// SAFETY:` comment.
- Public functions in library crates have doc comments; each diagram file (one `.rs` per type, ADR-0007) has a `//!` header linking the official docs page and listing supported/unsupported features.

---

# 16. Testing strategy and acceptance criteria

## 16.1 Test layers

| Layer | What | Tooling |
|---|---|---|
| Unit | Lexers, parsers, serializers, layout algorithms, theme colour derivation, geometry | `cargo test`, `proptest` |
| Round-trip | For every corpus file: `parse → serialize → parse` gives an equal model; `parse → minimal edit → parse` matches expected model; unchanged documents save **byte-identical** | `alp-testkit` |
| Snapshot | Canonical serializer output and `Scene` output for each corpus file | `insta` |
| Oracle | Every serializer output (and every edited corpus file) is rendered by the official `mmdc` (pinned: `@mermaid-js/mermaid-cli` 12.2.0 with Mermaid overridden to 12.3.0, in `tools/oracle/`) in CI; it must exit 0 with no error SVG | Node + `@mermaid-js/mermaid-cli` in CI only |
| Visual | Canvas SVG export vs reference images for the gallery examples (perceptual diff threshold) | `resvg` + image diff |
| UI | Scripted interaction tests: drop, connect, rename, undo, tab switch, paste-code, open file | egui test harness (`egui_kittest`) |
| Brand | Colour-token contrast (WCAG AA) in light and dark; "Alpana (base)" preset contrast; no placeholder product names in strings; icon files present in every required size | Unit tests + CI grep |
| Performance | Benchmarks for §15.1 targets; CI fails on > 15 % regression | `criterion` |
| Fuzz | Parsers and the layout-metadata decoder | `cargo-fuzz` |
| OS | Static `minos` check of both slices on every CI run (arm64 11.0, x86_64 10.12); launch + open + save smoke test on macOS 10.12 (x86_64), 10.15, 12, latest (arm64) as a manual release gate | GitHub Actions hosted runners (arm64 and Intel) plus manual machines |

## 16.2 Test corpus

- `corpus/<diagram-type>/` contains **every code example from that type's official documentation page** (extract them with a script from the docs site source, `packages/mermaid/src/docs/syntax/*.md` in the mermaid GitHub repository), plus hand-written edge cases (comments everywhere, CRLF, BOM, unicode, entity codes, frontmatter + directives, very long labels, deeply nested containers, maximum sizes).
- Each kind with a parser has a reviewed text snapshot of the corpus model summaries (`<kind>/snapshots/*.txt`, rewritten with `ALPANA_UPDATE_SNAPSHOTS=1`) and a `corpus/<kind>/INVALID` file: one `file<TAB>diagnostic-code` line per document that Mermaid 12.3 rejects. One suite per registry kind (`alp-sync/tests/conformance.rs`, `oracle_kinds.rs`) checks acceptance 2–4 for every kind with a parser.

## 16.3 Acceptance criteria (release gate)

1. All 33 diagram types: create from gallery; add, connect/arrange, edit, delete elements on the canvas; see correct code in the Mermaid Code tab; paste each official example and see it on the canvas; save and reopen with layout kept.
2. 100 % of corpus files parse without errors (valid ones) and produce the expected diagnostics (invalid ones).
3. 100 % of serializer outputs render with `mmdc` without errors.
4. Unchanged documents re-save byte-identical; a single canvas edit changes only the affected lines (diff test).
5. Performance targets in §15.1 met on the reference machines.
6. The app launches, opens, edits and saves on macOS 10.12 (Intel) and on the latest macOS (Apple Silicon) from the same Universal binary.
7. Brand acceptance criteria in Appendix F.11 pass.
8. Zero known crash bugs; fuzzing runs 1 hour per parser without findings.

---

# 17. Milestones and delivery plan

Each milestone is a releasable increment with passing tests.

| # | Milestone | Scope | Exit criteria |
|---|---|---|---|
| M0 | Foundations | Workspace, CI (fmt, clippy, tests, `mmdc` oracle, static `minos` check), app shell named Alpana with native menu bar and the kolam app icon, document windows, open/save of plain text, preferences skeleton, ADRs 0001–0006 | Opens/saves `.mmd` text on the latest macOS from a Universal binary whose slices declare minimum 10.12 (x86_64) and 11.0 (arm64); icon shows in Dock and Finder. The run on a real 10.12 machine is a manual release gate (ADR-0002) |
| M1 | Infinite canvas core | Camera, pan/zoom (trackpad + mouse), R-tree culling, selection, move/resize, undo/redo, grid/snap/guides, minimap, Scene renderer, SVG export | 5,000 dummy shapes at 60 fps |
| M2 | Mermaid common + Code tab | Preamble parser (frontmatter, directives, comments, acc), CST infrastructure, code editor with highlighting, diagnostics, debounce, type detection, layout-metadata block | Corpus preambles round-trip byte-identical |
| M3 | Flowchart end-to-end | Full flowchart (§12.1) parser/serializer/palette/inspector/canvas, layered auto-layout, minimal-edit sync engine, themes `default` + `redux-color`, looks classic/neo | Primary journey §2.3 and §2.4 pass; all flowchart docs examples pass oracle |
| M4 | FreeGraph family | Grid Layout, Swimlanes, Agentflow, Class, State, ER, Requirement, Use Case, Block | Acceptance 1–4 for these types |
| M5 | Structured family | Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling, Packet | Same |
| M6 | Hierarchy + DataChart | Mindmap, Treemap, TreeView, Ishikawa, Pie, XY, Sankey, Radar, Quadrant, Venn, Wardley, Cynefin | Same |
| M7 | Architecture + C4 | Architecture (ports, align), C4 (all five levels, statement-order sync) | Same |
| M8 | Polish | All themes, hand-drawn look, PNG/PDF export, Markdown multi-block files, Code tab preview pane (deferred to M9, ADR-0022), accessibility, localisation scaffold, onboarding, **Alpana brand** (kolam icon refinements, document icon, wordmarks, motifs, colour tokens, About/welcome screens, "Alpana" theme preset — Appendix F) | Full acceptance §16.3 and brand acceptance F.11 |
| M9 | Release | Signing, notarization, DMG, docs, release notes | Notarized Universal DMG |

## 17.1 Suggested order inside each diagram type (for the AI assistant)

1. Write the corpus for the type from the official docs page.
2. Lexer + parser + model → all valid corpus files parse; invalid ones give good diagnostics.
3. Canonical serializer → round-trip tests pass; `mmdc` oracle passes.
4. CST span map + minimal edits for each command.
5. Scene builder (rendering) + auto-layout.
6. Palette + canvas interactions + inspector schema.
7. UI tests for the type's key interactions.

## 17.2 Definition of done (per feature)

Code + tests + docs comment + corpus entries + no clippy warnings + `mmdc` oracle green + manually checked on 10.12 and latest macOS for anything touching the OS layer.

## 17.3 Out of scope until after v1

Collaboration, cloud sync, plug-in API for third-party diagram types, AI-assisted diagram generation, import from other tools (draw.io, Whimsical, PlantUML), the unlisted `railroad` config key seen in Mermaid's schema (a future diagram type).

## 17.4 Keeping up with Mermaid

Mermaid adds diagram types and syntax often (the docs already show a **v13 beta**). Each diagram module stores a `since` table and a `supported_mermaid` range. A scheduled CI job MAY diff the official docs' sidebar against the registry and open an issue when a new diagram type or syntax page appears.

---

# 18. Risks and open questions

| # | Risk / question | Mitigation / proposal |
|---|---|---|
| R1 | macOS 10.12 support in the Rust GUI ecosystem may break as crates drop older systems | Pin versions; static `minos` check in CI plus a manual 10.12 smoke test before release; ADR documenting pinned versions; fallback plan to a thin `objc2`-AppKit shell if `winit`/`eframe` drop 10.12 |
| R2 | Canvas rendering will never be pixel-identical to Mermaid | Set expectations in the UI ("canvas preview"); optional official Code tab preview pane (deferred to M9, ADR-0022); oracle tests ensure the exported code is valid |
| R3 | Positions are not part of Mermaid, so other tools ignore the user's layout | Layout-metadata comment; Grid Layout and Block types for diagrams where placement must survive in any renderer; C4 statement-order sync |
| R4 | Beta syntaxes (`-beta` keywords) may change incompatibly | Version-aware serializer; per-type `since`/`until` tables; corpus refresh job |
| R5 | ZenUML is an external plug-in not available on every host (the pinned `mmdc` registers it) | Inspector note; offer "Convert to sequenceDiagram" (MAY) |
| R6 | Minimal-edit engine complexity | Assert-and-fallback strategy (§10.3); round-trip tests on every corpus file |
| R7 | Large diagrams exceed Mermaid's `maxTextSize`/`maxEdges` defaults | Warnings in the status bar and Problems panel |
| R8 | Fine kolam line work can blur at small icon sizes | Simplified 2-stroke artwork for ≤ 64 px (F.6); check in Finder list view and Spotlight |
| Q1 | Product name **Alpana** and icon concept (Hrudaya Kamalam kolam) decided (§1.4, F.6). Still open: trademark and app-name availability (Mac App Store, existing apps or companies called "Alpana"), domain, bundle identifier | Run a trademark/App Store name search before M9 |
| Q2 | Mac App Store distribution (sandbox required) or direct download only? | Spec supports both; decide before M9 |
| Q3 | Should Grid Layout default its base type to Flowchart? | Proposed yes; confirm with users |

---

# Appendix A — Flowchart shape catalogue

Shapes for `id@{ shape: <name> }` (Mermaid 11.3+), as listed in the flowchart docs. Every short name **and** alias MUST be accepted by the parser. The serializer writes the short name (or the classic bracket syntax when one exists and the preference "Prefer classic shape syntax" is on).

| Semantic name | Shape | Short name | Aliases | Classic syntax |
|---|---|---|---|---|
| Process | Rectangle | `rect` | `proc`, `process`, `rectangle` | `id[Text]` |
| Event | Rounded rectangle | `rounded` | `event` | `id(Text)` |
| Terminal point | Stadium | `stadium` | `pill`, `terminal` | `id([Text])` |
| Subprocess | Framed rectangle | `fr-rect` | `framed-rectangle`, `subproc`, `subprocess`, `subroutine` | `id[[Text]]` |
| Database | Cylinder | `cyl` | `cylinder`, `database`, `db` | `id[(Text)]` |
| Start | Circle | `circle` | `circ` | `id((Text))` |
| Odd | Odd (asymmetric) | `odd` | — | `id>Text]` |
| Decision | Diamond | `diam` | `decision`, `diamond`, `question` | `id{Text}` |
| Prepare conditional | Hexagon | `hex` | `hexagon`, `prepare` | `id{{Text}}` |
| Data input/output | Lean right | `lean-r` | `in-out`, `lean-right` | `id[/Text/]` |
| Data output/input | Lean left | `lean-l` | `lean-left`, `out-in` | `id[\Text\]` |
| Priority action | Trapezoid base bottom | `trap-b` | `priority`, `trapezoid`, `trapezoid-bottom` | `id[/Text\]` |
| Manual operation | Trapezoid base top | `trap-t` | `inv-trapezoid`, `manual`, `trapezoid-top` | `id[\Text/]` |
| Stop | Double circle | `dbl-circ` | `double-circle` | `id(((Text)))` |
| Text block | Text block | `text` | — | — |
| Card | Notched rectangle | `notch-rect` | `card`, `notched-rectangle` | — |
| Lined/shaded process | Lined rectangle | `lin-rect` | `lin-proc`, `lined-process`, `lined-rectangle`, `shaded-process` | — |
| Start (small) | Small circle | `sm-circ` | `small-circle`, `start` | — |
| Stop (framed) | Framed circle | `fr-circ` | `framed-circle`, `stop` | — |
| Fork/Join | Filled rectangle | `fork` | `join` | — |
| Collate | Hourglass | `hourglass` | `collate` | — |
| Comment | Curly brace (left) | `brace` | `brace-l`, `comment` | — |
| Comment right | Curly brace (right) | `brace-r` | — | — |
| Comment both sides | Curly braces | `braces` | — | — |
| Com link | Lightning bolt | `bolt` | `com-link`, `lightning-bolt` | — |
| Document | Document | `doc` | `document` | — |
| Delay | Half-rounded rectangle | `delay` | `half-rounded-rectangle` | — |
| Direct access storage | Horizontal cylinder | `h-cyl` | `das`, `horizontal-cylinder` | — |
| Disk storage | Lined cylinder | `lin-cyl` | `disk`, `lined-cylinder` | — |
| Display | Curved trapezoid | `curv-trap` | `curved-trapezoid`, `display` | — |
| Divided process | Divided rectangle | `div-rect` | `div-proc`, `divided-process`, `divided-rectangle` | — |
| Extract | Triangle | `tri` | `extract`, `triangle` | — |
| Internal storage | Window pane | `win-pane` | `internal-storage`, `window-pane` | — |
| Junction | Filled circle | `f-circ` | `filled-circle`, `junction` | — |
| Lined document | Lined document | `lin-doc` | `lined-document` | — |
| Loop limit | Trapezoidal pentagon | `notch-pent` | `loop-limit`, `notched-pentagon` | — |
| Manual file | Flipped triangle | `flip-tri` | `flipped-triangle`, `manual-file` | — |
| Manual input | Sloped rectangle | `sl-rect` | `manual-input`, `sloped-rectangle` | — |
| Multi-document | Stacked document | `docs` | `documents`, `st-doc`, `stacked-document` | — |
| Multi-process | Stacked rectangle | `st-rect` | `processes`, `procs`, `stacked-rectangle` | — |
| Paper tape | Flag | `flag` | `paper-tape` | — |
| Stored data | Bow-tie rectangle | `bow-rect` | `bow-tie-rectangle`, `stored-data` | — |
| Summary | Crossed circle | `cross-circ` | `crossed-circle`, `summary` | — |
| Tagged document | Tagged document | `tag-doc` | `tagged-document` | — |
| Tagged process | Tagged rectangle | `tag-rect` | `tag-proc`, `tagged-process`, `tagged-rectangle` | — |
| Data store | Data store (top and bottom border) | `datastore` | `data-store` | — |
| Bang | Bang | `bang` | — | — |
| Cloud | Cloud | `cloud` | — | — |
| Browser | Browser window | `browser` | — | — |
| Bucket | Object storage bucket | `bucket` | — | — |
| Console | Terminal window | `console` | — | — |
| Folder | Folder | `folder` | `directory` | — |
| Person | Person (round head, rounded body) | `person` | — | — |
| *Special* | Icon | `icon:` key | — | `@{ icon: "fa:user", form, label, pos, h }` |
| *Special* | Image | `img:` key | — | `@{ img: "url", label, pos, w, h, constraint }` |

Agentflow aliases on top of these: `task` → `rounded`, `tool` → `fr-rect` (subroutine), `input` → `lean-r`, `decision` → `diam`, `refdoc` → `lin-doc`, `action` → `hex`.

---

# Appendix B — Edge / arrow catalogues

## B.1 Flowchart (also Swimlane, Agentflow, Grid Layout, Block)

| Syntax | Meaning |
|---|---|
| `A --> B` | Arrow |
| `A --- B` | Open line |
| `A -- text --> B` / `A -->\|text\| B` | Arrow with label |
| `A -- text --- B` / `A ---\|text\| B` | Line with label |
| `A -.-> B` / `A -. text .-> B` | Dotted arrow (with label) |
| `A -.- B` | Dotted line |
| `A ==> B` / `A == text ==> B` | Thick arrow (with label) |
| `A === B` | Thick line |
| `A ~~~ B` | Invisible link (layout only) |
| `A --o B` / `A --x B` | Circle end / cross end |
| `A <--> B`, `A o--o B`, `A x--x B` | Bidirectional |
| `A e1@--> B` | Edge with id `e1` |
| `A --> B --> C`, `A & B --> C & D` | Chaining / fan-out-in |

Minimum length (extra characters add ranks):

| Length | 1 | 2 | 3 |
|---|---|---|---|
| Normal | `---` | `----` | `-----` |
| Normal with arrow | `-->` | `--->` | `---->` |
| Thick | `===` | `====` | `=====` |
| Thick with arrow | `==>` | `===>` | `====>` |
| Dotted | `-.-` | `-..-` | `-...-` |
| Dotted with arrow | `-.->` | `-..->` | `-...->` |

Agentflow semantics: `-->` sequence, `-.-` reference, `--x` failure.

## B.2 Sequence diagram

| Syntax | Meaning |
|---|---|
| `->` / `-->` | Solid / dotted line, no arrowhead |
| `->>` / `-->>` | Solid / dotted line with arrowhead |
| `<<->>` / `<<-->>` | Solid / dotted, arrowheads both ends (v11+) |
| `-x` / `--x` | Solid / dotted with cross |
| `-)` / `--)` | Solid / dotted with open (async) arrow |
| `-\|\` `--\|\` `-\|/` `--\|/` | Half arrowheads (top / bottom), solid / dotted (v11.12.3+) |
| `/\|-` `/\|--` `\\|-` `\\|--` | Reverse half arrowheads (v11.12.3+) |
| `-\\` `--\\` `-//` `--//` `//-` `//--` `\\-` `\\--` | Stick half arrowheads, characters doubled (v11.12.3+) |
| `A->>()B`, `A()->>B`, `A()->>()B` | Central lifeline connections (v11.12.3+) |
| `A->>+B`, `B-->>-A` | Activate / deactivate shorthand |

## B.3 Class diagram

| Syntax | Meaning |
|---|---|
| `<\|--` / `--\|>` | Inheritance |
| `*--` / `--*` | Composition |
| `o--` / `--o` | Aggregation |
| `-->` / `<--` | Association |
| `--` | Link (solid) |
| `..>` / `<..` | Dependency |
| `..\|>` / `<\|..` | Realization |
| `..` | Link (dashed) |
| `<\|--\|>`, `*--*`, `o--o`, `<-->`, `<..>` … | Two-way relations: `[type][link][type]` with type ∈ `<\|`, `*`, `o`, `>`, `<`, `\|>` and link ∈ `--`, `..` |
| `()--` / `--()` | Lollipop interface |
| `A "1" --> "*" B : label` | Cardinality and label |

## B.4 Entity Relationship

| Left | Right | Meaning |
|---|---|---|
| `\|o` | `o\|` | Zero or one |
| `\|\|` | `\|\|` | Exactly one |
| `}o` | `o{` | Zero or more |
| `}\|` | `\|{` | One or more |

Line: `--` identifying (solid), `..` non-identifying (dashed). Word forms: see §12.7.

## B.5 Use Case

`-->`, `<--`, `--`, `--o`, `o--`, `--x`, `x--` (associations); `A -- "label" --> B`; `A ..> : include B`; `A ..> : extend B`; `A --|> B` (generalization); `A ---> B` (longer).

## B.6 Other diagram-specific connectors

| Type | Connectors |
|---|---|
| State | `-->` with optional `: label`; `--` concurrency separator (not an edge) |
| Requirement | `a - <type> -> b`, `b <- <type> - a` with type ∈ contains, copies, derives, satisfies, verifies, refines, traces |
| Architecture | `a:R -- L:b`, `a:R --> L:b`, `a:R <-- L:b`, `a:R <--> L:b`, `a{group}:B --> T:b{group}` |
| Wardley | `->`, `-->`, `-.->`, `+>`, `+<`, `+<>`, `+'label'>`, `; annotation`, `evolve`, trend `-.-` |
| Cynefin | `domain --> domain : "label"` |
| Event Modeling | `->> <frame number>` (explicit), inferred otherwise |
| C4 | `Rel`, `BiRel`, `Rel_U/Up`, `Rel_D/Down`, `Rel_L/Left`, `Rel_R/Right`, `Rel_Back`, `RelIndex` |
| GitGraph | `merge`, `cherry-pick` (implicit edges) |
| Gantt | `after <id …>`, `until <id>` (dependencies) |

---

# Appendix C — Keyboard shortcuts

| Action | Shortcut |
|---|---|
| New diagram (gallery) / New from clipboard | ⌘N / ⇧⌘N |
| Open / Save / Save As / Close | ⌘O / ⌘S / ⇧⌘S / ⌘W |
| Canvas / Mermaid Code tab | ⌘1 / ⌘2 |
| Toggle Split view | ⌘\\ |
| Copy Mermaid | ⌥⌘C |
| Undo / Redo | ⌘Z / ⇧⌘Z |
| Select / Hand / Shape / Connector / Text tool | V / H / S / C / T |
| Edit label | Return or double-click |
| Add child / sibling / promote (Hierarchy types) | Tab / Return / ⇧Tab |
| Insert connected node in direction | ⌥⌘ + arrow |
| Nudge 1 pt / 10 pt | Arrow / ⇧ + arrow |
| Duplicate | ⌘D |
| Group into container / Ungroup | ⌘G / ⇧⌘G |
| Surround with fragment (Sequence; deferred, Appendix G.1) | ⌥⌘L |
| Auto-arrange | ⇧⌘L |
| Zoom in / out / 100 % / fit / selection | ⌘+ / ⌘− / ⌘0 / ⇧⌘1 / ⇧⌘2 |
| Pan | Space + drag, two-finger scroll |
| Grid / Snap / Minimap | ⌘' / ⇧⌘' / ⇧⌘M |
| Palette / Inspector | ⌥⌘1 / ⌥⌘0 |
| Find / Find & replace | ⌘F / ⌥⌘F |
| Rename id | ⌘R |
| Format document | ⇧⌥F |
| Toggle comment | ⌘/ |
| Go to line | ⌘L |
| Quick fix | ⌘. |
| Next / previous problem | F8 / ⇧F8 |
| Problems panel | ⇧⌘E |
| Preferences | ⌘, |

---

# Appendix D — Official reference URLs

Base: `https://mermaid.js.org`. Implementers MUST read each page in full (including every example) before implementing the type. The Markdown sources are in the mermaid GitHub repository under `packages/mermaid/src/docs/`.

| Topic | Path |
|---|---|
| Configuration (frontmatter, precedence) | `/config/configuration.html` |
| Configuration schema (all keys) | `/config/schema-docs/config.html` (JSON schema: `/schemas/config.schema.json`) |
| Theming | `/config/theming.html` |
| Directives (deprecated) | `/config/directives.html` |
| Layouts / Layered layout | `/config/layouts.html`, `/config/layered.html` |
| Accessibility | `/config/accessibility.html` |
| Icons | `/config/icons.html` |
| Math | `/config/math.html` |
| Syntax reference overview | `/intro/syntax-reference.html` |
| Flowchart | `/syntax/flowchart.html` |
| Grid Layout | `/syntax/grid-layout.html` |
| Swimlanes | `/syntax/swimlanes.html` |
| Sequence | `/syntax/sequenceDiagram.html` |
| Class | `/syntax/classDiagram.html` |
| State | `/syntax/stateDiagram.html` |
| Entity Relationship | `/syntax/entityRelationshipDiagram.html` |
| User Journey | `/syntax/userJourney.html` |
| Gantt | `/syntax/gantt.html` |
| Pie | `/syntax/pie.html` |
| Quadrant | `/syntax/quadrantChart.html` |
| Requirement | `/syntax/requirementDiagram.html` |
| Use Case | `/syntax/usecase.html` |
| GitGraph | `/syntax/gitgraph.html` |
| C4 | `/syntax/c4.html` |
| Mindmap | `/syntax/mindmap.html` |
| Timeline | `/syntax/timeline.html` |
| ZenUML | `/syntax/zenuml.html` |
| Sankey | `/syntax/sankey.html` |
| XY Chart | `/syntax/xyChart.html` |
| Block | `/syntax/block.html` |
| Packet | `/syntax/packet.html` |
| Kanban | `/syntax/kanban.html` |
| Architecture | `/syntax/architecture.html` |
| Radar | `/syntax/radar.html` |
| Event Modeling | `/syntax/eventmodeling.html` |
| Treemap | `/syntax/treemap.html` |
| Venn | `/syntax/venn.html` |
| Ishikawa | `/syntax/ishikawa.html` |
| Wardley | `/syntax/wardley.html` |
| Cynefin | `/syntax/cynefin.html` |
| TreeView | `/syntax/treeView.html` |
| Agentflow (syntax + guide) | `/syntax/agentflow.html`, `/agentflow/` (learn pages, shapes, triggers, diagnostics, cheat sheet) |
| Live editor (manual checks) | `https://mermaid.live/edit` |
| CLI used as test oracle | `/config/mermaidCLI.html` |
| Brand background reading | Wikipedia "Alpana": `https://en.wikipedia.org/wiki/Alpana` |

---

# Appendix E — Layout-metadata format (JSON, before compression)

```json
{
  "$schema": "https://alpana.app/schemas/layout-v1.json",
  "v": 1,
  "app": "Alpana 1.0.0",
  "kind": "flowchart",
  "hash": "sha256 (hex) of the Mermaid text above the block, with the BOM removed and line endings normalised to LF",
  "camera": { "x": -120.0, "y": -80.0, "zoom": 1.0 },
  "pos": {
    "n1": [0, 0, 140, 48],
    "n2": [200, 0, 100, 100],
    "#edge:0": { "route": [[140, 24], [170, 24], [170, 50], [200, 50]], "labelT": 0.5 }
  },
  "collapsed": ["sg1"],
  "locked": ["n1"],
  "z": ["n2", "n1"]
}
```

Rules:

- Keys are Mermaid ids; elements without ids use `#<kind>:<ordinal>` (e.g. `#message:3`). Edges without an id use `from→to#k` (`k` = index among parallel edges between the same endpoints), so inserting another edge does not shift them.
- `pos` values are `[x, y, width, height]` in canvas points.
- `hash` lets the app tell whether the Mermaid text was edited outside the app; if it does not match, positions are still used for matching ids, and new elements are auto-laid out (§10.4).
- Optional `preset` (a string naming a document look, such as a vendor preset) and `style` (`{ "<key>": { "<property>": "<value>" } }`, canvas-only presentation such as an edge's `line: dotted`, interpreted by the diagram type) were added without a version bump: a reader that does not know them ignores them, and a file without them is valid. They never change the Mermaid text (ADR-0015).
- Unknown fields are ignored (forward compatibility). Version bumps need a migration in `alp-io`.
- Encoding in the file: `%% @alpana v1`, then base64 (deflate) lines prefixed with `%% `, then `%% @end`, as the **last** lines of the file (or of the fenced block in Markdown).

---

# Appendix F — Alpana brand and design language

## F.1 Name usage

| Item | Rule |
|---|---|
| Product name | **Alpana**, with a capital A, in every UI string, menu (the application menu is titled "Alpana"), bundle name (`Alpana.app`) and document. Never "ALPANA" except inside the icon/wordmark artwork |
| Native script | **আলপনা** (Bengali) appears with the Latin wordmark in the About window, welcome screen and DMG background only. It is not used in menus or dialogs |
| Pronunciation hint (About window) | "AAL-po-na" |
| Origin line (About window, welcome screen) | "Named after আলপনা (Alpana), the Bengali folk art of freehand white patterns painted with rice-flour paste on the floor." |
| Icon credit line (About window) | "Icon: Hrudaya Kamalam kolam — the lotus of the heart, a South Indian kolam." |
| Tagline (website, DMG, App Store) | Proposed: **"Freehand diagrams. Mermaid underneath."** Alternative: "Draw freely. Ship it as Mermaid." |
| Related traditions | Alpana (Bengal), kolam (South India) and rangoli (pan-Indian) are related but separate traditions. Do not describe Alpana as "a type of rangoli", and do not call the icon an Alpana. Name each correctly |

## F.2 Design principles taken from Alpana and kolam

1. **The freehand line.** Alpana and kolam are drawn freehand with fingertips or rice flour, without stencils. Brand illustrations are single, continuous, slightly irregular strokes with rounded ends. In the product, connectors are drawn as if traced (§7.9).
2. **White on earth.** The defining contrast is white rice-paste or rice-flour on a dark earthen floor. The app icon, the dark canvas and the "Rice on Earth" preset (§13.4) use this contrast.
3. **Growing from a centre.** Many designs grow outward from a central motif such as a lotus. The icon, gallery header and empty states use centred, radially symmetric compositions.
4. **The dot grid (pulli).** Kolams are drawn around a grid of dots. The canvas dot grid and the dots in the icon echo this.
5. **Borders and repetition.** A thin repeating band (F.5, "Creeper border") decorates brand surfaces: the top of the About window, the gallery header and the DMG.
6. **Restraint.** Alpana is a developer tool first. Decoration stays outside the working area (palette, canvas, inspector, code editor), except for the barely visible empty-canvas lotus (6 % opacity). The decoration disappears as soon as there is content.

## F.3 Colour palette

The palette uses the natural pigments associated with traditional floor art: rice-white on earth, with vermilion, turmeric, leaf and indigo accents.

| Token | Name | Hex | Use |
|---|---|---|---|
| `brand.rice` | Rice Paste | `#FBF8F1` | Light canvas background; line work on dark surfaces; icon kolam lines |
| `brand.ricePaper2` | Rice Paper (grid) | `#E6DFD0` | Light canvas grid dots, dividers |
| `brand.earth` | Earth Floor | `#2B2420` | Dark canvas background; icon background |
| `brand.earth2` | Clay | `#4A3F37` | Dark grid dots, dark panels |
| `brand.terracotta` | Terracotta | `#7A4A2E` | Secondary text on light brand surfaces, illustrations |
| `brand.vermilion` | Sindoor Vermilion | `#C8372D` | **Primary accent**: selection, focus rings, primary buttons, icon bindu (centre dot) |
| `brand.turmeric` | Turmeric | `#E3A21A` | Highlights, warnings (non-error), note colour in presets |
| `brand.marigold` | Marigold | `#D9822B` | Secondary accent in illustrations |
| `brand.leaf` | Banana Leaf | `#3E7B4F` | Success states (✓ Valid Mermaid) |
| `brand.indigo` | Indigo | `#2E3A87` | Links, information |

Rules:

- Errors keep the standard macOS system red so they are recognised at once. Vermilion is never used for errors, so it is not confused with them.
- All text/background pairs MUST meet WCAG AA (4.5:1 for body text, 3:1 for large text and UI glyphs). Automated contrast tests run on the token table.
- Define the tokens once in `alp-ui/src/theme/brand.rs` (generated from `resources/brand/tokens.json`) and use them through semantic tokens (`accent`, `canvasBg`, `gridDot`, `success`, …). No hard-coded hex values elsewhere.
- Values are proposals for the designer to refine. Changing a hex value must not need code changes outside the token file.
- Keep the brand palette for artwork, gallery categories and intentional diagram themes. Document controls follow the semantic mapping below.

## F.4 Light and dark appearance mapping

| Semantic token | Light | Dark |
|---|---|---|
| `canvasBg`, `editorBg` | `#FFFFFF` | `#191C21` |
| `panelBg`, `band` | `#FAFAFC` | `#22252B` |
| `gridDot` | `#E1E4ED` | `#333840` |
| `accent`, `canvasSelect`, `link` | `#495DB3` | `#A5B7FF` |
| `accentSoft` | `#EDF1FF` | `#293553` |
| `textPrimary` | `#1C222E` | `#EDF0F5` |
| `textSecondary` | `#545E6E` | `#BCC4D1` |
| `success` | `#205B4C` | `#ABE2D0` |
| `fillTeal` | `#E8F6F1` | `#1B3531` |
| `fillAmber` | `#FFF5E2` | `#392F21` |

Follow macOS appearance in Auto mode. A manual Light or Dark choice overrides Auto. Appendix F.3 remains the source for brand artwork.

## F.5 Motif library

Ship these as vector assets in `resources/brand/motifs/` (SVG source plus pre-tessellated meshes for the canvas). Each motif is drawn as continuous strokes with round caps and joins, with slight width variation (90–110 %) to suggest a hand-drawn line.

| Motif | Description | Where used |
|---|---|---|
| **Hrudaya Kamalam kolam (lotus of the heart)** | 8 interlaced lotus petals, each of 3 nested strokes, a central 8-petal flower, 8 pulli (dots) and a vermilion bindu — the app icon geometry (F.6) | App icon, About, welcome screen, empty canvas (faint), loading indicator |
| **Rice sheaf** | Stylised paddy stalks curving from a common base | Gallery category "Planning" illustration, DMG |
| **Concentric rings** | 3 rings with a dotted ring between them | Splash, Preferences header |
| **Creeper border** | Repeating band of leaf and curl units (unit 24 pt wide) | Top of About window, gallery header, DMG background |
| **Dot chain** | Evenly spaced dots following a curve | Progress indicator for long auto-layouts |

**Cultural rules (MUST):**

- Use only **nature and geometric** motifs (lotus, leaves, paddy, creepers, rings, dots). Do **not** use images of deities, religious ritual objects, footprints, or any political party symbol in the app UI, icon or marketing.
- All motif artwork must be **original** (generated or drawn for Alpana), not traced from photos of a particular artist's work.
- Motifs are decoration only. They never carry meaning in the UI (for example, no motif-based icons for commands), so nobody needs to know them to use the app.

## F.6 App icon — Hrudaya Kamalam kolam

**Concept:** the app icon is a **Hrudaya Kamalam kolam** ("lotus of the heart"), a traditional South Indian kolam drawn in rice flour on the threshold. Its interlaced lines form an eight-petalled lotus around a central flower. Lines that cross, weave and connect are also a picture of what the app does: it connects nodes into one drawing. The icon pairs this South Indian kolam with the Bengali Alpana name and palette. Both are floor-art traditions of white freehand lines on earth.

**Delivered artwork** (folder `resources/brand/icon/`):

| File | Purpose |
|---|---|
| `AppIcon.svg` | Vector master, macOS 11+ rounded-square template (824 pt shape in a 1024 pt canvas) |
| `AppIcon-legacy.svg` | Vector master, circular badge for macOS 10.12–10.15 |
| `AppIcon-small.svg` | Simplified 2-stroke version for 16–64 px |
| `AppIcon.iconset/`, `AppIcon-legacy.iconset/` | All 10 PNG sizes (16, 32, 128, 256, 512 at 1x and 2x) |
| `AppIcon.icns`, `AppIcon-legacy.icns` | Ready-made icon files (generated with Pillow). For release builds, regenerate on a Mac with `iconutil -c icns AppIcon.iconset` |
| `AppIcon-1024.png`, `AppIcon-preview.png` | Marketing master and a preview sheet (sizes, light/dark Dock) |
| `source/kolam.py`, `source/build_icons.py` | Parametric generator (Python + pycairo + Pillow + NumPy). `python3 build_icons.py` rebuilds everything |

**Construction** (all values in the 1024 pt grid, centre at 512, 512):

- **Background:** Earth Floor radial gradient (`#47392F` at the centre to `#1F1916` at the edge), with fine earth grain at ≥ 256 px and a soft drop shadow (macOS 11+ variant only). macOS 11+ shape: 824 × 824 pt rounded square at (100, 100), corner radius 185. Legacy shape: circle of radius 440.
- **Kolam:** 8 lotus petals at 45° intervals, starting at 12 o'clock. Each petal is 3 nested lens shapes made of circular arcs (tip radii 392 / 330 / 268; base radii 66 / 96 / 126; half-widths 98 / 74 / 50). The petals overlap their neighbours so the lines interlace like a kolam. Strokes are 11 pt, round caps, Rice Paste `#FBF8F1`, with a powdery rice-flour texture at ≥ 256 px.
- **Centre:** a cleared disc (radius 64) holding a small 8-petal flower (petals between the main petals) and the **bindu**, a Sindoor Vermilion `#C8372D` dot (radius 15).
- **Pulli (dots):** 8 rice-white dots (radius 9.5) on a ring of radius 345, between the petal tips, as in dot-grid kolams.
- **Small sizes (≤ 64 px):** 2 nested strokes at 30 pt, no texture, no pulli, a larger bindu (radius 36), so the icon stays legible in Finder list view, Spotlight and the menu bar.

**Rules:**

- `xtask bundle` uses `AppIcon.icns` (through `CFBundleIconFile`) for macOS 11+ on every macOS version; `AppIcon-legacy.icns` stays in the repository but is not bundled (ADR-0006).
- The geometry is generated by code, not traced from any photograph, so it is original artwork (F.5). Any later hand-refined version by an illustrator must keep the 8-petal interlaced structure, the vermilion bindu and the white-on-earth palette.
- **Document icon** (`.mmd`, `.mermaid`): a rice-paper page with the small kolam (`AppIcon-small.svg`) in the lower right corner and the label "MMD". To be produced from the same generator.
- The welcome-screen and loading animations (F.8) trace the same kolam petal by petal, so the icon and the motion match.

## F.7 Typography

- **UI:** the macOS system font (San Francisco, or Helvetica Neue / Lucida Grande on systems where SF is missing). Do not replace UI fonts.
- **Wordmark:** custom lettering of "Alpana", with rounded terminals that echo a fingertip stroke, delivered as vector paths. No font is needed at runtime.
- **Bengali text (আলপনা):** there is **no Bengali wordmark**; the wordmark is Latin only (owner decision, 2026-12-14). The Bengali form appears only as text in the origin line, drawn with the system Bengali font (Bangla Sangam MN / Bangla MN ship with macOS).
- **Diagrams:** keep Mermaid's default font (`"trebuchet ms", verdana, arial, sans-serif`) unless the user changes it, so the canvas matches other Mermaid renderers.

## F.8 Motion

| Moment | Animation | Duration |
|---|---|---|
| New connector | Stroke reveal from source to target ("fingertip trace") | 180 ms |
| Connection handles appear | Bloom, scale 0.6 → 1.0 and fade in | 120 ms |
| Loading / long parse / auto-layout | Kolam traced petal by petal in a loop, or the dot chain filling | Loop 1.2 s |
| Welcome screen | Kolam drawn once (pulli dots first, then petals, then bindu), then the wordmark fades in | 900 ms total, skippable with any key |

All motion is turned off when "Reduce motion" is on. No sound effects.

## F.9 Voice and copy

- Clear, friendly and short, written for developers. Use the name sparingly: "Alpana saved order-flow.mmd", not ornate phrases.
- Do not use exoticising or spiritual language in marketing (no "mystical", "ancient secret", and so on). Describe the inspiration as it is: living South Asian folk arts of freehand patterns.
- The About window has a short paragraph on the inspiration (Alpana for the name, Hrudaya Kamalam kolam for the icon) and a link to further reading.

## F.10 Brand assets in the repository

```
resources/brand/
├─ icon/            AppIcon.icns, AppIcon-legacy.icns, AppIcon*.svg, iconsets, DocumentIcon.icns,
│                   generator (kolam.py, build_icons.py)
├─ wordmark/        alpana-latin-light.svg, alpana-latin-dark.svg
├─ motifs/          kolam-lotus.svg, rice-sheaf.svg, rings.svg, creeper-border.svg, dot-chain.svg
├─ illustrations/   gallery-header.svg, empty-canvas-kolam.svg, welcome.svg
├─ dmg/             background.png (1x/2x)
├─ tokens.json      the colour tokens of F.3/F.4 (source of truth; brand.rs generated from it)
└─ LICENSE.md       credit and licence for every asset
```

## F.11 Brand acceptance criteria

1. The app, bundle, menus, About window, DMG and documentation all say "Alpana". No placeholder names remain (CI grep check).
2. The Dock, Finder, Launchpad, ⌘-Tab switcher and Get Info show the kolam icon at every size, on macOS 10.12 (legacy variant if chosen) and the latest macOS.
3. The About window shows the Latin wordmark, the origin line, the icon credit line and the link to further reading.
4. Every colour in the UI comes from the semantic tokens; contrast tests pass in light and dark.
5. Exported Mermaid and SVG/PNG/PDF contain **no** brand decoration, unless the user applied the "Alpana" theme preset. Even then, the file only contains standard Mermaid `theme: base` + `themeVariables`.
6. The motif and icon artwork is original and its licence is recorded. It contains no religious or political symbols.
7. The origin line's Bengali text renders correctly on macOS 12 and the latest macOS.

---

# Appendix G — Implementation notes and deviations from v1.1

This appendix is updated at the end of every milestone. Where it disagrees with an earlier section, **this appendix and the ADRs win**, and the earlier section has been edited to match.

## G.1 Decisions that refine the spec

| Topic | Decision | Where recorded |
|---|---|---|
| UI toolkit, `unsafe` | egui/eframe on glow. `unsafe` only in `alp-app/src/macos.rs` (objc2). Finder `application:openFiles:` is added to winit's delegate from an `NSApplicationWillFinishLaunching` observer, because AppKit sends it before `applicationDidFinishLaunching:` | ADR-0001 |
| Minimum macOS, CI | Slices declare 10.12 (x86_64) and 11.0 (arm64), checked statically by `cargo xtask check-minos`. No hosted runner runs 10.12, so the smoke test is a manual release gate. CI is GitHub Actions on hosted macOS | ADR-0002 (§3.1, §16.6, R1, G6, M0) |
| Layout identity | Edges without an id use layout key `from→to#k`; the layout hash covers the BOM-stripped, LF-normalised text above the block | ADR-0003, Appendix E |
| `DiagramKind`, commands, undo | `plan_edits` added to the trait; `ModelCommand` plus `LayoutCommand`; undo entries hold inverse text edits plus the inverse sidecar change | ADR-0004 (§5.3, §5.5) |
| CST | Token stream plus statement-node arena with leading trivia; no `rowan` | ADR-0005 (§10.3) |
| App icon | The rounded-square icon is used on every macOS version; the legacy circular icon is not bundled | ADR-0006 (F.6) |
| Diagram modules | One `.rs` file per diagram type, registered with one `register_kinds!` line. `DiagramTypeId` is a `&'static str` newtype. Per-type README becomes the file's `//!` header | ADR-0007 (§4.2, §5.3) |
| Oracle pin | `@mermaid-js/mermaid-cli` 12.2.0 with Mermaid overridden to 12.3.0 (`tools/oracle/`); tests skip locally if it is missing, and `ALPANA_REQUIRE_ORACLE=1` makes that a failure | §16.1 |
| Label quoting | Labels are quoted only when required (§10.2). The §2.3 journey example is illustrative, not a byte-exact contract | §2.3, §10.2 |
| New flowchart edges | Inserted after the last edge statement so `linkStyle` indexes stay valid | §10.3 |
| Code editor | `CodeEditor` wraps `egui::TextEdit` with a token-driven layouter. The `%% @alpana` block lives outside the text buffer and is shown as one folded line | §9.1 |

| Analysis pipeline | One pure `analyze(body) -> Analysis` (preamble, detection, config, diagnostics, highlight) on a debounced, generation-numbered worker; the layout block is kept as a verbatim tail so an unedited document saves byte-identical | ADR-0008 (§4.4, §9.5) |
| Registry metadata | The trait gained `keywords`, `synonyms`, `defaults`, `since`, `docs_url`, `grid_capable` and `parse`; the 33 kinds exist as metadata-only files, so detection works for every type before any parser does | ADR-0007 (§5.3, §9.6) |
| Frontmatter YAML errors | Unreadable frontmatter YAML is a warning, not an error | ADR-0008 (§6.2) |
| Commands, engine, layout | One `ModelCommand` enum for all types; `DocumentEngine` applies a command to a clone, asks the kind for `plan_edits`, re-parses and compares canonical text, else regenerates the body. `alp-layout` is a layered engine with `u64` ids and no dependency on `alp-core`; it uses barycentric coordinate assignment with an exact separation projection, not Brandes-Köpf, and straight/polyline routing (orthogonal routing and Brandes-Köpf move to M4) | ADR-0009 (§5.5, §10.3, §10.5) |
| Flowchart serializer order | Per scope: `direction`, node declarations, nested subgraphs, edges, edge metadata; then `classDef`, `class`, `style`, `linkStyle`, `click`, passthrough. Nodes that only appear as edge ends are not declared separately; icon and image nodes are written without `shape:` | ADR-0009 (§10.2, §12.1) |
| Flowchart minimal edits | Label, shape, id (all mentions), edge label/line/markers/length, subgraph title, diagram direction, add node/subgraph, connect, reconnect and remove are minimal text edits. Reparent, batches, chained statements, comma lists and subgraph removal fall back to canonical regeneration of the body | ADR-0009 (§10.3) |
| Brand tokens | `resources/brand/tokens.json` is the only place with colour values; spec values that fail WCAG AA are kept and recorded as documented exceptions | `alp-ui/src/theme/tests.rs` (F.3) |
| Shared graph-like grammar | The Flowchart engine moved into the `alp-graphlike` crate, parameterised by a `Dialect`; Flowchart, Swimlanes and Agentflow are dialects. It cannot live in `alp-mermaid-common` because it implements `alp-core`'s `DiagramModel` and `alp-core` already depends on `alp-mermaid-common` | ADR-0010 (§4.1, §4.2) |
| New contracts | `ModelCommand::Reorder`, `DiagramKind::{placement_command, derived_geometry, icon_scene}`, `ParseInput::base` and `plan_check::checked_plan` (a planner whose plan does not hold returns `None` instead of reaching the engine's debug panic) | ADR-0010 (§5.3, §5.5) |
| Grid Layout | A wrapper kind: it parses with its base kind (Flowchart or Agentflow editable through inline `@{ row, column }`; other bases drawn read-only from `config.grid.placements`) and routes with the free orthogonal router | ADR-0010 (§12.2) |
| Layout defaults | Orthogonal edge routing is the default. Brandes–Köpf coordinates exist and are opt-in (Use Case uses them): with clusters they can place an edge inside a cluster box. Route ends snap to the real shape outline | ADR-0011 (§10.5) |
| Kind folders | Class, State, ER, Use Case and Block are a `<kind>.rs` file plus a private `<kind>/` folder (each exceeds about 1,500 lines) | ADR-0007 |
| Structured canvas | `DiagramKind::{slot_command, slot_indicator, element_behaviour}`, `CanvasAction::Connect { at }`, `ChangeReport::refused` and cross-container `Reorder`. All nine Structured kinds use derived geometry, so the sidecar stores only the camera | ADR-0012 (§5.3–§5.5, §5.7) |
| Structured kind folders | Sequence, ZenUML, GitGraph, Gantt, Timeline, Journey, Kanban, Event Modeling and Packet are each a `<kind>.rs` file plus a private `<kind>/` folder. Shared drawing is in `alp-render::{lifeline, bands, mermaid_theme}`, shared parsing helpers in `alp-mermaid-common::{indent, meta}` | ADR-0007, M5_PLAN §3 |
| Gantt refusal | Dragging a bar whose start is `after X` (or follows the previous task) is refused with a reason; there is no "Convert to a fixed start date?" dialog | ADR-0012 (§12.9) |
| GitGraph connectors | A `connector` property (`merge` or `cherry-pick`) set from the palette connectors replaces the ⌥-drag cherry-pick | §12.14 |
| UI direction | CR-011 replaces the former threshold band and pigment controls for the document editor | docs/UI_DIRECTION.md (§7.3, §7.9) |
| Deferred, M5 kinds | Sequence: a box inside a fragment, palette items for `autonumber`, `title`, `link` and `create`/`destroy`, "Surround with" (⌥⌘L), moving a branch on its own, moving the message after a `create`/`destroy`, math and markdown in text, `mirrorActors`/`wrap`/other layout keys. ZenUML: re-nesting by drag into a call without a block, assignment-type editing, markdown in comments, comment elements, `group`/`ref`/dividers, stereotype and width fields, several statements on a line, `{` on the next line, activation bars for calls without a block, moving head participants by drag. GitGraph: drag-to-empty creates a branch, lane reorder by drag, rotated labels, per-branch theme variables. Gantt: date picker, live today line, `click` through the canvas, ids outside `[\w-]`. Timeline: styling and `Connect`. Journey: editing `accTitle`/`accDescr` and styling through the canvas. Kanban: `:::class`, `::icon(…)`, the `)`, `))`, `-)` and `(-` openers, markdown strings, multi-line titles, nested block metadata. Event Modeling: a code editor for data blocks, dragging a frame to another lane, editing `entity`, `note` and `gwt` on the canvas. Packet: none beyond the hit-target gap below | each kind's `//!` header |
| Other Shapes, type switch | The palette offers every other type's shapes; using one switches the type as one undo step, keeping the old body as `%%` comments (not translated into the new type). Deferred: Recent does not remember shapes of other types; no "convert elements" mapping between types | ADR-0013 (§5.5, §7.4) |
| Known canvas gaps, M5 | Closed in M6 prep (ADR-0012, "M6 prep"): `Geometry::parts` makes every row of a wrapped Packet field hit-testable, `Geometry::extent` puts the Event Modeling lane headers into fit and export bounds, and `DiagramKind::slot_button` makes Kanban's "+ Add task" slot add a task. Closed in M8: Sequence and ZenUML messages end on the activation-bar edge (`alp_render::lifeline::activation_edge_x`; scene only, routes and end-drag still use the lifeline centre). Still open: a header for a created participant. | §12.4, §12.22, §12.23, §12.26 |

## G.2 Status against the milestone table (§17)

- **M0 done.** Verified: Universal binary with correct `minos`, bundle, icon, Finder open, atomic save, oracle. Not yet verified: a run on a real macOS 10.12 machine; the GitHub Actions workflow on hosted runners; `cargo-deny` (skipped when not installed).
- **M5 done.** All nine Structured types have a parser, canonical serializer, minimal-edit planner, scene, derived-geometry layout, slot-based canvas gestures, palette, inspector schema and corpus: Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling and Packet (19 of 33 kinds now have a parser). Plus the contracts of ADR-0012, the shared `alp-render` helpers (`lifeline`, `bands`, `mermaid_theme`) and `alp-mermaid-common::{indent, meta}`, and the "Threshold and floor" UI. Conformance, oracle and `journey_<kind>` tests cover acceptance 1–4 for each kind. Gaps: the deferrals and canvas gaps of G.1; Packet's resize shifts later fields (it does not refuse); ZenUML's oracle is weak (below); the kinds that fall back to canonical regeneration are listed in each `//!` header. Corrections to the spec found against Mermaid 12.3.0 are in §12.4, §12.8, §12.9, §12.14, §12.17, §12.18, §12.22, §12.23 and §12.26. Known oracle gaps: (1) `mmdc` exits 0 and draws an error SVG for syntax errors in several kinds (Packet, Kanban, Event Modeling, GitGraph, ZenUML), and the oracle harness (`tools/oracle/render.mjs`, `alp-testkit`) does not yet flag an SVG that contains "Syntax error", so `INVALID` lists hold only the rejections `mmdc` reports as failures; (2) ZenUML never fails in `mmdc`, so a self-check (canonical output re-parses with zero diagnostics) stands in; (3) the oracle proves Gantt syntax only, not date arithmetic, which is covered by unit tests in UTC.
- **M4 done.** All nine types have a parser, canonical serializer, minimal-edit planner, scene, layout, palette, inspector schema and a corpus: Grid Layout, Swimlanes, Agentflow, Class, State, ER, Requirement, Use Case and Block. Plus the shared graph crate, Brandes–Köpf and orthogonal routing, lane partitions, a free orthogonal router, a New Diagram gallery (File > New Diagram…, ⌘N) and the conformance and oracle suites that cover acceptance 2–4 for every kind. Exit evidence: `cargo xtask ci` passes with the oracle (every canonical output of every corpus document of the nine types renders in `mmdc` 12.3 wherever the original does, and the `INVALID` lists equal exactly what `mmdc` rejects); per-type journeys run as egui_kittest tests (`alp-ui/tests/journey_*.rs`); layout: 500 nodes in 15 ms with the new options. Gaps: the gallery shows text previews (no Paste from Clipboard, no per-type Blank/Example/Tutorial radios); Class members table editor and member dragging, Use Case icon and business actors (drawn as plain figures), Block drag into an exact cell, Grid Layout placement-map writes, line hops and "Normalise grid", the Agentflow extra-metadata editor is deferred (the "Global block" palette item landed in M8); Reparent, Batch and several rarer edits fall back to canonical regeneration (each kind's `//!` header lists them); Grid Layout takes the Flowchart palette whatever its base; `DiagramModel::validate` warnings now reach Problems for every kind; Mermaid 12.3's grid renderer does not exist yet, so the oracle can only confirm Grid Layout syntax. Corrections to the spec found against Mermaid 12.3.0: Agentflow header is `agentflow-beta` (§12.33); Requirement values are lowercase (§12.12); `layout: grid` falls back to dagre (§12.2); ER relationship labels are mandatory (§12.7); Class rejects trailing `%%` comments, `;`, `class A,B c` and members inside namespaces (§12.5); State rejects a trailing empty region and keeps statement order in the canonical form (§12.6); Use Case spells include and extend `A ..> : include B`, and `actor A, B`, `Id@{…}` assignments and single-quoted strings are valid (§12.13); Block ids cannot contain `-`, `:` or `=`, labels must be quoted and `~~~` is a block id (§12.21).
- **M3 done.** Flowchart end to end: parser (all 53 Appendix A shapes plus icon/image, all B.1 operators, `&` and chains, edge ids and `@{ }`, subgraphs, styling, click, passthrough; 116 corpus files parse without diagnostics), canonical serializer, `plan_edits`, scene builder (themes default, dark, forest, neutral, redux-color; classic and neo stroke weights), layered layout with incremental placement, palette, schema-driven inspector, connection handles, quick-add, in-place label editing, selection-to-code reveal, and the Canvas, Code and Problems views driven by one `DocumentEngine`. Exit criteria: journeys §2.3 and §2.4 and the error journey run as egui_kittest tests (`alp-ui/tests/journeys.rs`); every canonical serializer output of the 116 flowchart corpus documents renders in `mmdc` (`serializer_output_renders_in_mmdc`, oracle); canvas edits change only the affected lines (`alp-sync/tests/flowchart.rs`, `flowchart/tests.rs`); layout property tests (no overlaps, downstream flow, containment, determinism, 500 nodes in about 22 ms). Polish after M3: the palette and shape picker draw real stroke icons from the kind (`DiagramKind::icon_scene`), edge labels slide along their edge to avoid other edges and nodes (`flowchart/labels.rs`), and the toolbar keeps view toggles in a View menu with zoom and element count in the status bar. Gaps: `look: handDrawn` and per-theme fine detail are not drawn, icon and image nodes draw placeholders, markdown labels draw as plain text, edges between clusters can cross other members, Duplicate copies nodes only, inspector per-type config keys are empty, edge waypoints are stored but not applied to routes, analysis of Code tab edits runs on the UI thread after the 150 ms debounce (the worker is not used by the app yet), and the spec journey's `n1["Receive order"]` ids are not generated (ids are `A`, `B`, …).
- **M2 done.** Exit criterion met: all 594 corpus files (official Mermaid 12.3 docs examples plus hand-written preamble edge cases) split losslessly, setting a frontmatter value to its own value changes at most one line, and every file in a type's folder is detected as that type. Gaps against §9 (closed in M8: the ⌘. quick-fix menu, and word completion on Option+Esc / Ctrl+Space; only Architecture has kind-specific completion and hover): per-type lexers (one generic lexer is used; leading arrow decorations such as `o--o` are not recognised), Format Document (⇧⌥F) refuses when canonical output would drop `%%` comments, and the editor was only checked on screen on the latest macOS. Corpus: no examples exist for Grid Layout in the 12.3 docs. The preamble YAML edit helper handles block mappings only (flow mappings, tab indentation and paths into sequences return no edit).
- **M1 done.** Gaps against §8 (closed in M8: two-finger smart zoom §8.2, via a local NSEvent monitor, and resizing a multi-selection of plain nodes §8.4; the gesture and the resize feel still need a check on real hardware): containers (§8.7, arrives with the first diagram type with containers), non-convex fills (waits for the `lyon` tessellator). 5,000 shapes cost at most 4.7 ms of CPU per frame (budget 16 ms); GPU time was not measured.


## G.3 CR#1-3 deviations

- The Python generator lives in `alp-sync` (`python::for_model`), not in a new `alp-pygen` crate (ADR-0025).
- the format indicators are text labels (Mermaid magenta, Python cobalt blue; tokens formatMermaid and formatPython), not icons.
- Render preview for Graphviz output is not done yet.

## G.4 Pending-work checklist (priority order)

Created 2026-12-20 from the CR-013 audit ([docs/CR-013_AUDIT.md](docs/CR-013_AUDIT.md)), the OpenTofu and DAC logs and the NFR scan. Work top to bottom; tick an item only when it is built, verified (narrowest test, then `cargo xtask ci` per batch) and committed. Items marked **owner** need a person or a decision and are never ticked by the assistant on its own.

**P0: close what is in flight**
- [x] Gallery Paste from Clipboard built, tested (`paste_decision`) and tried in the running app: normal, empty and over-10 MB (`2911e8d`, `02c827f`).
- [x] Screenshot check of the Paste button's placement (done 2026-12-20; the message styling was seen only in the accessibility tree).
- [x] Paste from Clipboard marked DONE in CR-013 audit section 2.
- [ ] Commit `NFR_Scan.md` (owner's approval needed: it is another author's file).

**P1: small, safe reliability and supply-chain fixes (NFR scan, effort S)**
- [x] NFR-006 (`cargo deny --locked check advisories` on the runner passes): `qa/qa_runner` lockfile out of sync with its `Cargo.toml`.
- [x] NFR-004: failed rollback in `alp-export/src/tofu.rs` can leave new export files behind.
- [x] NFR-010 (Render preview of generated Python checked in the app, 2026-12-20): `alp-dac` drains stderr then stdout in one thread (pipe deadlock).
- [x] NFR-008: `ci.yml` top-level `permissions:` and `npm ci --ignore-scripts`. **Edit made but not proven on GitHub:** every hosted run (also before this change) fails at once with "The configuration 'macos-14-arm64-us-default' is not supported", so no step runs. The runner label needs the owner's attention.
- [x] NFR-007 (Mermaid preview checked in the app and `check-preview-net` passes): checked ObjC casts in `webview.rs`.
- [x] NFR-011: `alp-io` load TOCTOU and `save_atomic` temp path (done 2026-12-20: bounded single-handle read, `create_new` unique temp).
- [x] NFR-016: `prefs.rs` atomic write and surfaced errors.

**P2: audit P2 product items (each its own slice)**
- [x] Sequence palette: autonumber, title, link, create, destroy (CR-014, 2026-12-20; Statements section, tests in `sequence/tests_edits.rs` and `alp-ui/tests/journey_sequence.rs`, conformance and oracle green).
- [x] Sequence: "Surround with" fragment (CR-015, 2026-12-20; ⌥⌘L, `CanvasAction::SurroundWith`, `DiagramKind::surround_item`; model tests and an editor journey test; the key chord itself has no automated test).
- [x] Gantt: live today line and date picker (CR-016, 2026-12-20; the red line follows `todayMarker`, and a new `FieldType::Date` shows a calendar popup on the task's Start date and End date, written in the diagram's own `dateFormat`).
- [x] Event Modeling: drag a frame to another lane of its family (CR-019, 2026-12-20; sets or clears its namespace). Canvas editing of `entity`, `note` and `gwt` stays deferred on purpose: Mermaid 12.3 draws none of the three, so an edit would show nothing.
- [x] Sequence: drag a participant into or out of a box (CR-020, 2026-12-20).
- [x] Block: drag into an exact empty cell (CR-021, 2026-12-20).
- [x] Use Case actor looks (CR-022) and Journey/Timeline `accTitle`/`accDescr` fields (CR-023, 2026-12-20).
- [x] GitGraph: drag a lane to reorder it (CR-024, 2026-12-20).
- [x] ZenUML: stereotype, width and assignment-type fields (CR-025, 2026-12-20).
- [x] Grid Layout: placement-map writes (CR-026, 2026-12-20). Normalise grid done in CR-027. Line hops remain open.
- [x] Class member dragging (CR-028, 2026-12-21).
- [x] Gallery Tutorial choice (CR-029, 2026-12-21).
- [x] Class: members table editor (CR-018, 2026-12-20; a generic `FieldType::Lines` list editor with add, remove and move up or down; dragging members stays open).
- [x] Gallery: Blank and Example choices (CR-017, 2026-12-20: every type with templates ends its picker with a header-only Blank). Tutorial is a MAY (§7.6) and stays open.

**Bug bash 2026-12-20 (done):** see `docs/QA_BUG_LOG.md` (QA-028 to QA-034; helpers in `qa/tools/`). QA-034 (a ZenUML label under an activation bar) was fixed the same day.

**P3 progress (2026-12-20):** User Journey and Timeline read a statement on the header line (`journey title X`, `timeline title X`), which Mermaid accepts; Event Modeling lane headers are confirmed inside the fit bounds. Agentflow nodes have an "Extra metadata" key/value editor. Kanban `kanban Todo` is left an error with a clear message (its columns are indentation-based).

**P3: audit P3 items** (see the audit's tables; pick by value): ZenUML fields, GitGraph lane gestures, Timeline/Journey/Kanban styling, Use Case icon actors, Grid Layout placement writes, Agentflow metadata editor, O2/O4/O11 icons, DMG background, "Enterprise Diagrams (HLD)" label clipped at narrow widths.

**P4: larger NFR items (effort M or L)**: NFR-002, NFR-003, NFR-005, NFR-009, NFR-012, NFR-013, NFR-014, NFR-015.

**Resume bookmark (2026-12-21, end of day).** Last commit `05ba71a` on `main`, all pushed; the next change request is CR-030. Done this stretch: CR-014 to CR-029 (the P0 to P3 audit items, the bug bash, Grid Layout Normalise grid, Class member dragging, the gallery Tutorial). The last full `cargo xtask ci` was green at `e3d356b`; CR-027 to CR-029 have fmt, clippy and `cargo test --workspace` only, so **start the next session with `cargo xtask ci`**. None of the new gestures (Sequence box drag, Block exact cell, GitGraph lane reorder, Grid Layout Normalise via Auto-Adjust, Class member row drag) has been tried by hand in the live app: do that with the screenshot hook or by eye. Still open: GitGraph drag-to-empty-space branch, Grid Layout line hops, ZenUML `group`/`ref`/dividers, Kanban `:::class`/`::icon()`, Timeline/Journey/Kanban canvas styling, the P4 NFR items, and the owner list below. `NFR_Scan.md` is another author's untracked file: leave it. GitHub hosted CI fails on the runner label `macos-14-arm64-us-default` (owner item, NFR-001).

**Owner (not done by the assistant)**
- [ ] OpenTofu hand click-through (export, Apply, Discard, paste, Redraw), Tab order, VoiceOver, long files.
- [ ] Azure portal: icons for Private DNS zone and secret, or a type-aware proxy (blocked on a decision).
- [ ] DAC review and the manual Render preview check on the bundled app; icon-mapping spot-check.
- [ ] O5 AWS icon rights; trademark and name search; GitHub release.
- [ ] Protect `main` properly (NFR-001).

---

# Change Requests (CR)

| ID | Title | Summary & Acceptance Criteria | Target Spec Sections |
|---|---|---|---|
| **CR-001** | **Interactive Bendable Arrows & Connectors** | Users must be able to click/drag on any connector segment or midpoint handle to insert a bend waypoint, drag vertex handles to reshape routes with undo and `@alpana` sidecar persistence, and remove bends cleanly (double-click bend handle or **Reset Route**). Connected endpoints re-anchor onto shape outlines when attached shapes move, and **Auto-arrange** resets manual routes. | § 5.7, § 8.5, Appendix E, Appendix G |
| **CR-002** | **Visual Edge-Draw Mode, Freehand Connectors & Snap-to-Shape** | Clicking any edge item (`Arrow`, `Thick line`, `Dotted line`, or any item in the diagram's `Edges`/relations section) arms Edge Drawing mode with an unmistakable visual cue (crosshair cursor, highlighted palette card, and canvas HUD pill with `Esc` cancel). Users can freely draw a connector anywhere on empty canvas and later snap-drag its endpoints onto shapes. While an unattached connector exists, the canvas stays editable, the status bar replaces `"Valid Mermaid"` with an error badge, and the Code/Problems views report the Mermaid validity violation; once both ends snap onto shapes (or the unattached connector is deleted), `"Valid Mermaid"` returns and valid Mermaid code appears in the Code tab immediately. | § 8.3, § 8.5, § 9, § 10 |
| **CR-004** | **Foreign shapes in a Mermaid diagram (Python-only fallback)** | When the user drops a shape that Mermaid cannot express in the open diagram (for example a Sequence Actor on a Flowchart), the confirmation popup names the shape and says: adding `<Shape Name>` breaks Mermaid standards, but Python code stays available; "Is that okay?". On **Yes** the canvas simply adds the shape and every other element stays drawn (the diagram never blanks and the shape is never commented out of view). The Code tab's **Mermaid** option is then disabled (tooltip says why) and **Python** stays active (§7.6, §9.8). The status bar chip reads "Not Mermaid: Python only" while any foreign shape exists. Connectors to and from a foreign shape are kept as foreign links, and a connector drawn from a foreign shape to a new shape adds a normal host node. A host type without Python refuses the drop. Deleting the foreign shape revalidates the document; when it is Mermaid-compliant again, the Mermaid option is enabled. On **No** nothing changes. | § 7.6, § 8.3, § 9, § 9.8 |
| **CR-005** | **Preview moves into the Code tab** | Remove the top-level **Preview** tab beside Canvas and Code. Preview becomes a pane on the right side of the **Code** tab, next to the Mermaid or Python editor, and follows the chosen side: for Mermaid it shows Mermaid's own rendering, for Python the Render preview (§9.8). While the diagram holds foreign shapes (CR-004) Mermaid cannot draw it, so the pane shows no Mermaid rendering and says so, and only the Python preview is offered. The "shapes that are not Mermaid are not in this preview" and "Drawn by Mermaid's own library" notes are not shown in that case. | § 7.6, § 9.8, ADR-0022 **Done.** |
| **CR-006** | **Mermaid Settings section in the inspector** | Settings that only change Mermaid's own rendering and not the Alpana canvas move out of Appearance into a separate, collapsed-by-default inspector section named **Mermaid Settings**: `layout`, the `elk`, `grid` and `layered` option objects, `handDrawnSeed`, `deterministicIds`/`deterministicIDSeed`, `maxTextSize`, `maxEdges`, `logLevel`, `themeCSS`, `htmlLabels`, `markdownAutoWrap`, `wrap`, `altFontFamily`, `darkMode`. The section shows a 💡 tip: "These settings change how Mermaid renders the diagram. They do not change the canvas." Appearance keeps Theme, Look, `themeVariables`, `fontFamily`, `fontSize` and the per-diagram canvas settings. **Order and state:** Mermaid Settings and Accessibility are the last two inspector sections, after all others, and both start collapsed. **Foreign shapes (CR-004):** while the diagram holds foreign shapes, Mermaid Settings is disabled (greyed, tooltip says why) just as the Code tab's Mermaid option is, and is enabled again when the last foreign shape is gone. | § 6.5, § 7.5 |
| **CR-007** | **Auto-Adjust and Redraw Canvas buttons** | The header button **Auto Arrange** is renamed **Auto-Adjust** (same behaviour: re-lays out elements without a stored position and re-routes edges). A new button **Redraw Canvas** sits beside it and rebuilds the whole canvas from the code (full parse, reconcile as if the text had just been pasted, full layout). It first shows a confirmation: "Redraw Canvas will redraw everything from the code, so the positions of elements will change. Continue?" with Yes and No; only Yes redraws. The action is one undo step. For a diagram with foreign shapes (CR-004) the redraw rebuilds the Mermaid part and keeps the foreign shapes and their links. Redraw Canvas is enabled only for a Mermaid canvas with valid code; it is disabled for a `.alpdiag` canvas and while the code has errors. In the confirmation No is focused and Esc answers No. | § 8.5, § 7.6 |
| **CR-008** | **Branch connector for Hierarchy types** | The Mindmap, Tree View, Treemap and Ishikawa palettes get an edge item (**Branch**) in an `Edges` section placed after the shapes (so quick-add and double-click still offer shapes first). Armed like any connector (CR-002: crosshair, HUD, Esc), the user drags from a parent node to another existing node, which re-parents it under the source, or from a parent to blank canvas, which opens the shape list and adds the chosen shape as a new child. A branch must start on a node and never becomes an unattached draft; a drag from blank canvas does nothing. Behind the scenes `Connect` in these kinds is a `Reparent` (and a new child is one `AddElement` under the source), so the Mermaid text changes only by indentation (and one new line for a new child), no edge statement is written, and the document stays valid. Refused with a message: a node to itself, a node onto one of its own descendants ("that would make the node its own ancestor"), and a node already under that parent ("already a branch of this node"). Each kind adds its own drop rule: Tree View only a folder or a row that already has children can be the parent; Treemap only a section ("a leaf cannot hold other tiles"); Ishikawa nothing nests under the effect and a category cannot be moved under anything. Drag-and-drop re-parenting keeps working, and the tree lines on the canvas stay as the layout draws them. Choosing a palette item with one node selected adds it as a child of that node. The Branch item is not offered from the "Other Shapes" lists of other types. Dropping a foreign shape on these types keeps its existing behaviour (a foreign link). | § 5.4, § 5.5, § 8.3, § 8.5, § 12.16, § 12.27, § 12.29, § 12.32 |
| **CR-009** | **Pinned connectors on the Free Hand canvas palette** | The Free Hand Canvas (`.alpdiag`) left palette shows a **Connectors** section pinned at the top, always visible and not hidden by search or by collapsing other sections: Line, Arrow, Double arrow, Dotted line, Dotted arrow, Thick line, Thick arrow, Curved line and Curved arrow. Clicking one arms edge drawing as in CR-002 (crosshair, HUD, `Esc` cancel); a connector can start and end on any shape, block or empty canvas, and snaps onto shapes. The style (line type, arrowheads, curved or straight) is stored in the `.alpdiag` link and written to the generated Python. | § 8.3, § 8.5, docs/DAC_SPEC.md |
| **CR-010** | **OpenTofu for the Enterprise (HLD) diagrams** | The AWS, Azure and Google Cloud diagrams also generate and read OpenTofu v1.13, with per-resource properties, typed connectors, a Strict mode and folder export. Specified in [docs/OPENTOFU.md](docs/OPENTOFU.md) and the [progress log](OPENTOFU_PROGRESS_LOG.md). See [§5.1](docs/OPENTOFU.md#51-element-and-diagram-opentofu-forms-owner-requirement-t4) for AWS, Azure and GCP Element and Diagram forms with editable JSON-added properties. | §7.2, §7.6, §9.8 |
| **CR-011** | **Canvas editor redesign** | Approved light and dark wireframes, accessible floating controls, flat docks, Layers and explicit node styling. Preserve the behaviours of CR-004 to CR-009. | §7.3–7.5, §7.9, F.4 |
| **CR-012** | **Mermaid, Python and OpenTofu code-window redesign** | Redesign all three code views together, based on light and dark wireframes that must be approved before implementation begins. OpenTofu presents five independently editable sections (`versions.tofu`, `providers.tofu`, `variables.tofu`, `main.tofu`, `outputs.tofu`) under one shared draft and a single final Apply. Validate the combined draft before applying; after validation, let the user choose whether to redraw the canvas from the applied code or roll back the draft. | §7.6, §9.8, [docs/OPENTOFU.md](docs/OPENTOFU.md) |
| **CR-013** | **Audit of deferred and open product items** | Reconcile the deferred canvas, parser and inspector features of each kind, the older M4 and M5 gaps, the Enterprise HLD open items and the M9 release polish against the current code. Audit only; no feature work. Result: [docs/CR-013_AUDIT.md](docs/CR-013_AUDIT.md) (2026-12-19). | Appendix G.1, G.2 |
| **CR-014** | **Sequence statements from the palette** | A Statements section in the Sequence palette adds `autonumber` and `title` (once each), `link`, and `create` / `destroy` together with the message each needs; each is a minimal edit. Part of the G.4 checklist. | §12.4, G.4 |
| **CR-015** | **Surround with (Sequence)** | ⌥⌘L wraps the selected rows in a `loop` fragment as one minimal edit; a selected fragment is taken whole and a cut through a fragment is refused. Generic hooks: `CanvasAction::SurroundWith`, `CanvasSource::can_surround`, `DiagramKind::surround_item`. | §7.6, §12.4, G.4 |
| **CR-016** | **Gantt today line and date picker** | The canvas draws Mermaid's today marker (hidden by `todayMarker off`, width and colour from its CSS) and the task inspector gets Start date and End date fields with a calendar popup. The picker works on ISO dates; the kind converts to and from the diagram's `dateFormat`. | §12.4, G.4 |
| **CR-017** | **Blank choice in the gallery** | The New Diagram template picker of every type that has templates ends with **Blank** (the header only), as §7.6 describes. | §7.6, G.4 |
| **CR-018** | **Class members table** | The class inspector edits members as rows (edit in place, add, remove, move up or down) through the new `FieldType::Lines`, which any kind can use. Each change is one minimal edit. | §7.4, G.4 |
| **CR-019** | **Event Modeling lane drag** | A frame drags in any direction; dropped in another lane of its own family it takes that lane's namespace (or loses it in the plain lane), and a sideways move still reorders. | §12.34, G.4 |
| **CR-020** | **Sequence box membership by drag** | A participant dragged into another box's frame joins that box, and out of its frame leaves it; a box's members stay together and its last member cannot leave. | §12.19, G.4 |
| **CR-021** | **Block exact-cell drag** | A block dropped on an empty cell lands exactly there: `space` blocks are inserted for the empty cells before it. Dropping on a block still puts it before or after that block. | §12.21, G.4 |
| **CR-022** | **Use Case actor looks** | `awesome` actors draw a solid body, `business` actors a slash through the head, and an `icon` actor draws its icon when a bundled pack has the code (otherwise the stick figure). | §12.13, G.4 |
| **CR-023** | **Accessibility text in the inspector** | User Journey and Timeline edit `accTitle` and `accDescr` as diagram fields. | §12.8, G.4 |
| **CR-024** | **GitGraph lane reorder by drag** | A lane dragged across the stack moves to the dropped position; the branches get explicit `order:` numbers, and the main branch stays first. | §12.15, G.4 |
| **CR-025** | **ZenUML participant and variable fields** | The inspector edits a participant's stereotype and width and the type of an assigned variable. | §12.35, G.4 |
| **CR-026** | **Grid Layout placement-map writes** | Dragging a cell of a Grid Layout whose base kind has no inline placement (State, Class and the like) writes `row` and `column` into `config.grid.placements`. The read-only info diagnostic is gone. | §12.2, G.4 |
| **CR-027** | **Grid Layout: Normalise grid** | Arrange (Auto-Adjust) on a Grid Layout renumbers rows and columns compactly (1…n) per container, inline or in `config.grid.placements`, as one undo step. A placement-map edit of several coordinates of one entry is now one rewrite. | §12.2, G.4 |
| **CR-028** | **Class member dragging** | With a class selected, dragging one of its member rows reorders it inside its compartment (attributes among attributes, methods among methods), with a drop line; the drop writes the `members` list. New canvas contract: `CanvasSource::member_rows`, `CanvasAction::MoveRow`, `DiagramKind::member_rows` and `move_row`. | §12, G.4 |
| **CR-029** | **Gallery Tutorial template** | Every type with an example ends its template picker with Tutorial: the example plus `%%` comment lines under its header (what the header is, how comments work, link to the official syntax page). Only comment lines are added; the diagram parses as before. | §7.6, G.4 |

**CR-012 status (18 December 2026):** Built and committed (`ba8e753`, `c6802f3`): no-wrap editors with a fixed gutter, a shared code font size (default 12 px, on-screen control), a file list with edited markers, and kept resources in the Resources pane. Not yet checked by hand: keyboard order, VoiceOver, long files, Apply/Discard/paste click-through; the wireframe footer and caret readout are not built. See [the progress log](OPENTOFU_PROGRESS_LOG.md).


---

*End of specification.*

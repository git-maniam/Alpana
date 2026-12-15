# DAC progress log

Spec: [docs/DAC_SPEC.md](docs/DAC_SPEC.md). Decision: [ADR-0018](docs/adr/0018-alpdiag-and-apple-silicon.md).

## 2026-12-13
- Reviewed the earlier OpenAI-written spec; kept the sound parts (bounded format, atomic persistence, never run document Python), cut the rest (sandbox, conversion UI, 300 lines of repetition) and deleted the sandbox experiment and the 48 uncompiled draft tests.
- Owner decisions: mixed-shape canvas is the target with live-editable blocks; `.alpdiag` with Mermaid export; Python+Graphviz in parallel; macOS 12+, Apple Silicon only, Python 3.14.
- Phase 1 done: `alp-dac` now models the `.alpdiag` canvas (items: block/shape/group, links with optional in-block element endpoints, rect in canvas points, nesting depth 32, 2,000 items, 5,000 links, 1 MiB per block, 10 MiB file). Magic is `alpana.diagram`; the prototype node/edge/cluster schema is gone (never shipped, no migration). Codec and atomic persistence unchanged. 21 tests pass, fmt and clippy clean. Not connected to the app.

- Phase 2 slice (a) done: `alp-ui/src/editor/composite.rs` has `CompositeDoc` (one `DocumentEngine` per block) and a read-only `CompositeSource` (ids `(item+1)<<40 | local`, block scenes moved into canvas space via the new `Scene::translated`, native shapes/groups drawn, a frame per block). Tests: id round trip, remap and containment, scene content, invalid block text. No links yet; not wired to the app. alp-ui, alp-canvas, alp-render tests, fmt and clippy are clean.

- Slice (b) engine side done: `CompositeDoc::apply` handles canvas SetRects (item move/resize; a block only moves) and Delete (group contents and attached links go with it; block engines survive index shifts); `CompositeView` bundles doc + `CanvasView` with a `ui()` method. Visual check: `ALPANA_COMPOSITE_SVG=/path.svg cargo test -p alp-ui composite_svg`, then `qlmanage -t -s 1000 -o <dir> <svg>`; a flowchart block and a note render correctly. Items are not yet shown in the app; undo of canvas moves is not yet there.

- Slice (c) done: each block now holds a full `Editor` (its own engine, commands, sidecar). `CompositeDoc::apply` routes canvas actions on inner ids to that block (SetRects, Delete, Duplicate, Connect, Reconnect, Reparent, EditLabel, SetEdgeRoute), moving a frame moves the block without touching its layout, and block text is written back into the item after each edit. One undo/redo stack (`Step`: rects, label, block undo/redo, delete/restore with the block's own history). 12 composite tests pass (minimal-edit text check, undo/redo, delete+restore).

- Slice (e1) done: the app opens, edits and saves `.alpdiag` (open dialog/Finder path, new tab, conflict-aware save via `alp-dac` persistence, dirty marker, Save As). `Doc.diagram: Option<DiagramDoc>` holds a `CompositeView`; the Code tab shows a placeholder. Verified with a real screenshot of `docs/examples/mixed.alpdiag` (Flowchart + Gantt + note on one canvas): `ALPANA_SCREENSHOT=/tmp/x.png ALPANA_APPEARANCE=light target/debug/Alpana docs/examples/mixed.alpdiag`.

## App wiring (done)
- Band tool/zoom/fit, status bar ("Mixed canvas", item count, minimap/snap toggles), menu zoom, SVG/PNG export of the whole canvas and the pristine-tab replacement all drive the `.alpdiag` canvas (`Doc::view()`). Auto-arrange is a no-op and Mermaid export says it is not available yet. Remaining: panels toggles are inert for a canvas doc; gantt title may still sit close to the frame label.

- Palette done: left panel on a canvas doc with "Shapes" (box, ellipse, note, text, group) and "Diagram blocks" (every embeddable kind by gallery category, 30+). Click-to-arm/place, double-click to place at the viewport centre; undoable. File > New Mixed Canvas (⌥⌘N) makes an empty `.alpdiag`. Test: every embeddable kind opens as a block, validates, exports and round-trips through the codec.

- Slice (d) links done: connector gestures between two items (or block elements) create links (endpoint = item id + the element's layout key, so a label rename keeps it); straight border-to-border routes, arrow and label drawn, links follow moves (also during drag preview), reconnect/label/delete are undoable, deleting an item takes its links (restored by undo), a link to a vanished element falls back to its block. Example file has one.

- Code tab + export done: with a block selected the Code tab edits its Mermaid (plain text box, per-block problems list, one undo step per typing burst, invalid text kept with the last good drawing). Element ids and links survive re-parsing when the Mermaid ids stay (tested). File > Export > Mermaid on a canvas writes one `<name>-<block id>.mmd` per block (with its layout block), refusing to overwrite.

- Platform change done (ADR-0018): `xtask` builds arm64 only with macOS 12.0 (`release_binary`, no `lipo`), `check-minos` verifies 12.0 (checked), bundle plist has `LSMinimumSystemVersion` 12.0, `LSArchitecturePriority` arm64 and the `.alpdiag` document type; CI matrix is `macos-14` only; `rust-toolchain.toml` and `deny.toml` list only `aarch64-apple-darwin`; README, CLAUDE.md and ADR-0002 (marked superseded) updated. `cargo xtask bundle` produces an arm64-only app.

- Python generator (track B, step 1) done: `alp_dac::python::generate` makes deterministic Diagrams code from the architecture subset (box -> `generic.compute.Rack`, ellipse -> `generic.blank.Blank`, groups -> `Cluster`, links -> `>>` / `-` with labels; blocks, notes/text and links to block elements are listed as skipped). Strings are ASCII literals (escaped), identifiers generated, HTML-like labels defused, backslashes doubled; tests cover golden output and hostile text, with `ast.parse`/`literal_eval` round trips when `python3` exists. Verified once against the real `diagrams` 0.25.1 in a scratch venv (Python 3.9; `dot` not installed so rendering was stubbed): the program builds the graph and undirected links become `dir=none`. App: File > Export > "Python (Diagrams)" for a canvas, and the Code tab shows the generated Python read-only when no block is selected.
- Not done / not verified: no bundled Python 3.14 or Graphviz, so no preview/render yet; Diagrams' own 3.14 support and icon rights are unchecked; the class mapping is minimal (no provider icons).

- Preview done (dev runtime): `alp_dac::render` runs generated code in a bounded child process (tests: real render with hostile labels, timeout kills grandchildren, failures and bad images reported, environment cleared); Code tab has "Render preview" (off the UI thread, PNG shown beside the code, "canvas changed since this preview" note). Installed on this Mac: Homebrew graphviz 16.1.2 and python@3.14; `tools/setup-preview-runtime.sh` made the default venv. Not bundled in the app.

- Block code box now uses the app's `CodeEditor` (highlighting by the block's own kind, diagnostics in the gutter, completion and hover) instead of a plain text box.

- Icons and colours done (one format field): `Item.style` = `{fill, stroke, icon}` (optional, omitted when empty so older files re-save unchanged; colours `#rrggbb[aa]`, icon `prefix:name` only on shapes; validated). Palette has "AWS / Azure / Google Cloud icons" by vendor category (from the bundled packs); an icon shape draws the icon with its caption and no box until colours are set; an inspector panel on the right edits label, fill, outline and removes the icon (a colour drag is one undo step). Python: 689 icons map to real `diagrams` 0.25.1 classes (`resources/icon-packs/diagrams-map.tsv`, made by `tools/diagrams_map.py` from exact, unique name matches; a test imports every class in the real package); unmapped icons fall back to a generic node and are listed as skipped. `docs/examples/mixed.alpdiag` shows both and is tested to be valid and to render.

- Runtime bundling: see the "Bundled runtime" section below.

- Gaps fixed after review: panel toggles drive the canvas palette/inspector; Auto-arrange works (selected block's contents, else items in wrapped rows with groups kept whole, undoable); a selected link has an inspector (label, arrow, reverse, delete); Mermaid export also writes the free shapes/groups/links as a flowchart (`alp_dac::mermaid`, labels quoted/escaped, accepted by real `mmdc` in an oracle test); palette tiles show the real cloud icons; icon-to-Diagrams mapping rose to 689 (same-artwork aliases and a short checked alias list; the rest of the icons are services newer than Diagrams 0.25.1, which has no class for them); the preview is tested end to end in the background-thread path (example rendered, PNG decoded to a texture).
- Still open: the button click itself is not simulated (the same function runs from it).

## Next
1. Owner review.

## Bundled runtime (done)

- `tools/build-runtime.sh` builds `target/runtime`: python-build-standalone 3.14.11 (pinned, SHA-256 checked) with `diagrams==0.25.1` installed from binary wheels, plus a Graphviz `dot` built from source for macOS 12 (static, quartz renderer, no Homebrew libraries). Homebrew's Graphviz cannot be copied: its binaries need macOS 27.
- `cargo xtask bundle` copies `target/runtime` (or `ALPANA_RUNTIME_DIR`) into `Contents/Resources/runtime` and first runs `cargo xtask check-runtime`: every Mach-O must have minos <= 12.0 and link only system libraries or libraries inside the runtime. Checked: the Python half passes (67 files, minos 11.0); Homebrew's `dot` is rejected.
- Graphviz 16.1.2 builds from the pinned tarball (SHA-256 checked) as a static `dot` with the quartz PNG renderer: minos 12.0, system frameworks only. `check-runtime` passes on the whole runtime (68 Mach-O files).
- Verified: with an empty `HOME`, a clean `PATH` and only the bundled `python` and `dot`, a Diagrams program renders a PNG; `cargo xtask bundle` signs the app (`codesign --verify --deep --strict` passes; 146 MB, runtime 120 MB); the render tests pass against the bundled interpreter.
- Open: the bundled app was not launched with the Preview button clicked (the lookup path is unit-tested); fonts come from macOS via CoreText.

## CR#1-3 (2026-12-14)

- Gallery category "Free Hand" with card "Free Hand Canvas" (ADR-0024); File > New Mixed Canvas removed.
- Mermaid / Python toggle in the Code tab. Free Hand is fixed on Python and greyed. Python is read-only and generated by `alp_sync::python::for_model`. Graphviz for flowchart, grid_layout, swimlane, agentflow, class, state, er, requirement, usecase and block; Diagrams for architecture; other types show a "not available" comment.
- Format icons (Mermaid, Python) under every gallery card, greyed when incompatible (spec 7.2).
- Gallery format labels: the words Mermaid (magenta, token formatMermaid) and Python (cobalt blue, token formatPython) in the Label font (11 pt, smaller than the 13 pt card name), greyed to the secondary text colour when the format does not apply. The sketch icons were tried and dropped.
- File > Export > Python now works for Mermaid documents.
- Remaining: Render preview button for Graphviz programs on Mermaid documents; per-kind python_graph overrides (class members, ER attributes); optional Python for Hierarchy kinds (mindmap, treeview, c4).

## Paste and redraw (2026-12-14)

- Code tab paste dialog (Redraw / Keep old code) for Mermaid and Python.
- Python side editable, with the Apply banner.
- Safe Python parser (`alp-sync` `python_parse`) with round-trip tests.
- Flowchart `import_graph`.
- Free Hand canvas: Python side editable; pasted Python is parsed and replaces the canvas shapes, groups and links (CompositeDoc::redraw_from_graph, one undo step; blocks, notes and text stay); Mermaid pasted into a block editor goes through the same Redraw / Keep dialog.
- Remaining: Render preview button for Graphviz programs on Mermaid documents; class members and ER attributes in generated Python; Python for Hierarchy kinds (mindmap, tree view, C4); a real-window check of the Free Hand dialogs.

## Python round trip and more kinds (2026-12-14)

- Generated Python keeps each node's Mermaid id as its variable or node name (n0, n1, ... only when the id is not a plain identifier, is a Python keyword, or clashes with a name the program uses). Ids now survive Mermaid -> Python -> Mermaid.
- Class members and ER attributes are drawn as Graphviz record nodes; the Python parser reads a record label back as title plus lines.
- Python for Mindmap, Tree View (tree of edges, left to right) and C4 (boundaries become clusters, title not drawn). `Grammar::python_target` added to the linedoc engine.
- Render preview button on the Python side of every Mermaid document with Python (ADR-0027): `alp_dac::graph` (GraphSpec, GeneratedProgram, graph_program), `render_generated_python`, `alp_ui::python_preview::PythonPreview` shared with the Free Hand canvas. Only the program regenerated from the model runs, never pane text. Checked by eye without a runtime (the no-runtime message); a real render needs `tools/setup-preview-runtime.sh` and `brew install graphviz`, not installed on this machine.

## Free Hand palette pictures (2026-12-14)

- Every Free Hand palette tile had the same placeholder rectangle except cloud icons. Now Box, Ellipse, Note, Text and Group have their own outline pictures, and each Diagram block is drawn from its type's starter diagram (`editor/composite_thumbs.rs`; built on first use, two per frame, text left out).

## Paste Python into other types (2026-12-14)

- Pasted Python is drawn as the type of the document: Class, State, ER, Architecture, Mindmap and Tree View write the graph (`import.rs` in each kind's folder, `Grammar::import_graph` for the line-oriented kinds), everything else still becomes a Flowchart. The paste dialog says which.
- Not checked against real Mermaid (the `mmdc` oracle is not installed here): the texts parse with our parsers.

## Python syntax highlighting (2026-12-14)

- The Python side of the Code tab (and the Free Hand canvas) is coloured: comments, keywords, strings (with prefixes, escapes and triple quotes), numbers, decorators, `>>`-style operators and called or defined names (`alp-ui/src/python_highlight.rs`; same token classes and palette as the Mermaid editor, so the contrast tests cover it). Texts over 1 MB are drawn plain.
- The generated header no longer says "Read-only" (the side is editable).

## Win11 check (2026-12-15)

- The Remaining lists above are stale: class members, ER attributes, Mindmap/Tree View/C4 Python and the Render preview for the Python side of the Code tab are done (ADR-0027). Open: a hands-on check of the Free Hand dialogs and the Preview button click in a real window.
- `cargo xtask ci` passes on Windows x64 (the arm64 slice and `minos` check run on macOS only); `mixed.alpdiag` opens and renders with the screenshot hook.

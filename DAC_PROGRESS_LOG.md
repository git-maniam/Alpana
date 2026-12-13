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

## Known gaps in the app wiring
- The band's tool/zoom/auto-arrange/export/panel buttons and the status bar still drive the empty plain editor, not the `.alpdiag` canvas (screenshot shows "Unknown diagram type, 0 elements").
- A gantt's own title sits above its content bounds and overlaps the block frame title.
- No way yet to create a `.alpdiag` or add a block/shape from the UI (needs the palette).

## Next
1. Wire the band and status bar to the diagram canvas (tool, zoom/fit, delete, export SVG/PNG of the whole canvas).
2. Palette: add free shapes and drag a kind in as a new block; "New Mixed Canvas" in the gallery/menu.
3. Slice (d): links with endpoints on block elements; check all 33 kinds as blocks.
4. Code tab for the selected block; per-block Mermaid export; id stability across re-parse.
5. Python track and dropping Intel (phase 5) untouched.

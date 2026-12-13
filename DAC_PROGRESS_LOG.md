# DAC progress log

Spec: [docs/DAC_SPEC.md](docs/DAC_SPEC.md). Decision: [ADR-0018](docs/adr/0018-alpdiag-and-apple-silicon.md).

## 2026-12-13
- Reviewed the earlier OpenAI-written spec; kept the sound parts (bounded format, atomic persistence, never run document Python), cut the rest (sandbox, conversion UI, 300 lines of repetition) and deleted the sandbox experiment and the 48 uncompiled draft tests.
- Owner decisions: mixed-shape canvas is the target with live-editable blocks; `.alpdiag` with Mermaid export; Python+Graphviz in parallel; macOS 12+, Apple Silicon only, Python 3.14.
- Phase 1 done: `alp-dac` now models the `.alpdiag` canvas (items: block/shape/group, links with optional in-block element endpoints, rect in canvas points, nesting depth 32, 2,000 items, 5,000 links, 1 MiB per block, 10 MiB file). Magic is `alpana.diagram`; the prototype node/edge/cluster schema is gone (never shipped, no migration). Codec and atomic persistence unchanged. 21 tests pass, fmt and clippy clean. Not connected to the app.

- Phase 2 slice (a) done: `alp-ui/src/editor/composite.rs` has `CompositeDoc` (one `DocumentEngine` per block) and a read-only `CompositeSource` (ids `(item+1)<<40 | local`, block scenes moved into canvas space via the new `Scene::translated`, native shapes/groups drawn, a frame per block). Tests: id round trip, remap and containment, scene content, invalid block text. No links yet; not wired to the app. alp-ui, alp-canvas, alp-render tests, fmt and clippy are clean.

- Slice (b) engine side done: `CompositeDoc::apply` handles canvas SetRects (item move/resize; a block only moves) and Delete (group contents and attached links go with it; block engines survive index shifts); `CompositeView` bundles doc + `CanvasView` with a `ui()` method. Visual check: `ALPANA_COMPOSITE_SVG=/path.svg cargo test -p alp-ui composite_svg`, then `qlmanage -t -s 1000 -o <dir> <svg>`; a flowchart block and a note render correctly. Items are not yet shown in the app; undo of canvas moves is not yet there.

## Next
1. Slice (c): one undo stack (doc-level moves/deletes plus delegation to block engines), in-place block editing (route canvas actions on inner ids to that block's engine logic, write text back into the item).
2. Slice (d): links (+ endpoints on block elements), all kinds, drag a kind from a palette to add a block.
3. Slice (e): app open/save of `.alpdiag` (Doc holds either an Editor or a CompositeView), gallery entry, Mermaid per-block export.
4. Open check: do element ids stay stable across a block re-parse.
5. Python track and dropping Intel (phase 5) untouched.

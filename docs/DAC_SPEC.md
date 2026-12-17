# DAC: Diagram As Code (`.alpdiag`)

**Status:** approved direction (see [ADR-0018](adr/0018-alpdiag-and-apple-silicon.md)). Replaces the earlier multi-engine spec.

> Parts of this document are superseded by Alpana_Specification.md §7.6, §9.8 and §9.9 and ADR-0025/0026.

## Goal

A free canvas where one diagram can mix parts of different diagram types (a Gantt strip beside a flowchart, a sequence snippet beside an architecture group) and every part stays live-editable as its own type. Python/Graphviz output is a parallel, optional track.

## Document model (`.alpdiag`, one UTF-8 JSON file)

- **Envelope:** `magic`, `schema_version`, `doc_id`, `revision`, `items`, `links`. Cap 10 MiB; counts and depth capped (start: 2,000 items, 5,000 links, 32 nesting). Unknown future versions open read-only with bytes preserved; unknown fields in v1 are rejected.
- **Item** = `id`, `rect` (x, y, w, h in canvas points, top-left origin), `z`, and one of:
  - `block`: an embedded **Mermaid diagram of any registered kind**, stored as its normal Mermaid text (with its own sidecar). Edited through the existing `DocumentEngine` for that kind, so parsing, canvas editing and undo are reused unchanged.
  - `shape`: a native free shape (box, ellipse, note, text, icon from `alp-icons`) with label and style.
  - `group`: nests items.
- **Link** = `id`, endpoints (item id, optional element id inside a block, else free point), label, direction, style. Links to elements inside a block follow the element when it moves.
  - **Link style (CR-009).** An optional `style` object: `line` (`solid`, `dotted`, `thick`), `start_arrow`, `end_arrow` and `curved` (all fields default; unknown fields or values make the file invalid). A file without `style` draws a solid straight line with an end arrowhead when `directed`; a link drawn from the pinned **Connectors** palette section (Line, Arrow, Double arrow, Dotted line, Dotted arrow, Thick line, Thick arrow, Curved line, Curved arrow) stores its style and keeps `directed` equal to `end_arrow`. Either end may be a free point, so a connector can start or end on empty canvas. Curved links are drawn as a smooth cubic between the two border anchors and re-route when shapes move.
  - **Python output.** `dotted` becomes `Edge(style="dotted")`, `thick` becomes `Edge(style="bold")`, an end arrow only uses `>>`, other arrowheads use `-` with `forward=True` / `reverse=True`. Diagrams has no per-edge curve, so `curved` is not written. Links with a free point are skipped as before.
  - **Palette.** The Connectors section is pinned above the scrolling sections of the Free Hand palette: it cannot be collapsed and the search does not filter it. Clicking a connector arms edge drawing as in CR-002 (crosshair, banner, `Esc` cancels).
- Canvas arrangement lives in the `.alpdiag`. Block semantics live in the block's Mermaid text. This is the one ADR-0003 exception.

## Editing

- Drag a shape or a whole kind from the palette to add a free shape or a new block; double-click a block to edit it in place with that kind's normal canvas and inspector; the Code tab shows the selected block's Mermaid.
- One undo stack for the document; edits inside a block are commands on that block's engine, wrapped as one document command.
- Each block is parsed and laid out by its kind; invalid block text leaves that block read-only on its last valid scene, without affecting the rest.

## Mermaid export

- Per-block: each block exports as its own `.mmd` (exact text + sidecar).
- Whole canvas: SVG/PNG/PDF via the existing scene renderer.
- A single flattened Mermaid file is only produced when all items are flowchart-compatible; otherwise the export dialog lists what cannot be represented. No silent loss.

## Python/Graphviz track (parallel, optional)

- Only for the architecture subset (nodes, clusters, labelled edges) of a canvas.
- Python is **generated from the validated model only**, never from document text, and is never executed on open. Output is a generated "Generated Python" view plus export. Pasted Python is parsed (never executed), see Alpana_Specification.md §9.9.
- Rendering uses a bundled Python 3.14 and Graphviz, run as a plain child process on the user's machine, with the plain safety rules: direct argv, no shell, temp directory, timeout, output size cap, `show=False`. No sandbox is built.
- Graphviz layout is a preview only and never replaces the canvas geometry.
- Needs a Diagrams release that supports Python 3.14 (verify before pinning) and licence/icon-rights review of bundled artwork.

### Python track: what exists (2026-12-13)

- `alp_dac::python::generate` (deterministic code from the model), `alp_dac::render::render_png` (runs it: fixed interpreter and `dot` locations, cleared environment, private temp directory, 30 s limit that kills the process group, capped image and messages), a Code-tab "Render preview" button (background thread), and File > Export > Python.
- Runtime for now is the user's: `tools/setup-preview-runtime.sh` creates a venv with `diagrams==0.25.1` at `~/Library/Application Support/Alpana/runtime` (or set `ALPANA_PYTHON`), with Homebrew's Python 3.14 and Graphviz. Verified: Diagrams 0.25.1 installs and renders on Python 3.14.11 with Graphviz 16.1.2.
- Icons and colours: `Item.style` (`fill`, `stroke`, `icon`) in the file; cloud icons from the bundled packs; 639 of them map to checked Diagrams classes (`resources/icon-packs/diagrams-map.tsv`).
- Runtime lookup order: `ALPANA_PYTHON`, a runtime inside the app (`Contents/Resources/runtime/bin/python`, optional `graphviz/bin/dot`), then the default venv. `tools/build-runtime.sh` builds the runtime (`target/runtime`), which `cargo xtask bundle` copies in after `cargo xtask check-runtime` (minos <= 12.0, no outside libraries); `ALPANA_RUNTIME_DIR=<dir> cargo xtask bundle` copies a prepared relocatable runtime into the bundle. **Nothing is bundled by default**: shipping Python, Graphviz (EPL-2.0 plus LGPL libraries) and the Diagrams vendor artwork needs a licence review, a pinned relocatable Python build and Graphviz with its libraries made relocatable, and an app-size decision.

## Platform

macOS 12 Monterey minimum, Apple Silicon only, no Intel slice.

## Phases

1. **Format:** reshape `alp-dac` to the model above (items, links, blocks); keep the tested codec and atomic persistence. Gate: round-trip, bounds and persistence tests.
2. **Canvas:** open/save `.alpdiag`; shapes and groups; one block kind end to end (Flowchart), then all kinds. Gate: edit-in-place and undo tests.
3. **Links** into block elements, block export.
4. **Python track:** generator, then bundled runtime and preview.
5. **Release:** drop Intel from `xtask`/CI, update `check-minos`.

## Non-goals

Arbitrary Python import/execution, generation for types without a node-and-edge model, a sandbox, a remote service.

### Free Hand and Python for Mermaid documents (CRs 1 to 3, 2026-12-14)

- The mixed canvas is created from the New Diagram gallery's **Free Hand** category (card "Free Hand Canvas"); File > New Mixed Canvas is gone. Its Code tab is fixed on Python (toggle greyed out). Mermaid-to-Python conversion is now in scope for node-and-edge types: see Alpana_Specification.md §9.8. The Python side is editable and pasted Python is parsed, never executed (Python can now be pasted and parsed; see Alpana_Specification.md §9.9).

## Phase 2 design: hosting several engines on one canvas

Findings: `Editor` owns one `DocumentEngine`; the canvas reads any `CanvasSource` (`alp-canvas/src/source.rs`), implemented today only by `EngineSource`; `Scene` has no nesting or transform; `ElementId` is unique only within one engine.

Decision: **compose at the `CanvasSource` seam; change no existing engine or kind.**

1. New crate-level type `CanvasDocument` (in `alp-sync`, beside `DocumentEngine`) holds the `alp_dac::Document` plus one `DocumentEngine` per block item, keyed by item id. Block text is loaded with `replace_source`; engines are never shared.
2. New `CompositeSource` implements `CanvasSource`. Its `elements()` flatten each block's elements with ids remapped to `(item_index << 40) | local_id`, positions offset by the block rect, plus native elements for shapes, groups and links. `scene()` translates and scales each block scene's primitives into canvas space (a small `Scene::translated` helper in `alp-render`). Hit-testing then works unchanged.
3. Edits: a canvas action is decoded from the composite id back to `(item, local id)` and dispatched to that block's `Editor` logic, so every kind keeps its own commands, minimal text edits and validation. Edits to a shape, group, link or rect are commands on the `alp_dac::Document`.
4. **One undo stack** at document level: each entry is either `Block(item)` (delegates to that engine's `undo`/`redo`) or `Doc(inverse command)`. Block text is written back into the `.alpdiag` on save and whenever a block engine's revision changes.
5. Invalid block text leaves only that block read-only (its engine already keeps the last valid scene).
6. App: `.alpdiag` opens through the same `open_path`; the tab holds a `CanvasDocument` where a plain `Doc` holds an `Editor`. Code tab edits the selected block's text. Mermaid export per block uses `save_text`.

Slices, each shippable and tested: (a) `CanvasDocument` + `CompositeSource` read-only render of shapes and one Flowchart block; (b) select/move/resize items; (c) in-place block editing and unified undo; (d) links, then all kinds; (e) app open/save and palette.

## Pending work

- **Manual check of the bundled app:** open `target/bundle/Alpana.app` with `docs/examples/mixed.alpdiag`, go to the Code tab with nothing selected and click "Render preview" with the mouse. The same render was already verified through the `ALPANA_PREVIEW=1` dev switch with an empty `HOME`, but the click itself has not been exercised.
- **Rebuild notes:** `target/` is not in git. Run `tools/build-runtime.sh` (needs network, about a minute) and then `cargo xtask bundle`. CI does not build the runtime, so release builds must run the script first.
- **Fonts:** bundled Graphviz draws labels with macOS fonts through CoreText; compare against the Homebrew pango output if label widths look off.
- **Icons without a Diagrams class:** services newer than `diagrams` 0.25.1 fall back to a generic node and are listed as skipped; the AWS mapping was only spot-checked.
- **Owner review of the DAC work:** all slices (canvas, links, icons and colours, Python export, Render preview, bundled runtime) are done and waiting for review. Per CLAUDE.md, nothing further starts until the owner has reviewed.
- **Spot-check the icon mapping:** the 689 AWS/Azure/GCP icons mapped to `diagrams` 0.25.1 classes (`resources/icon-packs/diagrams-map.tsv`) were verified by exact-name rules and a test that imports every class, but only spot-checked by eye.
- **O5 (Enterprise HLD, `docs/ENTERPRISE_HLD_SPEC.md` §12.2), decided:** AWS terms checked 2026-12-12 do not grant bundling of its icons. Owner decision 2026-12-14: keep bundling the AWS icons. No written AWS permission is on file (checked 2026-12-12, §12.2), so the legal risk is the owner's; the import-on-first-use fallback stays available.
- **Stale memory note:** the "ComplexDiag" worktree and branch do not exist; ignore that bookmark.

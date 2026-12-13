# DAC: Diagram As Code (`.alpdiag`)

**Status:** approved direction (see [ADR-0018](adr/0018-alpdiag-and-apple-silicon.md)). Replaces the earlier multi-engine spec.

## Goal

A free canvas where one diagram can mix parts of different diagram types (a Gantt strip beside a flowchart, a sequence snippet beside an architecture group) and every part stays live-editable as its own type. Python/Graphviz output is a parallel, optional track.

## Document model (`.alpdiag`, one UTF-8 JSON file)

- **Envelope:** `magic`, `schema_version`, `doc_id`, `revision`, `items`, `links`. Cap 10 MiB; counts and depth capped (start: 2,000 items, 5,000 links, 32 nesting). Unknown future versions open read-only with bytes preserved; unknown fields in v1 are rejected.
- **Item** = `id`, `rect` (x, y, w, h in canvas points, top-left origin), `z`, and one of:
  - `block`: an embedded **Mermaid diagram of any registered kind**, stored as its normal Mermaid text (with its own sidecar). Edited through the existing `DocumentEngine` for that kind, so parsing, canvas editing and undo are reused unchanged.
  - `shape`: a native free shape (box, ellipse, note, text, icon from `alp-icons`) with label and style.
  - `group`: nests items.
- **Link** = `id`, endpoints (item id, optional element id inside a block, else free point), label, direction, style. Links to elements inside a block follow the element when it moves.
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
- Python is **generated from the validated model only**, never from document text, and is never executed on open. Output is a read-only "Generated Python" view plus export.
- Rendering uses a bundled Python 3.14 and Graphviz, run as a plain child process on the user's machine, with the plain safety rules: direct argv, no shell, temp directory, timeout, output size cap, `show=False`. No sandbox is built.
- Graphviz layout is a preview only and never replaces the canvas geometry.
- Needs a Diagrams release that supports Python 3.14 (verify before pinning) and licence/icon-rights review of bundled artwork.

## Platform

macOS 12 Monterey minimum, Apple Silicon only, no Intel slice.

## Phases

1. **Format:** reshape `alp-dac` to the model above (items, links, blocks); keep the tested codec and atomic persistence. Gate: round-trip, bounds and persistence tests.
2. **Canvas:** open/save `.alpdiag`; shapes and groups; one block kind end to end (Flowchart), then all kinds. Gate: edit-in-place and undo tests.
3. **Links** into block elements, block export.
4. **Python track:** generator, then bundled runtime and preview.
5. **Release:** drop Intel from `xtask`/CI, update `check-minos`.

## Non-goals

Arbitrary Python import/execution, Mermaid-to-Python conversion, reverse conversion, a sandbox, a remote service.

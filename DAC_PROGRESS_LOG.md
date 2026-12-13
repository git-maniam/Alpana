# DAC progress log

Spec: [docs/DAC_SPEC.md](docs/DAC_SPEC.md). Decision: [ADR-0018](docs/adr/0018-alpdiag-and-apple-silicon.md).

## 2026-12-13
- Reviewed the earlier OpenAI-written spec; kept the sound parts (bounded format, atomic persistence, never run document Python), cut the rest (sandbox, conversion UI, 300 lines of repetition) and deleted the sandbox experiment and the 48 uncompiled draft tests.
- Owner decisions: mixed-shape canvas is the target with live-editable blocks; `.alpdiag` with Mermaid export; Python+Graphviz in parallel; macOS 12+, Apple Silicon only, Python 3.14.
- Phase 1 done: `alp-dac` now models the `.alpdiag` canvas (items: block/shape/group, links with optional in-block element endpoints, rect in canvas points, nesting depth 32, 2,000 items, 5,000 links, 1 MiB per block, 10 MiB file). Magic is `alpana.diagram`; the prototype node/edge/cluster schema is gone (never shipped, no migration). Codec and atomic persistence unchanged. 21 tests pass, fmt and clippy clean. Not connected to the app.

## Next
1. Phase 2: app integration. Open/save `.alpdiag`, free shapes and groups on the canvas, then one block kind (Flowchart) edited in place through its own `DocumentEngine`; then all kinds. Needs a design pass on how the canvas hosts several engines and one undo stack.
2. Phase 4 (Python track) can start in parallel as a generator over the same model. Drop Intel from xtask/CI at phase 5.

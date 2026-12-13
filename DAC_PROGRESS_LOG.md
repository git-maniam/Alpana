# DAC progress log

Spec: [docs/DAC_SPEC.md](docs/DAC_SPEC.md). Decision: [ADR-0018](docs/adr/0018-alpdiag-and-apple-silicon.md).

## 2026-12-13
- Reviewed the earlier OpenAI-written spec; kept the sound parts (bounded format, atomic persistence, never run document Python), cut the rest (sandbox, conversion UI, 300 lines of repetition) and deleted the sandbox experiment and the 48 uncompiled draft tests.
- Owner decisions: mixed-shape canvas is the target with live-editable blocks; `.alpdiag` with Mermaid export; Python+Graphviz in parallel; macOS 12+, Apple Silicon only, Python 3.14.
- `alp-dac` currently has the old node/edge/cluster schema, codec and atomic persistence (24 tests pass). Not connected to the app.

## Next
1. Phase 1: reshape `alp-dac` schema to items/links/blocks, keep codec and persistence tests green.
2. Then follow the phases in the spec. Drop Intel from xtask/CI when phase 5 starts.

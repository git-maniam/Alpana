# Diagram as Code: implementation map and technical work plan

Status: planning and investigation, not an approved architecture or shipped feature. Baseline: `DAC` at `009822b`; `main` may evolve independently. Reconcile the file map against the current branch and incoming main changes before implementing. This document supplements [the design spec](ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md), [feasibility report](DAC_PHASE_0_FEASIBILITY.md), and [progress log](DAC_PROGRESS_LOG.md). Paths below are repository-relative. Existing paths are verified integration candidates, not a claim that every one must change; proposed files and APIs are illustrative and subject to an ADR.

## Product outcome and boundaries

- Keep all Mermaid diagrams source-first and compatible. Add an opt-in, separately identified managed architecture diagram, saved as a versioned `.alpdiag` envelope; native canvas editing updates its authoritative graph. Generated Python is a read-only, explicit export, not the source of truth.
- Proposed preview uses a separately sandboxed helper and pinned Python, Diagrams, Graphviz, and assets. Disable the preview if the isolation boundary cannot be proven. Never execute user-provided Python or use a plain child process as a sandbox.
- MVP: new managed diagrams, a small approved generic/provider catalog, groups and labeled edges. Mermaid conversion, automatic engine switches, reverse conversion and editable Python are later phases; no UI may imply that unavailable features work.
- Gates: product scope, managed-source ADR, asset/legal review and platform/security feasibility are unresolved. A local ad-hoc sandbox spike crashed before baseline; it did not demonstrate isolation. A minimum-OS, signed-distribution matrix and independent security review are release requirements.

## Implementation mind map

```mermaid
mindmap
  root((Alpana multi-engine DAC))
    Decisions and gates
      Product pilot and source of truth ADR
      Sandbox and OS feasibility
      Asset licensing and distribution
    Authoritative documents
      Existing Mermaid CST and sidecar
      Managed versioned graph and envelope
      Validation and atomic persistence
      Per-engine undo and revision
    Editing
      CanvasSource adapter
      Native scene and geometry
      Supported palette and operations
      Engine-aware document host and UI
    Code and preview
      Deterministic read-only Python generator
      Versioned approved mapping registry
      Isolated helper and bounded protocol
      Artifact validation and stale job rejection
    Lifecycle
      Open save reopen and recovery
      Engine-aware exports and diagnostics
      Existing Mermaid regression protection
    Future conversion
      Immutable mapping and loss report
      Consent and atomic transaction
      Full-state undo and source snapshot
    Delivery
      Universal signing and notarization
      Dependency pins SBOM and licenses
      Unit fuzz integration and live tests
      Performance and release gates
```

```mermaid
flowchart LR
  ADR[Product / ADR / rights decisions] --> P1[Signed isolation feasibility]
  P1 --> P2[Managed model, codec, history]
  P2 --> P3[Canvas adapter and document lifecycle]
  P1 --> P4[Generator and sandboxed preview]
  P3 --> P5[New managed-diagram MVP]
  P4 --> P5
  P5 --> P6[Explicit conversion, later]
  P6 --> RELEASE[Release gates]
```

The graph describes the intended delivery order; pure model work may be prototyped in isolation while approvals are pending, but should not be integrated as a final architectural decision. Preview is optional for MVP operation; its production availability requires the isolation gate. Conversion is not required for the managed-diagram MVP.

## Existing architecture and file impact map

| Area | Existing file(s) and verified role | Planned change or investigation | Phase |
|---|---|---|---|
| Kind registry | `crates/alp-core/src/kind.rs` defines Mermaid-oriented `DiagramKind`; `crates/alp-core/src/model.rs` contains Mermaid-biased `DiagramModel` and commands | Preserve Mermaid contract; introduce a higher document/engine boundary rather than claiming Python implements Mermaid syntax. Determine exact placement in ADR. New graph types should have stable IDs and independent schema. | 0, 2 |
| Source, history | `crates/alp-sync/src/document.rs` owns Mermaid `DocumentEngine`, source/analysis, history and `save_text`; `crates/alp-sync/src/reconcile.rs` and `sidecar.rs` are Mermaid-ID/sidecar aware | Keep Mermaid behavior; add a sibling managed document and revision/history coordinator. Reuse only proven generic mechanisms; do not coerce JSON into Mermaid text or lose unknown source. | 2 |
| File I/O | `crates/alp-io/src/lib.rs` provides bounded UTF-8 reading and atomic text saving | Add or route through bounded envelope decoding and validated atomic persistence; preserve existing BOM/EOL and Mermaid sidecar behavior. Verify raw unknown-version preservation and external-change behavior. | 2 |
| App lifecycle | `crates/alp-app/src/main.rs` controls tabs, dialogs, open/save, recent files, dirty state and export | Dispatch based on explicit document format; support `.alpdiag` in open/save, titles and save-as; test close/reopen and multi-tab isolation. Preserve `.mmd`/`.mermaid` behavior. | 2 |
| Editor | `crates/alp-ui/src/editor/mod.rs` owns concrete `DocumentEngine`, source cache and code/export integration; `crates/alp-ui/src/editor/source.rs` adapts Mermaid to canvas | Introduce a host or explicit engine variant, managed adapter and cache key including engine/document identity and revision. Avoid broad rewrites. Add read-only generated-code view and engine-aware errors. | 2–3 |
| Canvas | `crates/alp-canvas/src/source.rs` defines `CanvasSource`, elements and actions; `src/view/mod.rs` and `src/view/draw.rs` implement interactions/drawing | First adapt managed state to the existing generic contract; change canvas only where tests show a missing generic capability. Native geometry and hit testing remain authoritative for editing. | 2 |
| Scene/preview | `crates/alp-render/src/lib.rs`, `crates/alp-render/src/svg.rs` define/render native scene | Build managed graph-to-scene projection. Graphviz output is a separate read-only preview, not a replacement for editable scene/hit testing. Extend shared renderer only when a generic primitive is genuinely missing. | 2–3 |
| Icons and mapping | `crates/alp-icons/build.rs`, `docs/adr/0014-vector-icons.md` and existing packs | Inventory existing licensed icons; add versioned, reviewed mappings only for approved resources. Track class and asset provenance/license/digest; don't equate existing Mermaid icon support with Python runtime support. | 0, 3 |
| Export | `crates/alp-export/src/lib.rs` currently targets Mermaid plus icon packs; app export flow is in `crates/alp-app/src/main.rs` | Keep existing export; add a separate deterministic managed Python exporter and explicit native/preview export paths. Validate paths and explain partial multi-file export. | 3 |
| Runtime / broker | No existing Diagrams runtime or OS-isolated render broker | Add proposed dedicated typed protocol, render broker, helper/XPC and tests after the security design gate. Exact new crate/target names TBD. No arbitrary code, paths, URLs, imports or shell. | 1, 3 |
| Packaging | `xtask/src/main.rs`, `Cargo.toml`, `.github/workflows/ci.yml`, `docs/adr/0002-minimum-macos-and-universal-binary.md` | Prototype helper packaging/signing/entitlements; consider nested signing, notarization, pinned runtimes and both CPU architectures. CI must explicitly cover new feature and not imply old-OS testing it lacks. | 1, 6 |
| Security/release | `deny.toml` if present, dependency notices/SBOM location TBD; `qa/REMAINING_WORK_SPEC.md` | Confirm actual repo policy and distribution paths. Review transitive licenses, provider artwork, advisories, update process and live save/quit gaps; document ownership and evidence. | 0, 6 |

## Proposed contracts and data flow

1. **Open:** detect supported file format explicitly; bound file bytes before parsing. `.mmd`/`.mermaid` follow the existing Mermaid path. `.alpdiag` checks magic, schema/engine versions, counts, IDs, cross-references, asset hashes and nesting. Future major versions must preserve original bytes and open read-only where safely possible; malformed input never executes.
2. **Edit:** managed commands apply to a candidate graph with stable IDs. Validate counts, parents, cycles, edges, sizes, finite geometry, typed attributes and supported resources before committing one history entry. Preserve last good document and scene if validation fails. Engine identity and document revision must scope caches and async work.
3. **Native scene:** a managed `CanvasSource`-compatible adapter maps graph, geometry and selection to native canvas actions. Validate again at the document boundary; drag/drop must not bypass capability checks. Managed layout and Graphviz preview layout are independently labeled.
4. **Save/reopen:** encode one bounded JSON envelope containing model, versions and bounded content-addressed assets; write atomically, preserve old file on failure and surface external modifications. Save/reopen restores graph/IDs/versions and history semantics without requiring the renderer. Unknown optional fields require lossless retention or read-only behavior.
5. **Code:** a pure deterministic generator accepts only a validated managed graph and pinned mapping catalog. Escape strings as Python literals, use allowlisted imports/classes, and treat generated text as derived/read-only. Do not import, parse or execute arbitrary user Python in MVP.
6. **Preview:** parent submits a bounded typed request to a separately privileged, authenticated helper. Bound input/output, validate artifact and metadata, carry document ID/revision/job/catalog/runtime hashes, and discard stale responses. Time out/cancel the process tree; no network, arbitrary local files or unsafe fallback. SVG must be sanitized or a validated bounded raster used.
7. **Later conversion:** immutable preflight maps only a proven common subset, reports source-spanned loss, preserves original source/tail/layout, and requires consent. An approved conversion plus pending gesture commits atomically as one undoable transaction; failures, decline and stale revision leave all state unchanged. Reverse conversion requires a separate decision.

## Dependencies and compatibility

| Dependency | Current evidence / proposed action | Gate |
|---|---|---|
| Rust / workspace | `Cargo.toml` sets Rust 2021, `rust-version = 1.100`, `unsafe_code = deny`; `serde` / `serde_json` already appear in existing I/O. Verify exact features at implementation time. | Avoid unnecessary crates; pin and audit any addition. |
| Python and Diagrams | Not integrated in workspace. Research in the design spec discusses Diagrams 0.25.1 and upstream Python requirements; do not rely on host Python or unpinned dynamic installs. | Choose and validate exact versions, offline packaging, maintenance and upstream licenses; test both architectures and supported OS. |
| Graphviz / bindings / transitive packages | Not integrated. Requires native executable/plugins, Python binding and transitive runtime dependencies; version and dependency tree require verification at chosen pin. | Reproducible pinned artifacts, SBOM, security updates, artifact validation, licenses and isolated launch; no PATH discovery or network downloads at runtime. |
| Icon assets | Existing `alp-icons` is useful but provider redistribution rights are not uniformly resolved. | Per-asset provenance, license and permissions; version/digest catalog and fallback behavior. |
| OS/signing | Existing xtask builds Universal 2 and signs app, ad hoc by default. ADR 0002 records Intel macOS 10.12 / Apple Silicon 11.0 targets. | Signed helper prototype, entitlements and actual denial/limit tests on supported targets; unsupported targets must disable preview without silently raising app minimum. |
| CI/test tools | `cargo xtask ci` conditionally skips cargo-deny and the Mermaid oracle if missing; the README lists oracle setup. DAC pushes alone do not match the current main-branch push trigger. | Verify tool presence and CI logs, add explicit mandatory jobs as needed; a green skipped check is not release evidence. |

## Work packages, ordering and done criteria

| ID | Work and probable ownership boundary | Depends on | Exit evidence |
|---|---|---|---|
| W0 | Reconcile `main`/DAC changes; ADR for source ownership, document format and pilot; record product and icon/legal decisions. | Existing spec | Approved decisions; identify exact target platforms and distribution channels. |
| W1 | Investigate signal 5; produce minimal packaged signed helper/XPC experiment using temporary fixtures and no secrets. | W0 platform direction | Baseline succeeds and denial tests are observable; document actual identities/entitlements without exposing credentials. No successful claim from a crash. |
| W2 | Prove protocol limits, no-network/files, descendant isolation, cancellation, memory/CPU/process bounds and failure cleanup on real supported signed targets. | W1 | Reproducible results and independent security review. Unsupported cases fail closed. |
| W3 | Define versioned managed model, validator, codec, golden fixtures and atomic save/reopen, with revisions and per-document undo. | Approved W0 architecture; phase gate | Boundary, corrupt/future version, data preservation and fault tests pass; no Mermaid changes in behavior. |
| W4 | Build engine host, canvas adapter, native scene, UI and file routing; no Python execution needed. | W3 | Create/edit/save/close/reopen/undo/redo across tabs; Mermaid regression suite passes; preview unavailable clearly indicated if W2 unmet. |
| W5 | Curate provider/class mapping, pure generator and code view/export. | W3 and legal/catalog approval | Deterministic golden output, escaping/injection tests and licensing evidence; generated code read-only. |
| W6 | Broker and optional preview with pinned runtime and validated output. | W2, W5 | Stale/cancel/error/failure handling and signed live security suite pass. |
| W7 | Plan/consent/atomic switch and full-state undo for conversion; reverse conversion excluded unless separately approved. | W4–W6 and explicit later-phase approval | C1–C4 of design spec pass, including rollback and original byte preservation. |
| W8 | Distribution, release docs, QA and observability. | Required gates above | Signed universal distribution, supported OS, notices/SBOM, offline behavior, full regression/security/performance evidence. |

Avoid concurrent edits to overlapping files. Example split after design approval: one owner for model/codec, one for isolated helper, one for UI integration after model interfaces stabilize; coordinate branch changes with the ongoing `main` bug fixes. Do not merge `main` or change its worktree without considering uncommitted work.

## Test plan and commands

Commands are planned checks, not claims of execution. Run targeted tests while changing a layer; run broader checks at milestone/release. `--offline` works only when dependencies are already cached. Never install packages implicitly.

| Layer | Candidate command / tests | What to prove |
|---|---|---|
| Formatting/lint | `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --offline -- -D warnings` | Formatting and warnings across workspace; investigate failures rather than weaken checks. |
| Core and storage | `cargo test -p alp-core`; `cargo test -p alp-io`; `cargo test -p alp-sync` | Model validation, size/depth boundaries, corrupt/unknown versions, atomicity, exact Mermaid preservation, history/revision races. Existing `crates/alp-sync/tests/engine.rs`, `undo_props.rs`, `conformance.rs` protect Mermaid. Add dedicated managed codec/history and fault-injection fixtures. |
| Canvas and UI | `cargo test -p alp-canvas`; `cargo test -p alp-ui`; `cargo test -p alp-app` | Adapter actions, undo/redo, palette, mixed tabs, open/save/close/reopen and read-only code. Existing `crates/alp-canvas/tests/graph.rs`, `crates/alp-ui/tests/code_sync.rs`, `journey_architecture.rs`, `qa_regressions.rs`, app tests guard existing behavior. Add managed journey tests and failure cases. |
| Rendering/export | `cargo test -p alp-render`; `cargo test -p alp-export` plus new generator/broker tests | Golden output, deterministic escaping, path and asset safety, preview separation, malformed/stale responses and cache invalidation. |
| Workspace | `cargo test --workspace --offline`; `cargo xtask ci`; `cargo xtask icon-packs --check` | Existing workspace, corpus/oracle, icon packs, clippy, universal build and minimum-OS checks as configured; inspect skips and prerequisites in xtask output. |
| Existing QA | `ALPANA_QA_REPORT=/tmp/alpana-dac-qa.json cargo run --offline --manifest-path qa/qa_runner/Cargo.toml`; `ALPANA_CLI_REPORT=/tmp/alpana-dac-cli.json python3 qa/scripts/run_cli_and_visual_audit.py` | Existing automated regressions; read runner prerequisites and results. These are not sandbox or signed-distribution proof. |
| Sandbox experiment | `python3 experiments/dac-sandbox/run.py` | Current local standalone probe is expected to return inconclusive on the recorded host; do not count termination as denial. Replace or augment only with evidence from a proper signed XPC/helper. |
| Security and fuzz | New bounded model/decoder/protocol/generator fuzz targets; signed live probes for network/files, injections, process descendants, malformed/oversized assets, resource limits, crash/cancel and cleanup. | Require actual denial on each supported target, bounded operation, no unsafe fallback, no source loss; mocks alone insufficient. |
| Release and live UI | `cargo xtask bundle`, `cargo xtask check-minos`, plus signed/notarized distribution and real macOS UI tests. | Architecture and OS matrix, offline use, Finder/file associations, create/edit/save/reopen, interrupted writes, docs, provider licensing and existing QA live checks. |
| Performance | New reproducible 10/100/500/2,000-node benchmarks and Mermaid baseline. | Compare edit latency, preview cold/warm time, RSS, timeout behavior and bundle size against approved measured budgets; do not invent passing metrics. |

Acceptance mapping: design spec R1 is Mermaid regression; E1/P1 persistence; C1–C4 mapping/atomic conversion; S1/S2 security; U1 live UX; B1 distribution; F1 fuzz/determinism. Record OS, architecture, build/signature type, versions, exact commands and outcomes in the progress log and appropriate test artifacts. The existing QA lifecycle issues remain release dependencies even if another agent fixes them on `main`.

## Failure and recovery checklist

- Invalid or too-large input: reject safely with diagnostic, retain raw bytes; never silently truncate.
- Unsupported document/version: show read-only or clear refusal; no destructive resave.
- Failed validation, mapping, user cancellation or stale revision: no model, selection, history, dirty flag or file mutation.
- Save failure/disk conflict: retain dirty state and last complete file; report conflict; test interruption and recoverability without claiming unsupported multi-file atomicity.
- Renderer crash, timeout, invalid/stale output or unavailable sandbox: preserve source and prior preview; no unrestricted execution; clean up descendants and temp files.
- Asset/license/runtime missing: disable only affected capability and explain; no background install or network fetch.

## Resume checklist

1. Read `DAC_PROGRESS_LOG.md` and check `git status --short --branch` in `/Users/rsmaniam/Projects/Alpana-DAC`; preserve all unrelated work. Fetch or compare `main` read-only before integration and revalidate impacted paths.
2. Start at W0/W1: diagnose the signal 5 baseline and build a proper signed helper prototype; record environment, commands and evidence. Keep all experiments isolated and never run untrusted Python.
3. Resolve the ADR/product/pilot and platform/legal gates before treating the managed engine design as approved. Maintain the ordered work packages and relevant acceptance tests as implementation progresses.
4. Update and push the log and this map when findings change. Report exact tests, failures and remaining gates; do not claim feature completion from the planning work.

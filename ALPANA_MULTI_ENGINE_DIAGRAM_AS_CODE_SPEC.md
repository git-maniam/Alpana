# Alpana multi-engine diagram-as-code: architecture and implementation specification

**Status:** proposed; research only. **Repository baseline:** `0a043d7`, inspected 2026-12-12. **Decision owner:** product and maintainers. This is not authorization to implement, execute code, install a runtime, migrate documents, or ship an interpreter.

**Evidence key:** **[R]** directly verified repository behavior; **[U]** upstream documentation/source, version-qualified where possible; **[P]** proposed design/acceptance requirement; **[?]** unverified or requires a prototype. Paths below are repository-relative. Current implementation details and counts are snapshot facts, not future guarantees. Performance budgets are proposed release targets, not measured Python/Graphviz results.

## 1. Executive summary

[P] Keep Mermaid documents on their existing text-first pipeline. Add an **opt-in, architecture-only managed Diagrams (Python) document** behind a new engine boundary. Its bounded structured model is authoritative; its Python is reproducibly generated and initially read-only. A pinned, isolated helper may render only code generated from validated data; never run arbitrary Python supplied by a document. Preserve the original on engine conversion. Graphviz's layout is a preview/export layout, not silently the canvas's editable geometry. If sandbox and packaging gates cannot be met, ship no Python rendering and retain the existing Mermaid editor rather than weaken isolation.

This is **not** a universal replacement for Mermaid or a claim that general Python has a reversible visual representation. Recommend a separately approved native Mermaid/cloud-icon enhancement as the lowest-risk alternative if the product need is simply more icons. Existing Alpana already has architecture-beta, cloud packs, and a visual editor.

## 2. Problem statement and product objectives

Users need architecture diagrams with provider-specific resources, grouped topology and shareable diagram-as-code. Evaluate whether Diagrams adds a sufficiently valuable provider/catalog or Graphviz output to justify its distribution, license, runtime and security costs. Goals: preserve Mermaid behavior; make capabilities predictable; prevent data loss; make engine and conversion costs visible; support mixed AWS/Azure/GCP where legally available; keep editing responsive and offline. Non-goals for MVP: replacing Mermaid, arbitrary Python execution/import, automatic semantic translation for all diagram kinds, perfect layout preservation, unrestricted Graphviz attributes, and a server required for normal use.

## 3. Current Alpana architecture — verified findings

| Concern | Verified evidence and implication |
|---|---|
| Platform | [R] Native Rust 2021 workspace, Rust version in `Cargo.toml`; `crates/alp-app/Cargo.toml` uses `eframe`/`egui` with `glow`, `muda`, `rfd`, and macOS bindings. It is not a web frontend with a Python backend. No Diagrams Python runtime/engine is declared in the app manifest. |
| Source and parsing | [R] `docs/adr/0003-code-is-source-of-truth.md`: Mermaid body is semantic truth; layout/presentation live in a trailing comment sidecar. `alp-sync/src/pipeline.rs::analyze` handles preamble, kind detection, configuration, parsing, diagnostics and highlighting; `alp-diagrams/src/registry.rs` registers 33 kinds, including detected but not necessarily visually editable kinds. |
| Kind/model seam | [R] `alp-core/src/kind.rs::DiagramKind` handles Mermaid headers, `parse`, `plan_edits`, palette, layout and scene; `alp-core/src/model.rs::DiagramModel` explicitly serializes a Mermaid body and applies `ModelCommand` atomically. It is not a language-neutral engine API. `alp-sync/src/document.rs::KindResolver` resolves the Mermaid registry. |
| State and sync | [R] `DocumentEngine` holds body, opaque tail, analysis, parsed model, element IDs, geometry, sidecar, revision, dirty baseline and history (`alp-sync/src/document.rs`). `Editor`, `EngineSource` and `CanvasView` project this state; app `Doc` holds code buffer/debounce (`alp-ui/src/editor/`, `alp-app/src/main.rs`). Invalid source retains last valid visual state while canvas mutations are blocked. |
| Edits and drop | [R] `CanvasView::show` reads `CanvasSource` and emits `CanvasAction` (`alp-canvas/src/source.rs`, `view/mod.rs`); `Editor::dispatch` translates actions to commands (`alp-ui/src/editor/actions.rs`). The engine checks minimal CST edits against a cloned expected model, reparses, and can regenerate canonically. `editor/switch.rs` offers a type-switch precedent, but it is a Mermaid **kind** switch, not an engine conversion; its existing behavior cannot be assumed to satisfy this spec's cross-engine invariant. Structured types use placement/slot contracts, not all-free graph gestures (ADR-0012). |
| Rendering and icons | [R] `DiagramKind::build_scene` constructs native `alp-render::Scene` primitives, projected by `EngineSource`; `Editor::export_svg` and `export_rgba` render this scene. `alp-icons/src/lib.rs` embeds sanitized Iconify packs, aliases and dark artwork with provider terms; `architecture/` handles Mermaid architecture-beta. Mapping these codes to Python classes is not established. |
| Persistence | [R] `DocumentEngine::save_text` writes Mermaid body and sidecar, preserving unchanged opaque tails; `alp-io/src/layout_block.rs` owns framing and hash warnings. `alp-io/src/lib.rs` handles UTF-8, BOM/line endings, 10 MiB cap and atomic file replacement. `alp-app/src/main.rs` owns tab/file dialogs and exports; `alp-export` creates Mermaid plus selected icon packs. |
| Undo and reliability | [R] `DocumentEngine` history stores text and sidecar changes, supports undo/redo/coalescing and revision reconciliation (`document.rs`). `alp-sync/src/engine.rs` includes latest-wins worker generation handling. Neither proves cross-engine atomic conversion or a Python sandbox. |
| Test/security baseline | [R] `crates/alp-ui/tests/` has kittest journeys, canvas tests, parser/unit/property tests, and `qa/qa_runner`; `qa/REMAINING_WORK_SPEC.md` records pending live macOS checks. Existing sanitized SVG/icon paths and file caps do **not** establish containment for Python, Graphviz, untrusted SVG, or imported projects. Do not label them a sandbox. |

The current system's source-first ADR and lossless CST are explicit constraints; replacing them globally would require a new ADR, migration plan and owner approval.

## 4. Diagrams (Python) research findings

[U] The [Diagrams project](https://diagrams.mingrammer.com/) constructs architecture graphs in Python and uses Graphviz. Its [node guide](https://diagrams.mingrammer.com/docs/guides/node) and catalog show AWS, Azure, GCP, Kubernetes, on-premises, generic, networking and other providers. [Clusters](https://diagrams.mingrammer.com/docs/guides/cluster) can nest and connect across boundaries; [edges](https://diagrams.mingrammer.com/docs/guides/edge) expose label, color, and style; [custom nodes](https://diagrams.mingrammer.com/docs/nodes/custom) use local image files. The remote-icon example explicitly downloads a file in Python; do not reproduce that network behavior in Alpana.

[U] Version **0.25.1** is an evaluation baseline, not a promise about future releases. Its [package metadata](https://github.com/mingrammer/diagrams/blob/v0.25.1/pyproject.toml) specifies `~=3.9` (Python >=3.9, <4), Python `graphviz>=0.13.2,<0.21`, Jinja2 and `pre-commit` as a declared dependency. The current [installation page](https://diagrams.mingrammer.com/docs/getting-started/installation) says 3.7+, conflicting with that release's metadata: use the pinned artifact's metadata and test the resolved lock, rather than copying the page minimum. It also requires a **Graphviz executable**, separate from the Python binding. The [0.25.1 implementation](https://github.com/mingrammer/diagrams/blob/v0.25.1/diagrams/__init__.py) accepts `png`, `jpg`, `svg`, `pdf`, `dot`, directions TB/BT/LR/RL and `ortho`/`curved`; its cluster direction implementation notes a limitation. Runtime can open output by default: managed generation must explicitly use `show=False`, controlled filenames and isolated output.

[U] Graphviz [layout engines](https://graphviz.org/docs/layouts/) differ; `dot` is layered and `neato`/`fdp` are different algorithms. [Graphviz formats](https://graphviz.org/docs/outputs/) vary by build; do not equate Graphviz's full format list with Diagrams' allowed formats. [Node positions](https://graphviz.org/docs/attrs/pos/) have engine- and unit-specific semantics; no promise of preserving Alpana free placement or orthogonal routes. [?] Native drawing coordinates, class availability for each asset, dark variants, fidelity, rendering latency and packaged size require pinned-version measurements.

[U] Diagrams' [project license](https://github.com/mingrammer/diagrams/blob/v0.25.1/LICENSE) is MIT; [Graphviz](https://graphviz.org/license/) states EPL-2.0 for current versions. Audit the actual pinned binaries, Python and transitive dependencies, fonts and **each vendor artwork's own terms** independently; project MIT does not grant all trademark/icon rights. Bundle/notarization and macOS 10.12 x86_64 / 11 arm64 compatibility are **unverified**; a modern Python dependency may conflict with those existing deployment targets (`docs/adr/0002-minimum-macos-and-universal-binary.md`). Do not change minimum OS silently.

## 5. Mermaid vs. Diagrams capability matrix

Legend: **F** fully supported within the specified narrow operation, **P** partially supported, **A** approximation, **U** unsupported as a semantic type. F does not mean lossless cross-engine equivalence. Mermaid cells refer to Alpana's verified implemented kinds, not all Mermaid releases; source acceptance and visual editability differ.

| Use/construct | Alpana Mermaid | Diagrams Python | Conversion / qualification |
|---|---|---|---|
| Cloud/multicloud topology | P: architecture-beta and bundled icons | P: documented provider classes and custom nodes | A: catalog, names, icons, group and port semantics differ; prove each mapping |
| Nested groups | P: kind-specific subgraphs/groups | F: nested clusters | P: hierarchy possible; title/style/direction/layout may change |
| Directed/undirected labeled edges | P: syntax depends on kind | P: Graphviz `Edge` attributes | P: operator/ports/styles/arrows differ; verify each endpoint and label |
| Basic flowchart | F for implemented Mermaid flowchart | A: generic nodes/edges | A: pictures are possible, not equivalent Mermaid shapes or interaction semantics |
| Mind map/tree | P: kind-specific support; verify actual editability via registry | A: graph/tree layout | A: hierarchy drawn, no documented mind-map semantic engine |
| Sequence / ZenUML | P: implemented structured models | U as sequence semantics | U: a static graph cannot preserve lifelines, activation, message order or fragments |
| ER/class/state | P: Mermaid parsers/models vary | U as domain semantics | A/U: pictorial graph is not a schema/state machine; block by default |
| Gantt/timeline/packet/journey/event modeling | P: current structured kinds | U as those semantic types | U: no switch for the requested operation |
| Custom images | P: current kinds/assets vary | P: custom node from local image | A: size, format, licensing, path and embedded asset management must be verified |
| Fixed position, routes and styles | P: Alpana sidecar/native scene | P: Graphviz attributes and automatic layout | A: relative layout may change; pinning/portability unproven |
| Comments, directives, CST, unknown Mermaid | F for untouched existing source path | U as equivalent Python semantics | U: preserve original source separately; never silently discard |
| Mermaid-specific symbols, accessibility and semantic validation | P: kind-specific | U / A | Preserve or block conversion; drawing similar shapes is not semantic equivalence |

Other gaps remain, e.g. accurate interactive network routing, standards-grade sequence/ER semantics, editable rich mind-map layouts, and a verified symbol catalog across vendors. Options include extending native Alpana renderers, DOT, ELK, PlantUML or other engines after separate security/license research; they are not automatically supported or recommended here.

## 6. Technical feasibility

A narrow managed graph is feasible in principle: labeled nodes, clusters and edges map to Diagrams abstractions, and generated code can be deterministic. Full Python round trip is not: Python permits imports, loops, functions, arbitrary IO and computed topology. Graphviz provides layout/artifacts, not an editable Alpana scene or stable IDs. Graphviz layouts may vary by binary, fonts, plugins and OS. A feature cannot be called secure merely because its Python is generated; output parsers, images, Graphviz and the helper remain attack surfaces. [?] The release requires experiments on the oldest supported macOS targets, asset redistribution, signing, cold startup, layout extraction and sandbox policy before integration approval.

## 7. Proposed architecture and alternatives

```mermaid
flowchart LR
  U[Native canvas and code UI] --> H[Document host and transaction coordinator]
  H --> M[Existing Mermaid document engine]
  H --> P[Managed architecture document engine]
  M --> C[Mermaid CST and native scene]
  P --> A[Bounded architecture model]
  A --> N[Native editable scene]
  A --> G[Validated deterministic generator]
  G --> I[Isolated helper: Python and Graphviz]
  I --> O[Validated preview artifact]
  M -. explicit previewed conversion .-> A
```

| Alternative | Benefits | Costs / decision |
|---|---|---|
| Extend current native architecture-beta and packs | Existing offline editor, undo, source and rendering; lowest risk | Does not deliver Diagrams Python output. **First evaluate** for icon-only need. |
| Bounded managed Python engine (recommended conditional MVP) | Existing Mermaid unchanged; well-defined conversion and generated interoperability | New engine/persistence, process isolation, dual layout; explicit bounded semantics. Gate on prototype and approvals. |
| Universal canonical model for every Mermaid kind | One conceptual graph | Loses kind-specific syntax, semantics, comments and unsupported constructs; conflicts with ADR-0003. **Reject for MVP.** |
| Direct Mermaid → Python text translation | Small initial surface | Two syntaxes, loss/corrections and round trips become brittle; still needs an intermediate analyzed graph. Reject as primary path. |
| Execute/import arbitrary Python; local subprocess only | Broad user flexibility | Child process alone has user privileges, arbitrary effects and no reliable editable mapping. **Reject.** |
| Remote execution service | Stronger managed isolation possible | Backend, operational and privacy obligations, offline breakage, egress and account consent; optional separate future product, not a default. |
| Generate restricted DOT directly | Avoid Python and package bloat | Not Diagrams Python compatibility; still untrusted native parser and license packaging; separately evaluate rather than market as Diagrams. |

## 8. Component-level design

[P] (1) **Document host** chooses engine from an explicit format discriminator, not content heuristics. (2) **Engine registry** reports kind/capability/version; Mermaid is an adapter around existing behavior, not a rewrite of all kind parsers. (3) **Managed architecture engine** validates model and commands, handles authoritative state/history and emits an `alp-render::Scene` for hit testing/editing. (4) **Mapping registry** versions provider/class and Mermaid/icon mappings; distinguishes class existence, icon license, semantic confidence and directionality. (5) **Conversion planner** returns typed losses and an immutable candidate. (6) **Render broker** enforces policy, generations, deadlines and validated artifacts; UI never executes project text. (7) **Persistence** provides atomic single-file commits and preservation of opaque source for undo/audit. (8) **Diagnostics/UI** provides engine badges, supported palette, error and conversion controls. External helper and Graphviz require a demonstrably constrained OS boundary; a background thread like `alp-sync::Worker` is only scheduling, not isolation.

## 9. Data model and engine abstraction

[P] Do not retrofit every Mermaid model into a lossy universal type. Define a versioned `ArchitectureGraphV1` only for the common subset: document UUID/revision, ordered nodes with stable opaque IDs, `kind`/provider/resource key, label and permitted typed properties; ordered clusters with parent IDs; directed/undirected edges with stable IDs, endpoints and optional labels/approved styles; layout hints and explicit units; asset references by content hash, MIME and license provenance; optional extension map bounded by size. Validate unique IDs, no cluster cycles, finite dimensions, endpoint existence, bounded depth/count and typed enums before any generator. Store engine ID, schema and generator versions separately. Treat unknown required versions as read-only; preserve unknown optional fields byte-for-byte or refuse modification when that cannot be guaranteed.

[P] Conceptual interfaces, **not current Rust signatures**:

```text
EngineId = mermaid | diagrams_python_managed
CapabilityQuery(context, operation) -> Allowed | NeedsConversion(report) | Unsupported(reason)
EngineAdapter: id/version; probe/open(bytes); capabilities(snapshot); apply(snapshot, operation)
  -> Candidate | Rejected(diagnostics); validate(candidate); project_scene(candidate)
  -> Scene; serialize(candidate) -> bytes
ConversionPlanner: plan(source_snapshot, target, pending_operation) -> Plan(report, candidate)
RenderBroker: render(validated_model, request_id, limits) -> Artifact | StructuredError
CommitCoordinator: compare_revision_and_commit(expected_revision, complete_candidate)
```

All `apply` and conversion operations are pure over immutable snapshots until commit; capability queries include selection, parent, engine version, model state, mapping and pending operation. Async output must carry document ID, source revision, generator hash, engine/runtime versions, resource hash and job ID; reject stale/out-of-order results. Native Mermaid semantic authority stays its original text. Any new trait must not force existing `DiagramKind::serialize` to pretend Python is Mermaid.

## 10. Shape and node compatibility model

[P] Versioned catalog rows: `(engine version, operation kind, source kind/property, target class or feature, status F/P/A/U, directional rule, exact preconditions, fidelity losses, icon provenance, tests)`. Default absent/unverified mapping to **U**, not compatible. Separate element semantics from artwork: an AWS icon similarity does not prove class equivalence, permission to redistribute, or supported Graphviz behavior. Parent/child legality, direction, labels, edge style, port and metadata must all pass, including mixed selections and compound operations. Display available icons with search and provenance; do not advertise an unverified provider class or invent a mapping from icon names. User-supplied custom assets require a separate approved workflow and sanitized content-addressed copies; no paths/URLs pass to generated code.

## 11. Engine selection and switching logic

[P] New-diagram gallery offers **Mermaid** and **Diagrams (Python)** with type, editable capability and runtime availability; a persistent editor badge opens engine details and explicit conversion. Defaults: Mermaid for existing/new Mermaid diagrams; no prompt when active engine permits operation (scenarios A/C). On incompatible operation, ask only if (1) it is in the verified common architecture subset, (2) target supports it and (3) a complete plan can be built. Show the requested wording and actions “Switch to Diagrams (Python)” / “Stay with Mermaid”, plus a concise reason and preview. If target also fails, explain unsupported and never propose switch (D). Do not repeatedly prompt for the same declined operation in one gesture; don't silently persist a blanket decision. MVP may show conversion as unavailable until the atomic-switch phase passes its gates.

## 12. Drag-and-drop validation workflow

```mermaid
sequenceDiagram
  actor U as User
  participant C as Canvas
  participant H as Host
  participant P as Planner
  participant E as Target engine
  U->>C: Drop or connect
  C->>H: Proposed operation + document revision
  H->>P: Check active capabilities
  alt Supported
    P-->>H: Allowed
    H->>H: Validate candidate; atomic commit
  else Unsupported by both
    P-->>U: Explain unsupported; no state change
  else Potential target
    P->>E: Build and validate candidate plus operation
    E-->>P: Candidate + losses or failure
    P-->>U: Preview and confirm if allowed
    alt Accept and candidate remains current
      H->>H: Verify revision; commit one transaction
    else Decline, cancel, stale or failure
      H-->>U: Leave original intact
    end
  end
```

[P] Hover/drop feedback may preflight cheaply but must revalidate at commit. No source, dirty flag, selection, history, file or assets mutate on decline, cancellation, parse/render failure or stale revision. Pending operations hold IDs and coordinates, not UI pointers. Concurrent changes cause replan; no partial export or modal reentrancy.

## 13. Mermaid-to-Diagrams conversion

[P] Admit only parsed, error-free, explicitly supported architecture/graph subset; extract an intermediate graph **from** the Mermaid model and source spans, never by executing text. Classify every node, cluster, edge, port, style, directive, annotation, icon, relationship and sidecar field as exact, approximated, omitted or unsupported. A reviewable preview includes counts, source locations, before/after artifact, differences in styling, layout, asset/license and comments. **Block** unsupported semantic content or failed/incomplete mappings. Non-semantic loss may proceed only with explicit per-conversion consent; default focus Cancel. Exact means documented and regression-proven for that mapping, not inferred from visual similarity.

[P] Preserve the exact original bytes, encoding, sidecar/unknown metadata and original path in a recoverable snapshot; default **Save converted copy** with a new filename. Apply pending drop to a detached target candidate; generate restricted Python, validate target graph, check icon references and render in isolation. A render error or user cancel cannot modify the source. On acceptance, atomically switch in-memory engine+model+source+metadata+history as one undoable transaction after revision compare. Undo restores complete original state; redo restores captured candidate without rerunning Python. If switching requires a file write, validate and write target via temp+fsync+rename before associating the tab; no overwrite without explicit confirmation. An undo after Save As must never delete or overwrite either file. Present a clear decision about which document/path is active.

## 14. Diagrams-to-Mermaid feasibility

[P] Reverse conversion is **post-MVP**. For managed graphs only, map proven nodes/edges/groups into a chosen Mermaid kind; produce the same directional compatibility report and block unsupported semantics. Preserve original managed document, Python snapshot, version and assets; never claim lossless reverse conversion for arbitrary Graphviz attributes, computed Python, custom nodes, geometry or styles. Independent edits make reverse conversion a new conversion, not a reliable inverse. Unknown source Python is not admitted by the managed importer.

## 15. Visual/code synchronization

[P] Mermaid retains its existing edit → debounce → analyze/CST → model/scene, and canvas → checked minimal edit pipeline. Python managed mode has a **single model authority**: visual command → validate → history → deterministic generated Python preview → debounced isolated render. Initial code view is read-only with Copy/Export; label it “Generated Python”. Do not write raw editor text back into a structured model.

[P, future] A restricted Python subset could permit literal declarations and known imports only, parsed without execution and with bounded parser input/depth; define an exact grammar, source mapping and rejection UX before enabling editing. A general AST is not proof of safety or equivalence: even [`ast.literal_eval`](https://docs.python.org/3/library/ast.html) warns about resource exhaustion. Unsupported code opens as text-only with **no execution**; optional external editing/rendering remains outside Alpana and requires explicit user choice. Document partial edit behavior, preserve bytes, offer Copy, never silently regenerate unsupported code. A safe parser maps `#` comments and source spans only if it can actually preserve them; otherwise show explicit loss report and fork.

## 16. Rendering and execution architecture

[P] Two render domains: the existing native Alpana scene remains the interactive editor and determines hit testing, IDs and manual geometry; a Graphviz image is a separate read-only preview/export. Do not claim visual positions match. Optional future import of Graphviz JSON/plain coordinates must map units/origin, text bounds, routes and IDs and be tested for each pinned layout; a render output is not automatically an editable model.

[P] Use an authenticated, versioned, local helper with separate privileges and a framed, bounded request/response protocol. Parent sends only validated typed data; helper generates from an allowlist/template or receives a generated, checksum-verified program; no arbitrary imports, user expressions, URLs, paths, env vars, shell commands or Graphviz attribute strings. Use pinned executable paths and direct argv, no shell; no PATH lookup. Separate private temp workspace per job; no home/document credentials/network or shared IPC. Parent authorizes inputs and writes final output itself. Sanitize SVG (links, external refs, scripts, entities, CSS and resource limits) or use bounded raster output; do not rely on SVG image rendering as isolation. Treat Graphviz output as untrusted.

[U] Apple's [sandbox guidance](https://developer.apple.com/documentation/security/discovering-and-diagnosing-app-sandbox-violations) says a direct child inherits the parent's sandbox; it recommends separate helpers/XPC when distinct entitlements are needed. An unsandboxed app launching a child gains no protection by process separation alone. [P] Prototype a separately sandboxed XPC/helper with no network or user document access and explicit transferred bytes; test actual signed behavior on supported macOS versions. Where a strong boundary is unavailable, **disable rendering**; do not fall back to unrestricted Python. Windows/Linux are future platform designs, not implied by this macOS-first app. A remote alternative needs separate privacy and retention approval.

## 17. Security and dependency management

[P] Threats: hostile source/imports, arbitrary Python execution, generated-string injection, DOT/HTML labels, crafted image/SVG, Graphviz vulnerabilities, file traversal/symlink races, malicious provider assets, process trees, CPU/memory/decompression bombs, unsafe cache collisions, forged output, stale jobs and oversized stderr. Enforce UTF-8, typed AST/model, escaped literals, allowlisted classes/attributes, no external image references, validated assets and immutable resource catalogs. Never use `eval`, `exec`, shell interpolation or a Python blacklist as sandbox. Reject unsafe user metadata rather than interpolate it into executable code.

[P] Resource limits are provisional **gates**, not existing capabilities: maximum input 10 MiB, 2,000 nodes, 5,000 edges, cluster depth 32, 16 MiB aggregate validated assets; wall time 10 s per render, 512 MiB memory, bounded processes/output and stderr; one active job per document plus a global concurrency cap. Limits are configurable only within safe ranges; enforce OS-level limits for helper and **all descendants**, kill process group on timeout/cancel, clean private temp, prevent decompression bombs and validate response provenance. Platform feasibility and exact memory enforcement are [?] and block release until proven. A crash leaves original and prior preview intact.

[P] Pin and hash Python, Diagrams, `graphviz` binding, native Graphviz/plugins, Jinja2, `pre-commit` and transitive packages; generate SBOM; audit advisories and licenses; sign/notarize all executables; disable runtime dependency downloads. Verify architecture, min OS, EOL, patch mechanism, reproducible builds, vendor image rights and output attribution. Pin approved class mappings to package and asset digest, not version text only. File-system access and remote asset fetch remain off by default even for a generated document.

## 18. UX and interaction flows

[P] **Selection:** gallery: Mermaid (default) / Python architecture (managed; indicate availability). Per-document status badge shows engine, kind, managed/read-only and rendering status. Existing Mermaid users never see a switch prompt for compatible operations.

[P] **Switch flow:** while dropping an incompatible shape: “This diagram contains elements or relationships that cannot be represented reliably in Mermaid. Would you like to switch to Diagrams (Python) for additional capabilities?” Show actual incompatibility, compatible items, losses and target availability; buttons **Switch to Diagrams (Python)** / **Stay with Mermaid**. Confirmation proceeds to a detailed conversion preview if lossy. Cancel is default; unsupported-both message: “This item isn't supported in this diagram. No changes were made.” Never claim that switching solves a mismatch until validated.

[P] Show conversion result's new engine and copy path, unsaved badge, explicit undo, layout warning, and source-language label. For timeout/crash: “Preview couldn't be generated. Your diagram and previous preview are unchanged.” Diagnostics include source location and remediation without dumping sensitive paths into logs. Disabling Python or missing runtime leaves Mermaid fully usable. Accessibility: keyboard focus, screen-reader descriptions, contrast and no repeated prompt per drag; color is not the only signal.

## 19. Persistence and backward compatibility

[P] **MVP format:** new `.alpdiag` single-file UTF-8 JSON envelope with magic `alpana.managed-diagram`, `schema_version: 1`, `engine: diagrams_python_managed`, generator/runtime catalog version, model, bounded inline content-addressed assets/metadata and optional original snapshot. Embed or omit all assets in one atomic write; do not create an implicitly coupled directory. Binary assets encoded within the 10 MiB total cap for initial proposal; refuse oversized rather than truncate. Store stable IDs, source and layout revisions and integrity checks; validate cross references and asset hashes on read. Version migration must be pure, reversible or save-as-copy; unsupported future major opens read-only with raw bytes preserved. A corrupt/oversized document produces a diagnostic, not execution.

[P] The displayed/exported `.py` is a deterministic **derived** artifact and not the primary editable save file. Header comments identify engine/catalog/generator and model hash but are not trusted for authorization. Export Python only after explicit choice, with safe class imports and graph settings; include a sidecar-free standard runnable example **as a future deliverable**, without promising independent reproducibility when assets/dependencies are missing. Export bundled assets as a separate explicit archive with collision warnings; successful creation of several output files is not a single transaction. Never embed raw arbitrary code in `.mmd` or assume Mermaid ignores Python.

[R/P] Existing `.mmd`/`.mermaid` detection and exact content/unknown layout tail preservation remain unchanged, including CRLF/BOM, version-one compressed sidecars, unknown fields, native icon packs, import/export, undo and errors. New engine selection is stored in the **new** envelope, not a required migration of Mermaid or global preference overriding per-document engine. For Mermaid → Python, preserve raw input snapshot and save target as a different document; any later swap is explicitly user initiated. If the target envelope cannot fit the limits, refuse conversion and retain the original.

## 20. Error handling and recovery

[P] Stable typed categories: `UnsupportedOperation`, `MappingUnverified`, `LossRequiresConsent`, `InvalidSource`, `UnsafeAsset`, `SandboxUnavailable`, `DependencyMissing`, `Timeout`, `ResourceLimit`, `RendererCrash`, `InvalidArtifact`, `StaleRevision`, `DiskConflict`, `SaveFailure`, `UnsupportedVersion`. Each includes user-safe text, optional diagnostic/span, recoverability, job/revision ID and no secrets. Keep previous valid scene/preview and dirty edits; isolate temporary work. Validate disk hash immediately before replacement and warn on change; recognize check/write TOCTOU remains unless filesystem-level guarantees are implemented. Never auto-save generated Python on failure. Atomic commit must include history and active document identity; crash recovery must recover either entire previous or entire new envelope.

## 21. Performance and scalability

[P] Baseline current Mermaid independently on reference Macs before enabling any engine. Suggested, not measured, initial gates: 95th percentile 100-node managed edit validation <50 ms on UI thread; background preview first result <5 s cold / <1 s warm on reference hardware; typing/drag frame budget unchanged and helper never blocks UI; timeout at 10 s. Measure 10/100/500/2,000 nodes and deep clusters, PNG/SVG output size, peak RSS, memory on cancellation, retries, battery and bundle size. A bounded single background queue debounces edits, cancels stale jobs, never reorders commits. Cache only validated artifacts keyed by canonical model + generator, catalog, Graphviz, fonts, asset content, appearance, render settings and OS-relevant versions; invalidation and disk quotas are mandatory. These targets require baselines and product sign-off, not a claim of present performance.

## 22. Test strategy and acceptance criteria

[P] Extend existing test layers; tests marked “live” require signed target OS and cannot be replaced by unit mocks.

| ID | Required case / measurable acceptance |
|---|---|
| R1 | All existing workspace/corpus/golden tests and icon-pack checks pass; open unmodified Mermaid corpus and save untouched byte-identically, including CRLF/BOM and unknown tail. No engine prompts on compatible Mermaid operations. |
| E1 | New managed document saves/reopens with identical normalized model, IDs, engine, source generator version, graph, assets and selection-independent semantics. Unsupported major version opens read-only without data loss. |
| C1 | For every allowlisted mapping and supported version, test properties and endpoints both positive and negative; unmapped vendor icon, unknown class, ports and invalid hierarchy fail closed. |
| C2 | Compatible drop commits once; incompatible target-supported drop produces a preview; target-unsupported produces no switch prompt. Reject/Cancel/Escape leave complete document bytes, revision, geometry, history, selection, dirty flag and disk unchanged. |
| C3 | Accepted switch includes original content and pending operation in **one** undo; undo/redo restore full engine, exact source/tail, geometry and selection. Inject failure at each parse/map/render/save step and revision races: no partial mutation. Lossy/nonsemantic changes require explicit confirmation; unsupported semantic loss blocks. |
| C4 | Test source with comments, directives, accessibility, exotic edge labels, invalid code and sidecar styles: report each item with source span; exact originals always recoverable. Reverse conversion remains disabled in MVP. |
| P1 | File size, dimensions, nesting, asset-count and malformed UTF-8/version boundaries, duplicate IDs, cycles, missing files, symlink traversal, overwrites, disk-full, interrupted save and crash recovery. At every crash point file is wholly old or new. |
| S1 | Generated-string injection (quotes, newlines, Python syntax, Graphviz HTML/URLs), malicious custom images/SVG, untrusted imports, local file/credential/network probes, environment leakage, process spawn, output spoofing and decompression bombs. Verify no prohibited access on signed supported target; a failure blocks release. |
| S2 | Timeout, cancellation, descendant termination, memory/CPU cap, sandbox startup failure, missing or compromised runtime, malformed protocol and stale results; no fallback to unsafe execution. Confirm no residual child processes/files. |
| U1 | Real drag/drop and keyboard flows A–D, repeated decline behavior, undo/redo, read-only generated code, accessibility and error text; live macOS Open/Save/Export and existing regression suite. |
| B1 | Real signed universal app on supported oldest macOS/architecture, quarantine/notarization, offline mode, license/asset audit and no runtime downloads; fail closed on unsupported deployments. |
| F1 | Fuzz model/decoder/compatibility planner/protocol and any future restricted parser with input/depth/time limits; deterministic generator golden tests and repeated-render reproducibility checks per pinned platform. |

The existing QA runner is useful regression evidence, not proof of process isolation. Production gates must include explicit user-data-loss and sandbox escape tests and external security review.

## 23. Risks, constraints and mitigations

| Risk | Impact | Mitigation / residual |
|---|---|---|
| Source truth mismatch | Lost comments/semantics | Bounded managed model; exact original snapshot; explicit loss report and block semantic loss. |
| Malicious Python/native parser | Code execution/data access | Never execute project Python; OS-enforced separately sandboxed helper; fail closed; independent review. Generated Python/Graphviz remain untrusted. |
| Graphviz vs native editor divergence | User sees a different graph | Clearly separate editable native canvas and preview; no silent replacement or auto-import of positions. |
| Multi-resource persistence | Partial writes | Single envelope; export each file atomically and report partial external export; do not claim group atomicity. |
| License/icon mismatch | Cannot legally redistribute | Provenance per artifact and vendor review; allowlist assets; no automatic remote download. |
| Old macOS support | Runtime may not run | Prototype on min OS; optional feature disabled when unavailable; no silent minimum-OS increase. |
| Large feature/maintenance | Hard to safely ship | Stage milestones; defer reverse/general Python; explicit per-phase go/no-go. |
| Existing lifecycle bugs | Existing data loss may persist | Complete `qa/REMAINING_WORK_SPEC.md` live save/quit checks before release. |

## 24. Open questions and decisions required

1. Product owner: Is independent executable Python a must-have, or are existing Mermaid + additional provider icons enough? Is read-only generated Python acceptable in MVP?
2. Maintainers: Approve new managed format/source-of-truth exception and ADR change? Which graph kinds and conversion losses are acceptable? What original snapshot retention/privacy policy and file-size cap?
3. Security/platform owners: Can a signed isolated helper enforce no network, no user files, resource and process limits on each supported macOS target? How are updates, XPC entitlements, App Store and Developer ID distributions handled? **Unverified.**
4. Legal/release: Which Diagrams/provider icons, Graphviz/plugins, Python and transitive binaries may be redistributed, on which terms and with what notices? What min OS is supportable?
5. UX: How should user-disabled minimap/runtime, degraded render, incompatible native-vs-Graphviz layouts and migration choices be shown? Should generated code be editable in a future phase?
6. Engineering: Can safe deterministic Graphviz output include IDs and coordinates usable for selection without depending on unstable SVG internals? Is there a testable stable layout/asset mapping? Which performance targets are realistic?

## 25. Phased implementation roadmap

Estimates are **engineering order-of-magnitude** excluding uncertain sandbox/legal work, not commitments; phases depend on passing the previous gate.

| Phase | Scope / dependency | Complexity | Exit gate |
|---|---|---|---|
| 0: investigate | Existing cloud support, real user need, runtime/license/OS and security feasibility | M; sandbox/legal spikes H | Owner approves ADR, pilot subset and sandbox prototype; no release promise |
| 1: isolation prototype | Fixed typed graph → controlled helper → artifact on signed supported macOS | XL / uncertain | Real deny-network/files/process limits, timeout and attack tests; fail closed elsewhere |
| 2: managed documents | Envelope, schema validation, registry, scene/editor adapter, save/reopen/history | L–XL | Existing Mermaid unchanged; new docs atomic and independently usable without renderer |
| 3: generated preview/export | Deterministic Python, asset mapping, preview, caching and error UI | L | Correct output for pinned subset, no arbitrary code; performance/security gates |
| 4: explicit conversion | Immutable planning, loss UI, atomic compound operation, full-state undo | XL | C1–C4, fault injection and live UX pass |
| 5: optional reverse/restricted editing | Formal grammar, parser limits, reverse conversion | XL / research | Separate ADR and threat review; not needed for MVP |
| 6: release | Universal signed artifact, notices, support docs, live regressions | L | All production gates; supported minimum OS/feature availability explicitly verified |

Engineering owners should split adapters, sandbox, persistence and UX without simultaneous edits to the same files; define fixtures and protocol before implementation.

## 26. Recommended MVP scope

[P] Phase 0 and a security prototype precede any commitment. If approved, first release offers **new managed architecture diagrams only**, with a deliberately small validated catalog of generic nodes plus a small verified subset of AWS/Azure/GCP nodes, clusters and labeled directed edges. Native canvas edits structured graph; `.alpdiag` is authoritative; Python is generated/read-only; Graphviz preview is optional and unavailable when isolation is unavailable. Mermaid remains default and intact. Provide explicit preflight and explanatory rejection for unsupported operations. Do **not** enable automatic switching or conversion until phase 4; the UI must not offer a switch it cannot execute. This defers the requested accepted-switch experience rather than weakening its atomicity/security requirements.

## 27. Final architectural recommendation

Adopt the bounded, per-engine model only after the need for genuine Diagrams Python output is established and an independently reviewed isolation prototype passes. Otherwise extend the existing Mermaid architecture/icons. Existing Mermaid's CST and source-first contract are a product asset; preserve them. Never expose arbitrary Python execution as a shortcut to bidirectional editing. Conversion and native execution are separate product and security gates.

## Architectural decision summary

- Mermaid retains source authority and current format. The new model is bounded and belongs only to managed architecture documents; it does not replace all current kinds.
- `.alpdiag` is the single authoritative new-format file; generated Python and Graphviz imagery are derived. Python source is not executed on open or used as trusted interchange.
- Use atomic candidate transactions with full loss reporting and recoverable original bytes; block unsupported semantic conversions.
- Separate native editor geometry from Graphviz preview; use a fail-closed, OS-isolated helper and pinned dependencies only after proof.

## MVP recommendation

Start with a feasibility/security spike, then opt-in new managed graphs, not conversion of arbitrary Mermaid or Python. Require target-supported operations and avoid unverified capabilities in UI.

## Implementation phases

Approve and perform 0 → 1 → 2 → 3; ship conversion only after 4, defer reverse/editable Python to 5; phase 6 release requires all prior gates. Estimates and ownership are in §25.

## Unresolved questions

Product need and source-editing expectations; approved common graph/mapping coverage; Python/Graphviz macOS minimum-version feasibility; icon redistribution rights; XPC/helper isolation and resource ceilings; representation of original snapshots and loss consent; production performance and offline packaging. None is resolved merely by this specification.

## Production readiness criteria

All §22 gates pass on every supported signed distribution, independent security and dependency/license reviews approve, existing Mermaid lossless and UX regressions pass, live save/quit/native-dialog tests pass, target availability fails closed, recovery is verified under injected failures, conversion preserves complete originals and atomic history, and product owners accept measured performance, limitations and remaining loss reports. Otherwise: **no-go** for the Python engine; Mermaid remains available.

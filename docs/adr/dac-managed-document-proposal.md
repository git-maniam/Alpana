# Managed Diagram-as-Code documents and pilot scope

**Status: Proposed. Owner approval pending.**

This proposal covers document authority, the first supported schema, and a small pilot. The current `alp-dac` crate is a standalone prototype whose codec and persistence can be reused. Its JSON lacks explicit layout units, typed properties and styles, asset provenance, and extension handling. Its current `schema_version: 1` does not promise a stable public format. [Specification, §§7–9, 19, 22, and 24–26](../../ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md) · [Prototype codec](../../crates/alp-dac/src/lib.rs)

## Document authority

Keep Mermaid text and the existing sidecar authoritative for Mermaid documents. Add a narrow exception to ADR-0003 for managed architecture documents. An explicit format header routes `.alpdiag` to the managed engine, where the graph owns semantics and layout. Canvas commands validate a complete candidate before recording an undoable edit. The native scene and read-only “Generated Python” view both derive from that graph. A rendered preview has its own layout and cannot change the editable scene. [ADR-0003](0003-code-is-source-of-truth.md)

## Proposed format contract

| Area | Proposed rule |
|---|---|
| Envelope | One bounded UTF-8 JSON file, with magic `alpana.managed-diagram`, engine `diagrams_python_managed`, an integer schema version, and separate generator and catalog identifiers. Pin the approved catalog by identifier and digest. Persist a graph UUID, graph revision, and layout revision. Runtime version belongs to preview provenance. Opening an editable graph need not load a runtime. |
| Graph | Preserve array order across save and reopen. Use stable opaque node, edge, and cluster IDs unique across those collections. Nodes carry a catalog resource key, label, optional cluster and geometry. Clusters may nest. Edges carry stable node endpoints, direction, and an optional label. Typed properties and styles are closed sets per catalog entry. Begin with the typed fields used by the pilot and add further fields when their semantics and mappings are verified. |
| Geometry and limits | Use top-left origin, x right and y down, in canvas logical points at 100% zoom. Require finite coordinates and nonnegative dimensions. Retain the current 10 MiB envelope, 2,000 nodes, 5,000 edges, 2,000 clusters, and 32-level cluster depth for the pilot. These are validation ceilings. Recheck practical editor performance and drawable coordinate and dimension limits before release. |
| Assets | Use built-in generic symbols for the first pilot. Any enabled inline asset entry must declare SHA-256, allowlisted MIME, and license provenance tied to the approved catalog. Resolve references by digest and verify the bytes before use. Bound asset count, decoded size, and envelope size before decoding images. The 10 MiB file cap includes encoded assets and takes precedence over an aggregate decoded budget. Enable each asset type only after size, content, and rights checks pass. |
| Versions and extensions | Require a stable magic and known engine ID. For a recognized engine with an unsupported schema, preserve the exact bounded file bytes and open read-only. Treat an unknown engine as unsupported and leave its file intact. Reserve a bounded namespaced extension object. Until the codec can retain an unknown extension byte for byte, open documents containing one read-only. Refuse malformed input with a diagnostic. Keep graph semantics independent of generator availability. An unavailable generation catalog or generator disables generation. If the catalog is needed to interpret a graph feature, keep the document read-only until the catalog is available. |

Before publishing the format, record how existing prototype files will open. Recommend a distinct schema version for the first public format if its required fields or semantics differ from the checked-in v1 fixtures. Offer a tested, explicit Save As migration for any prototype version with real files to preserve. Keep the original file intact and show the unsupported-version diagnostic when migration is unavailable. [Prototype fixtures](../../crates/alp-dac/tests/document.rs)

## Pilot and rollout

Start with **new managed architecture diagrams** for an internal pilot. Use `generic.service` and `generic.database` as candidate catalog keys, with nested clusters and labeled directed edges. Support native create, edit, undo, redo, save, close, and reopen. Add read-only generated Python and explicit export once those keys and their edge semantics have verified mappings against a pinned Diagrams release. Undirected edges, extra styles, user assets, arbitrary Python import or editing, and conversion stay outside the pilot. Keep Mermaid the new-document default. Onboard a small provider catalog only after mappings and artwork rights have been reviewed. [Specification, §§10, 15, and 26](../../ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md) · [ADR-0014](0014-vector-icons.md)

The persistence and native editing checks can run with preview unavailable. Enabling Python or Graphviz execution requires the separate signed isolation and platform gates. The sandbox experiment is paused and its previous result was inconclusive. The later Mermaid conversion phase requires a separate decision on snapshot retention and privacy. It must preserve the exact original and default to a new target file. [Feasibility report](../../DAC_PHASE_0_FEASIBILITY.md)

## Acceptance and owners’ decisions

- Format owners approve the ADR-0003 exception, prototype version policy, and caps. Golden fixtures cover graph identity, order, geometry, version handling, unknown extensions, and deterministic save/reopen. Asset fixtures cover references, hashes, MIME, bounds, and path rejection before assets are enabled.
- Product confirms that read-only generated Python meets the need and approves the generic catalog and the criteria for provider expansion. Each offered command and mapping has a positive test and a rejection test.
- Persistence tests exercise external edits, interrupted saves, and failures before publication. Save/reopen works with preview disabled. Tests distinguish atomic file publication from power-loss durability and the remaining external-writer race. Keep exact-byte Mermaid round trips and current corpus regressions green.
- Release and platform owners verify signed helper isolation, dependency pins and licenses, and supported target builds before enabling preview. A renderer failure preserves the document and last valid preview. [Implementation work packages](../../DAC_IMPLEMENTATION_TECH_SPEC.md) · [Acceptance test plan](../../DAC_TDD_TEST_PLAN.md)

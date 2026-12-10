# 0009: Flowchart end to end: command model, document engine, layered layout

**Status:** accepted

- **Commands.** One `ModelCommand` enum serves every diagram type (`AddElement`, `RemoveElements`,
  `SetProperty`, `Connect`, `Reconnect`, `Reparent`, `SetDiagramProperty`, `Batch`). Properties are
  generic `PropKey`/`PropValue` pairs whose keys come from each type's palette and inspector schema.
  Geometry changes are not model commands; they go through `DocumentEngine::apply_layout`.
- **`DiagramModel`** (in `alp-core`) is the only view of a model that shared code has:
  `elements()`, `property()`, `apply()`, `serialize()`, `source_spans()`, `remap_ids()`. A kind
  implements `parse`, `plan_edits`, `palette`, `inspector_schema`, `auto_layout`, `reroute` and
  `build_scene` on `DiagramKind`; the defaults do nothing, so a type can be added one hook at a time.
- **Canvas to code.** `DocumentEngine::apply_command` applies the command to a clone of the model
  (the expected model) and asks the kind for `plan_edits`. The edited text is parsed again and must
  serialise to the same canonical text as the expected model; otherwise the body is regenerated
  canonically (release) or the call panics (debug). The flowchart planner also verifies its own plan
  and returns `None` when it does not hold, so a missing plan is the normal safe path and a failed
  plan is a bug. Commands without a safe minimal edit (reparent, batches, chains, comma lists) fall
  back to regeneration, which keeps the preamble but normalises the body.
- **Undo** stores one replaced text region plus the changed sidecar entries (ADR-0004). Undoing
  everything restores the original text byte for byte.
- **Reconcile** matches by Mermaid id, then by (kind, endpoints, label), then by ordinal; matched
  elements keep their `ElementId` through `remap_ids`. New elements are placed incrementally next to
  their neighbours, or the whole diagram is laid out when more than half is new.
- **Flowchart layout** is `alp-layout`, a layered (Sugiyama) engine with plain `u64` ids and no
  dependency on `alp-core`: DFS cycle breaking, longest-path ranking with tightening, dummy nodes for
  long edges and labels, barycentre sweeps with transposition, hierarchical clusters, barycentric
  coordinate assignment with an exact separation projection, direction transforms and polyline
  routing. It is not Brandes-Köpf (the spec's wording); orthogonal routing and Brandes-Köpf move to
  M4. 500 nodes lay out in about 22 ms in release.
- **Measuring text.** Layout and scene building both use `TextMeasurer`; the app supplies egui font
  metrics, tests use `ApproxMeasurer`.
- **Serializer order.** Per scope: `direction`, node declarations, nested subgraphs, edges, edge
  metadata; then `classDef`, `class`, `style`, `linkStyle`, `click`, passthrough. Nodes that only
  appear as edge ends are not declared separately.
- **Shapes.** `shapes::SHAPES` is the single catalogue (53 names plus icon and image) that drives the
  parser, the palette, the shape picker and `shape_paths` (outlines per `ShapeGeom`).
- **Oracle.** All 116 flowchart corpus documents re-serialise to text that the pinned `mmdc` renders
  (`cargo test -p alp-diagrams --lib serializer_output_renders -- --ignored`).

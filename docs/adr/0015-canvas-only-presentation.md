# 0015: Canvas-only presentation in the layout block

**Status:** accepted (extends ADR-0003 and Appendix E; Enterprise Diagrams (HLD), M-HLD step 6, spec `docs/ENTERPRISE_HLD_SPEC.md` §5)

ADR-0003 says code is the source of truth for semantics and the layout block for geometry.
`architecture-beta` has no syntax for dotted, dashed or curved edges, colours, or group frame
styles, and Alpana must not invent Mermaid syntax. Those choices are presentation, not meaning.

## Decision

- **The layout block stores presentation too.** Appendix E gains two optional, additive
  top-level fields (a `v: 1` file from an older Alpana, without them, stays valid; unknown fields
  are still preserved):
  - `preset`: a string naming the document's look (a vendor preset such as `aws`);
  - `style`: `{ "<layout key>": { "<property>": "<value>" } }`, string pairs the diagram type
    interprets. Nested concepts use dotted names (`frame.stroke`, `shape.stroke`).
- **The engine stores, the kind interprets.** `LayoutSidecar` carries `preset` and `style`
  (`alp-core::StyleMap`); `DocumentEngine::set_style` / `set_preset` change them, and
  `SceneContext::styles` hands them to `DiagramKind::build_scene`. No shared code knows a property
  name; Architecture reads `line`, `curve`, `width`, `color`, `labelT`, `frame.*`, `shape.stroke`.
- **The Mermaid text is never touched** by a style change: `set_style` is a sidecar-only command,
  so an unchanged body stays byte-identical (release gate §16.3).
- **Undo and redo** come from the sidecar delta that already restores positions: `SideRest`
  holds `preset` and `style`, so one undo step restores them exactly. `coalesce` merges the steps
  of one gesture.
- **Reconcile.** After a code edit styles move with their element by the usual matching (id, then
  kind and endpoints, then ordinal) and are keyed by the new layout key; those of removed
  elements are dropped.
- **Saving.** A document with only styles or a preset (no positions) still writes its block
  (`render_tail` and `same_content` consider both). The writer emits styles in model order with
  sorted properties, so the file does not depend on the order they were set in.
- **Fidelity (spec §5.3).** Alpana's canvas and its SVG, PNG and PDF exports draw every style.
  Exporting as Mermaid text, or sharing the `.mmd` without its block, loses them, and the meaning
  of the diagram never depends on them. The confirmation before dropping them belongs to the export
  step (M-HLD step 9).
- **Vendor icons carry no style.** Their colours are fixed by the vendor's terms; the scene
  ignores a style property that would recolour one (only `shape:` icons take `shape.stroke`).

## Consequences

- Every `SceneContext` literal gained a `styles` field (`alp_core::no_styles()` for scenes built
  without a document).
- Not yet built (M-HLD step 7, with the inspector): the controls that set a style, the preset
  status chip, `shape.fill` and `shape.text`, and resizable `shape:` services.
- Edges are hit-tested on their orthogonal route even when drawn `curved` or `straight`.

# 0028: Foreign shapes in a Mermaid diagram

**Status:** accepted (CR-004; amends ADR-0013 and ADR-0015; spec §7.6, §8.3, §9.8)

ADR-0013 turns a document into another diagram type when the user drops a shape from "Other Shapes",
and keeps the old body as `%%` comments. For a Flowchart that comments out the whole drawing. Users
want the shape on the same canvas and the rest left alone.

## Decision

- **A foreign shape is a shape of another kind that lives only in the layout block.** The Mermaid
  text is never touched, so it stays valid and byte-identical. The model, the parser and the
  serializer do not know foreign shapes.
- **Storage.** `LayoutSidecar.foreign` maps keys `fx1`, `fx2`, ... to `ForeignShape { kind, item,
  name, label, rect }`; `LayoutSidecar.foreign_links` maps `fl1`, ... to `ForeignLink { from, to,
  label }`, where an end is a layout key of a model element or a foreign key. The block fields are
  `foreign` and `foreign_links`, written only when not empty (a block without them is unchanged, and
  an older Alpana keeps them as unknown fields). Unlike positions they are not filtered by the
  model's keys.
- **Element ids.** `FOREIGN_TAG` (bit 61) marks the id of a foreign shape or link, next to
  `DRAFT_EDGE_TAG`. No such id reaches `ModelCommand` or `engine.element()`: `dispatch_foreign` in
  `alp-ui` splits them out first, and model-only actions (reparent, insert in edge, reconnect)
  are refused with a message. Connect-to-new from a foreign shape to an item of the host kind adds
  that node to the model and a foreign link from the shape to it (QA-022).
- **Untrusted content.** The reader keeps an entry only if its kind is registered, the item is in
  that kind's palette, the label is at most 64 KB, the rectangle is finite, and fewer than 2,000
  shapes were read. The display name comes from the palette, not the file.
- **Undo and saving.** Foreign data is part of `SideRest`, so every change is an ordinary sidecar
  change: undoable, coalescing, and re-saved byte-identically when unchanged. Code edits and type
  switches leave foreign shapes alone; a link to a model element follows its key and is dropped
  when the element is gone.
- **The question.** Dropping a shape of another kind on a document that has content and whose type
  has Python (`python_target()` available) asks: "Adding <Shape> breaks Mermaid standards, but
  Python (Diagrams) code will still be available. Is that okay?" Yes adds the shape (80 by 60,
  centred on the drop point) and opens its label editor; No (the default) and Esc change nothing.
  A blank or header-only document still just becomes the other type (ADR-0013). Edge styles and
  insert-in-edge keep the ADR-0013 type switch.
- **No Python, no foreign shape.** A host without Python (Sequence, Gantt, Pie, ...) refuses the
  drop with a message, because the shape could not be kept anywhere but the layout block and no
  output would include it.
- **While a foreign shape exists** the Code tab's Mermaid option is disabled (tooltip says why) and
  Python is shown; Mermaid and Markdown export are disabled; the Code tab's preview pane says Mermaid
  cannot draw the diagram and offers only the Python preview (CR-005); the Problems panel has one warning per shape ("<Name> (<Kind>) is not Mermaid;
  only Python includes it."). Deleting the last foreign shape, or undoing its addition, turns all
  of that off.
- **Python.** `alp_sync::python::program_for_document` / `for_document` add one node per foreign
  shape and one edge per foreign link after the nodes of the model. The Code tab, the Render
  preview and Python export use them.
- **Redraw.** Applying Python through the redraw dialog (ADR-0026) draws every node, foreign shapes
  included, as a node of the new text, so it clears the foreign shapes in the same undo step; the
  dialog says how many.
- **Drawing.** The canvas draws the kind's own `icon_scene` fitted above the label, inside a thin
  dashed outline (`Scene::fitted`), and foreign links as straight lines between the outlines with
  `alp_render::edge::edge_prims`, so the markers and line type are those of the armed edge item.
- **Link style (QA-027).** A `ForeignLink` also stores `line` (`solid`, `thick`, `dotted`,
  `invisible`), `start` and `end` (`none`, `arrow`, `circle`, `cross`), taken from the `line`,
  `start_marker` and `end_marker` of the armed edge item, or of the draft connector that was
  promoted. With no style chosen the end is an arrow. The block writes them only when not the
  default, so an old file loads as before; the reader replaces unknown words by the default. A
  link with only a start marker is emitted in Python from `to` to `from`. The connector is redrawn
  from the shape rectangles on every revision, so a moved shape or Auto Arrange re-routes it.

## Consequences

- ADR-0015's rule "the layout block holds presentation only" now has a second kind of content:
  shapes that exist nowhere else. Deleting the block loses them (the Mermaid is unaffected).
- Foreign shapes have no inspector fields beyond the label, and cannot be grouped or reparented.
- SVG, PNG and PDF export draw the model only for now.

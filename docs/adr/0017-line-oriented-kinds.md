# 0017: Line-oriented kinds share one engine (`linedoc`)

**Status:** accepted (extends ADR-0007 and ADR-0012)

Twelve diagram types are one statement per line, optionally nested by indentation or braces:
Pie, XY Chart, Radar, Sankey, Treemap, Venn, Mindmap, Ishikawa, Wardley, Cynefin, Tree View and C4.
Writing a parser, model, serializer and edit planner for each would have repeated the same
code twelve times, so they share `crates/alp-diagrams/src/linedoc/`. It is shared code inside
`alp-diagrams`, not a kind: it never names a concrete type, and kind files still never import each other.

## The contract

A kind is a `Grammar` (types in `linedoc/mod.rs`): how one line parses into an item, how an item
prints, how a command builds a new item, and what the canvas shows (layout, scene, gestures).
`LineKind<G>` turns it into a `DiagramKind`. The engine provides:

- a lossless parse where every statement keeps its source line (comments, blank lines, `accTitle`
  and unmodelled lines stay byte for byte);
- the `DiagramModel` (`LineModel`): a header plus statements with a depth, elements derived from them;
- command semantics: add, remove, set property, reorder, reparent, connect, batch, all atomic;
- a minimal-edit planner that diffs the statements before and after a command (longest common
  subsequence by id) and emits edits only for the lines that changed. The engine verifies each
  plan by re-parsing, so a wrong plan falls back to regeneration instead of corrupting text.

## Decisions

- **Geometry is derived** (ADR-0012): the sidecar stores only the camera. A drag reaches the model
  through `placement_command`, so a Wardley drag writes `[visibility, evolution]` and a C4 drag
  changes only statement order or boundary.
- **Parts**: `LineItem::parts` makes sub-elements (the points of a series, the values of a radar
  curve, the two ends of a Sankey flow) selectable and draggable. Their ids live in `Entry.parts`.
- **Ids**: the header has the reserved id `1<<61`; statements that are not elements (decorations,
  closing braces, `classDef`) use `1<<60` and up, so engine renumbering never collides with them.
- **Hooks** for what is not local to one line: `normalize` (pad curves when an axis is added, drop
  links whose component is gone), `check` (refuse a command and roll it back), `set_hook` and
  `set_part_hook` (a rename that rewrites other lines), `trailing` (a block's closing brace),
  `needs_more` (multi-line statements), `prefix` (tree-drawing characters), `outdent` (closing braces).
- **Branch hooks (CR-008)**: a tree kind sets `Grammar::branches()` so that `Connect` is a re-parent
  instead of an edge statement. The model refuses self, cycles and no-ops itself; `can_branch`
  holds the kind's own parent rule (Tree View folders, Treemap sections, Ishikawa not the effect).
  `DiagramKind::branch_connector()` tells the canvas that the connector has no free end.
- Mermaid's own limits stay Mermaid's: C4 has no free positions, Venn is a ring layout, `horizontal`
  XY charts keep the keyword but are drawn vertically. A diagram feature Mermaid cannot carry is a
  job for the Diagram-as-Code (Python) route.

## Consequences

Adding another one-statement-per-line type is a grammar, a scene and tests. The per-kind gate is
the conformance test over the type's corpus, the `mmdc` oracle, and the QA sweeps in `alp-ui`.

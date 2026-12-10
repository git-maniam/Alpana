# 0004: `DiagramKind`, commands and undo

**Status:** accepted

One `DiagramKind` per diagram type in a `DiagramRegistry`; shared code never special-cases a type.
`DiagramKind` gains `plan_edits(before, cst, cmd)` so commands map to minimal text edits.
Model changes use one serde `ModelCommand` enum; moves use a separate `LayoutCommand`.
Undo entries store the inverse text edits plus the inverse sidecar change.

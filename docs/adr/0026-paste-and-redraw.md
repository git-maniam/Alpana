# 0026: Paste and redraw

**Status:** accepted (spec §9.9)

Pasting into the Code tab changed the document without a check, and the Python side was read-only.
This ADR makes pasted code a reviewed change and lets pasted Python become a diagram.

## Decision

- **Pasting into the Code tab asks before redrawing.** The dialog offers **Redraw** or **Keep old
  code**. Keep restores the exact old text and caret. Threshold: 40 bytes or a line break.
- **Python is parsed, never executed.** `alp-sync` `python_parse` reads a fixed safe subset of the
  graphviz and diagrams APIs. Everything else is skipped and counted. Input is untrusted.
- **Type-neutral graph.** `alp_core::ImportGraph` carries parsed nodes and edges for any kind.
- **`DiagramKind::import_graph`** (Flowchart implements it) and **`convert::replace_from_graph`**
  turn a graph into a document.
- **Free Hand canvases** map the graph to canvas items (shapes, groups and links).

## Addendum: the type of the redrawn document

`convert::import_from_graph(body, graph, current)` asks the document's own type first
(`DiagramKind::import_graph`; Flowchart, Class, State, ER, Architecture, Mindmap and Tree View
implement it) and falls back to Flowchart when the type cannot write a graph or its text does not
parse. Shared helpers on `ImportGraph` (`ids`, `outline`) keep the kind files small.

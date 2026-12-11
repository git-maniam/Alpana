# 0010: M4 contracts, the graph-like crate, Grid Layout as a wrapper

**Status:** accepted (refines ADR-0007's home for the graph-like grammar and ADR-0009's command
model)

M4 adds nine FreeGraph-family types (Grid Layout, Swimlanes, Agentflow, Class, State, ER,
Requirement, Use Case, Block). This record covers the shared pieces they need.

## `alp-graphlike`

ADR-0007 puts the graph-like grammar in `alp-mermaid-common`. That cannot work: the engine
implements `alp-core`'s `DiagramModel`, and `alp-core` already depends on `alp-mermaid-common`, so
the dependency would be a cycle. The engine instead moves into a new crate, `crates/alp-graphlike`,
above `alp-core` and below `alp-diagrams`:

- the lexer, `GraphModel`, parser, serializer, planner, apply, scene with hooks, layout adapter,
  shape catalogue and outlines, shape icons, palette and inspector builders;
- a `Dialect` value parameterises it, so `flowchart.rs`, `swimlane.rs` and `agentflow.rs` each
  become a dialect plus their own layout, scene and palette code.

The move is behaviour-neutral: Flowchart output stays byte-identical. Kind files still never
import each other; they import `alp-graphlike` like any shared crate. The six grammars that are
not graph-like use `alp-mermaid-common::{scan, styling, ident, text}` and
`alp-render::{mermaid_theme, edge, uml, basic_shapes}`.

## Contract changes in `alp-core`

- `ModelCommand::Reorder { id, before }` moves an element within its container's statement order
  (lanes, Block reading order). It was part of the command model in the execution plan but never
  added. Flowchart answers `ModelError::Unsupported` until its subgraph blocks implement it.
- `DiagramKind::placement_command(model, geometry, moved, measurer) -> Option<ModelCommand>` is the
  model change that a finished move or resize stands for, for types where position is semantic
  (Grid Layout cells, Block column spans, lane order). The default `None` keeps geometry in the
  sidecar.
- `DiagramKind::derived_geometry() -> bool`: all geometry is computed from the model (Grid Layout,
  Block). The engine lays the whole diagram out after every change, ignores and never writes
  sidecar positions for it, and a drag only takes effect through `placement_command`; without one,
  or if the command is refused, the shapes snap back.
- `ParseInput::base: Option<&'static dyn DiagramKind>`: for Grid Layout, the kind whose header
  starts the document (spec §9.6 rule 3). The pipeline fills it from `Detection::Known { base }`.
- `alp_core::plan_check::checked_plan(text, edits, expected, reparse)`: a planner applies its own
  edits, re-parses and compares with the canonical body it expects. A wrong plan becomes `None`
  (canonical regeneration) instead of a debug panic in the engine.

`DocumentEngine::apply_layout` uses the contracts. For a kind with sidecar geometry the rectangles
are stored first, then `placement_command` runs; the rectangles and the command are one undo
entry (the same coalesce key merges consecutive drags). For a derived kind the command (if any)
is applied and the layout is recomputed. Nothing in shared code names a concrete kind.

## Grid Layout is a wrapper kind

`grid_layout` has no header of its own: `layout: grid` plus a grid-capable header selects it. It
parses with the base kind (`ParseInput::base`) and delegates every `DiagramModel` call to it. On
top it adds cell placement, orthogonal routing and track guides, and it has derived geometry. M4
edits placements only inline (`@{ row, column }`), so only the Flowchart and Agentflow bases are
editable; other bases are drawn from `config.grid.placements` and are read-only for placement.

## Kind folders

ADR-0007's one-file rule gets a documented exception for size. Class, State, ER, Use Case and
Block, each projected above 1,500 lines, are `<kind>.rs` plus a private `<kind>/` folder of
modules (`model`, `parser`, `serialize`, `plan`, `scene`, and so on). `<kind>.rs` keeps the `//!`
header, the `DiagramKind` impl and the `KIND` constant, so "open the kind's file" still starts the
debugging. Requirement, Swimlanes, Agentflow and Grid Layout stay single files. Nothing outside
`<kind>.rs` and `<kind>/` may depend on a kind's modules.

## The conformance suite is the acceptance 2 to 4 gate

`crates/alp-sync/tests/conformance.rs` reads the registry and runs every kind that has a parser
over its corpus, so kind workers only write tests specific to their type. Per valid file it checks:

1. no `Error` diagnostics;
2. the canonical serializer is idempotent;
3. element summaries survive a round trip;
4. an unchanged document saves byte-identical;
5. every element has geometry and the scene is not empty;
6. ids, layout keys, ends, parents and spans are consistent;
7. no prefix of the file panics the parser;
8. a label edit changes exactly one line without regenerating.

`corpus/<kind>/INVALID` (`file<TAB>code` per line) lists files that must give an error with that
code. `crates/alp-sync/tests/oracle_kinds.rs` (`oracle_canonical_output_renders`, run by
`cargo xtask oracle`) renders originals and canonical output with the pinned `mmdc`, and the
originals that fail to render must be exactly those listed in `INVALID`. Known gaps of a kind are
listed in the suite's `KNOWN_GAPS` with their owner; a gap that stops failing must be removed.

Check 3 compares the first round trip as a set, because the canonical order puts nodes before
edges, and requires the second round trip to keep the order. Corpus `expected.json` (spec §16.2)
is replaced by per-kind `insta` model snapshots plus `INVALID`.

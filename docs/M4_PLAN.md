# M4 plan: the FreeGraph family

Scope (spec §17): Grid Layout, Swimlanes, Agentflow, Class, State, ER, Requirement, Use Case and
Block, plus Brandes–Köpf coordinates and orthogonal edge routing in `alp-layout` (deferred by
ADR-0009). Exit: acceptance 1–4 of §16.3 for these nine types.

## 0. Decisions

- **New crate `crates/alp-graphlike`.** The flowchart engine moves there without changes:
  lexer, model, parser, serializer, planner, apply, scene, layout adapter, shape catalogue and
  outlines, shape icons, palette and inspector builders. A `Dialect` value parameterises it.
  `flowchart.rs`, `swimlane.rs` and `agentflow.rs` become a dialect plus their own layout, scene
  and palette code.
  - ADR-0010 records why the engine cannot live in `alp-mermaid-common`: it implements
    `alp-core`'s `DiagramModel`, and `alp-core` already depends on `alp-mermaid-common`.
- **Shared helpers for the six grammars that are not graph-like:**
  `alp-mermaid-common::{scan, styling, ident, text}` and
  `alp-render::{mermaid_theme, edge, uml, basic_shapes}`. Kind files import these and never
  each other.
- **Grid Layout is a wrapper kind.**
  - It parses with its base kind (the new `ParseInput::base`) and delegates every model call to
    it. On top it adds cell placement, orthogonal routing and track guides.
  - M4 edits placements only inline (`@{ row, column }`), so only Flowchart and Agentflow bases
    are editable.
  - Other bases are drawn from `config.grid.placements` and are read-only for placement.
- **`alp-core` contract additions:** `ModelCommand::Reorder`, `DiagramKind::placement_command`,
  `DiagramKind::derived_geometry`, `ParseInput::base` and `plan_check::checked_plan`.
  - Nothing else in shared code changes shape.
  - Flowchart behaviour and output stay byte-identical until U-L3 switches the default layout.
- **One test suite for every kind with a parser.** `alp-sync/tests/conformance.rs` and
  `alp-sync/tests/oracle_kinds.rs` read the registry and cover acceptance 2–4 for every such
  kind. Kind workers only write tests specific to their type.
- **Layout.**
  - Brandes–Köpf coordinates and orthogonal channel routing for layered layouts.
  - A free orthogonal router for reroute after a drag and for grids.
  - Lane partitions for Swimlanes and generic label placement.
  - All of it lands behind new `Options` fields with the old defaults. U-L3 makes it the default
    once every kind is in.
- **Folders.** Class, State, ER, Use Case and Block get `<kind>.rs` plus a private `<kind>/`
  folder, because each is projected above 1,500 lines. Requirement, Swimlanes, Agentflow and Grid
  Layout stay single files.
  - ADR-0007 asks for confirmation before a split. **The parent confirms with the user at
    kickoff.** If the answer is no, the types stay single files: slower to write in 300-line
    chunks, nothing else changes.
- **Merging.** Workers run in separate git worktrees and do not commit. The parent applies each
  finished diff to `main` in wave order and runs `cargo xtask ci` between merges. No branch is
  pushed (main-only rule).

## 1. Spec and docs disagreements (the parent updates the spec; workers follow "Decision")

Findings were checked against the pinned oracle in `tools/oracle` (mermaid@12.3.0).

1. **Agentflow header (§12.33).**
   - Finding: `agentflow TB` fails in mmdc 12.3.0 ("No diagram type detected"), and
     `agentflow-beta TB` renders. All 11 docs examples at the pinned tag use `agentflow-beta`.
   - Decision: detect both and keep the header as written. New documents and templates use
     `agentflow-beta`.
   - Spec text: "`agentflow-beta` up to 12.3; `agentflow` from a later release".
2. **Grid Layout (§12.2).**
   - Finding: there is no `syntax/grid-layout.md` at the pinned tag.
   - Finding: `dist/chunks/mermaid.esm/chunk-BNYFOFJ6.mjs` registers only the dagre, swimlane,
     cose-bilkent and elk* layout loaders, so `layout: grid` falls back to dagre with a warning.
     Typings under `dist/rendering-util/layout-algorithms/grid/` show the feature is in progress.
   - Finding: the §12.2 example (inline `@{ row, column }` plus `grid.placements`) and a
     `stateDiagram-v2` with `layout: grid` both render with exit 0.
   - Decision: implement §12.2 as written. The oracle proves only that the syntax is accepted,
     not where things are placed. The corpus is hand-written (`corpus/grid_layout/x-*.mmd`).
   - Spec text: "Stable (12.3+)" becomes "syntax accepted by 12.3.0, laid out with dagre; grid
     renderer after 12.3.0".
3. **Requirement values (§12.12).**
   - Finding: the spec writes `Low|Medium|High` and `Analysis|…`, but every docs example is
     lowercase (`risk: high`, `verifymethod: test`).
   - Decision: parse case-insensitively, keep the source spelling, and write lowercase for new
     values.
4. **ER subgraphs (§12.7).**
   - Finding: the docs mark subgraphs as v11.17 (corpus `er/015`–`020`), and a relationship end
     can be a subgraph.
   - Decision: supported, ends included.
5. **Home of the shared grammar (ADR-0007).**
   - Finding: ADR-0007 puts the graph-like grammar in `alp-mermaid-common`, which would need a
     crate cycle.
   - Decision: `alp-graphlike`, recorded in ADR-0010. Spec §4.1 and §4.2 gain it, and
     CLAUDE.md's crate layering list.
6. **`Reorder` command (EXECUTION_PLAN decision 3, §5.5).**
   - Finding: it is in the plan but was never added to `ModelCommand`.
   - Decision: U-C1 adds it.
7. **Corpus `expected.json` (§16.2).**
   - Finding: M3 never implemented it.
   - Decision: an `insta` model-summary snapshot per kind, plus a `corpus/<kind>/INVALID` file.
     Each line is a file name and the expected diagnostic code. Update §16.2 to match.
8. **Oracle test selection.**
   - Finding: `cargo xtask oracle` runs `cargo test --workspace -- --ignored oracle`, which
     filters by test name. `flowchart::tests::serializer_output_renders_in_mmdc` does not contain
     "oracle", so xtask probably never runs it.
   - Decision: U-G checks with `--list` and renames it `oracle_serializer_output_renders`. Every
     new oracle test name starts with `oracle_`.
9. **New Diagram gallery (§7.2).**
   - Finding: acceptance 1 starts with "create from gallery", but `alp-app` opens `DEFAULT_TEXT`
     and has no gallery.
   - Decision: unit U-UI adds a minimal gallery driven by the registry.

## 2. What is shared, and where it lives

| Shared piece | Home | Origin | Used by |
|---|---|---|---|
| Graph-like engine: lexer, `GraphModel`, parser, serializer, planner, apply, scene with hooks, layout adapter, shape catalogue, `shape_paths`, shape icons, palette and inspector builders | `alp-graphlike` (new) | moved from `flowchart/` | flowchart, swimlane, agentflow; block uses `shapes` and `shape_paths` |
| Mermaid theme colours (Mermaid's own constants, not brand colours) and the CSS subset | `alp-render::mermaid_theme` | generalised copy of `flowchart/style.rs` | all kinds |
| Rounded polylines, markers, end-label positions | `alp-render::edge` | generalised `flowchart/edge_draw.rs` plus UML and ER markers | all kinds |
| Compartment boxes and tables | `alp-render::uml` | new | class, er, requirement, usecase (JSON tables) |
| Circle, bullseye, bar, ellipse, diamond, note, package tab, stick figure | `alp-render::basic_shapes` | new | state, usecase, class notes, requirement |
| Statement scanner, `classDef`/`class`/`style`/`cssClass`/`:::`, id generation, display text | `alp-mermaid-common::{scan, styling, ident, text}` | new (`text` from `flowchart/scene.rs::display_text`) | the six grammars that are not graph-like |
| Brandes–Köpf, orthogonal routing, partitions, free router, label placement | `alp-layout` | extended | all kinds |
| Plan self-check | `alp-core::plan_check` | new | every planner |
| Conformance and oracle suites | `alp-sync/tests` | new | every kind with a parser |

**Stays in the kind file:**
- grid cell placement (`grid_layout.rs`);
- Block's column flow (`block/layout.rs`);
- lane bands (`swimlane.rs`);
- each UML layout adapter;
- everything grammar-specific.

**What `flowchart.rs` keeps after U-G:**
- the `//!` header and `DIALECT`;
- the trait impl;
- templates, and composing its palette and inspector from the `alp-graphlike` builders;
- its tests (`flowchart/tests.rs`, `alp-diagrams/tests/flowchart_parse.rs`).

The parser's unit tests move with the parser into `alp-graphlike`, using a test dialect.

## 3. Contract changes (U-C1; exact shapes)

`crates/alp-core/src/model.rs`: one new variant.

```rust
/// Move an element within its container's statement order: directly before the sibling
/// `before`, or to the end of the container when `None` (lanes, Block reading order).
Reorder { id: ElementId, before: Option<ElementId> },
```

Flowchart returns `Err(ModelError::Unsupported)` until U-G implements it for subgraph blocks.

`crates/alp-core/src/kind.rs`: two defaulted methods and one field.

```rust
/// Position-semantic types (Grid Layout cells, Block columns, lane order): the model change a
/// finished move or resize stands for. Called once per drag end with the new rectangles.
/// `None` (default): geometry only, stored in the sidecar.
fn placement_command(&self, model: &dyn DiagramModel, geometry: &Geometry,
    moved: &[(ElementId, Rect)], measurer: TextMeasurerRef<'_>) -> Option<ModelCommand> { None }

/// All geometry is computed from the model (Grid Layout, Block). The engine lays the whole
/// diagram out after every change, never stores sidecar positions for it, and a drag only takes
/// effect through `placement_command`. Default: false.
fn derived_geometry(&self) -> bool { false }

// ParseInput gains:
/// Grid Layout only: the kind whose header starts the document (spec §9.6 rule 3).
pub base: Option<&'static dyn DiagramKind>,
```

`crates/alp-core/src/plan_check.rs` (new):

```rust
/// Apply `edits` to `text`, re-parse it with `reparse` (which returns the canonical body) and
/// keep the plan only if that equals `expected`. A wrong plan then becomes `None`
/// (regeneration) instead of a debug panic in the engine.
pub fn checked_plan(text: &str, edits: Vec<TextEdit>, expected: &str,
    reparse: impl Fn(&str) -> Option<String>) -> Option<Vec<TextEdit>>
```

`crates/alp-sync`:
- `pipeline.rs`: pass `Detection::Known { base }` through `reg.get` into `ParseInput::base`.
- `document.rs`, `apply_layout`, non-derived kinds: store the rectangles, then run the command
  if the kind returns one. Both go into one undo entry (reuse the coalesce key).
- `document.rs`, `apply_layout`, derived kinds: if `placement_command` returns a command, apply
  it; either way, re-layout so the shapes snap back to the computed geometry.
- Adopt: when `derived_geometry()` is true, always run a full `auto_layout`, ignore sidecar
  positions, and do not write them.
- Update every place that builds a `ParseInput` with `base: None`: `alp-core` tests, flowchart
  tests, `alp-diagrams/tests/flowchart_parse.rs`, the pipeline.
- Add the one `Reorder` arm in `flowchart/edits.rs` (and in `plan.rs` if the compiler asks). No
  other flowchart edits.

**Not changed in M4** (each deferral is listed under its type):
- `FieldType`: member and attribute tables use `MultilineText`, one row per line.
- `ElementRef`.
- `Geometry`.
- The palette schema.
- No connection-rule hook: rules are enforced by `apply` returning
  `ModelError::Invalid(reason)`.

## 4. Units, owned files, order

Each unit owns only the files listed. "Corpus" means only `corpus/<kind>/INVALID` and new
`corpus/<kind>/x-*.mmd` files; generated `NNN-*.mmd` files are never edited.

| Unit | Owns | Needs | Size (agent-days) |
|---|---|---|---|
| **U-C1** contracts and suites | `alp-core/src/{model,kind,lib,plan_check}.rs`; `alp-sync/src/{pipeline,document}.rs`; `alp-sync/tests/{conformance,oracle_kinds}.rs` (new) and `tests/support/mod.rs`; `alp-testkit/src/*`; `ParseInput` construction sites; the one `Reorder` arm in `flowchart/{edits,plan}.rs`; `docs/adr/0010-m4-contracts-and-graphlike.md` | — | 1.5 |
| **U-C2** shared helpers | `alp-mermaid-common/src/{scan,styling,ident,text}.rs` (new) and the `mod` lines in `lib.rs`; `alp-render/src/{mermaid_theme,edge,uml,basic_shapes}.rs` (new), `lib.rs` and `Cargo.toml` | — | 1.5 |
| **U-L** layout | `crates/alp-layout/**`; `docs/adr/0011-layout-bk-orthogonal.md` | — (API skeleton first) | 3.5 |
| **U-G** graph-like extraction | `crates/alp-graphlike/**` (new); `alp-diagrams/Cargo.toml`; `alp-diagrams/src/flowchart.rs` and `flowchart/**`; `alp-diagrams/tests/flowchart_parse.rs`; `Cargo.lock` | U-C1, U-C2 | 2.5 |
| **K-Class** | `alp-diagrams/src/class.rs`, `class/**`; `corpus/class`; `alp-ui/tests/journey_class.rs` | U-C1, U-C2 | 3.5 |
| **K-State** | `state.rs`, `state/**`; `corpus/state`; `journey_state.rs` | U-C1, U-C2 | 3 |
| **K-ER** | `er.rs`, `er/**`; `corpus/er`; `journey_er.rs` | U-C1, U-C2 | 2 |
| **K-UseCase** | `usecase.rs`, `usecase/**`; `corpus/usecase`; `journey_usecase.rs` | U-C1, U-C2 | 3 |
| **K-Requirement** | `requirement.rs`; `corpus/requirement`; `journey_requirement.rs` | U-C1, U-C2 | 1.5 |
| **K-Swimlane** | `swimlane.rs`; `corpus/swimlane`; `journey_swimlane.rs` | U-G, U-L (partitions) | 2 |
| **K-Agentflow** | `agentflow.rs`; `corpus/agentflow`; `journey_agentflow.rs` | U-G | 2 |
| **K-Block** | `block.rs`, `block/**`; `corpus/block`; `journey_block.rs` | U-G (shapes), U-C1 | 3 |
| **K-Grid** | `grid_layout.rs`; `corpus/grid_layout/**` (new); `journey_grid_layout.rs` | U-G, U-L (free router), U-C1; K-Agentflow for the agentflow-base tests | 2 |
| **U-UI** gallery | `alp-ui/src/gallery.rs` (new), one `pub mod` line in `alp-ui/src/lib.rs`; `alp-app/src/main.rs`; `alp-ui/tests/gallery.rs` | U-C1 | 1.5 |
| **U-L3** default switch | `alp-layout/src/lib.rs` (defaults); `alp-graphlike/src/layout.rs`; geometry asserts in `alp-sync`/`alp-ui` tests | U-L, U-G, all kinds merged | 0.5 |
| **INT** integration (parent) | spec, `docs/EXECUTION_PLAN.md`, Appendix G, final `cargo xtask ci` and the bundle | all | 1 |

The paths in the K- rows are under `crates/alp-diagrams/src/` and `crates/alp-ui/tests/`.
`registry.rs` needs no edit: all nine kinds are already registered.

**Waves** (at most 6 workers at once):

1. **Wave 1:** U-C1, U-C2 and U-L.
   - U-L's first deliverable, within its first hours, is the API skeleton: the new `Options`
     fields and functions, implemented by delegating to today's algorithms. The parent merges it
     with U-C1 and U-C2, so every later unit compiles against the final layout API.
2. **Wave 2:** starts when U-C1 and U-C2 are merged. U-G, K-Class, K-State, K-ER and K-UseCase
   run, with U-L still busy (6 workers).
3. **Wave 3:** fill slots as they free up, in this order:
   1. K-Requirement;
   2. K-Agentflow and K-Swimlane (after U-G is merged; K-Swimlane also needs U-L's partitions);
   3. K-Block (after U-G);
   4. K-Grid (after U-G, U-L's free router and K-Agentflow);
   5. U-UI.
4. **Wave 4:** U-L3, then INT.

Critical path: U-C1 → U-G → K-Agentflow → K-Grid, about 8 agent-days end to end. The total is
about 33 agent-days.

## 5. Shared units

### U-C1: contracts, engine wiring, suites
- Implement §3 exactly, with rustdoc on every new item.
- Engine tests in `alp-sync/tests/engine.rs` style, with the toy kind in `tests/support`:
  - a placement command and the layout change make one undo step;
  - a derived kind writes no sidecar positions;
  - `ParseInput::base` is set for a grid document.
- `alp-testkit`:
  - `corpus::invalid(kind) -> Vec<(String /*file*/, String /*code*/)>` reads
    `corpus/<kind>/INVALID` (`file<TAB>code` per line, `#` comments);
  - `corpus::list` keeps returning only `.mmd` files.
- **`alp-sync/tests/conformance.rs`.**
  - The kinds under test are every registry kind whose `parse` returns `Parsed`. The env var
    `ALPANA_KIND=<id>` restricts the run to one kind.
  - Files listed in `INVALID` must give at least one `Error` with that code, and the test must
    not panic.
  - Every other corpus file must pass all of these:
    1. parses with zero `Error` diagnostics;
    2. `serialize(parse(serialize(parse(x))))` equals `serialize(parse(x))`;
    3. the element summaries match after `parse(serialize(...))`: (kind, mermaid id, label,
       parent mermaid id, end mermaid ids), in order;
    4. `DocumentEngine::from_registry(text).save_text() == text`;
    5. every non-edge element has a rect (unless the kind's `derived_geometry` hides it), and
       `build_scene` is not empty;
    6. layout keys are unique, element ids are unique, edge ends and parents exist, and every
       span lies inside the text;
    7. parsing every prefix of the file at char boundaries (step `max(1, len/64)`) never panics;
    8. a label edit on the first element whose `property(id, "label")` is `Some` changes exactly
       one line, with `fell_back == false`. Skipped when the kind's palette is empty.
- **`alp-sync/tests/oracle_kinds.rs`.**
  - Test `oracle_canonical_output_renders`, marked `#[ignore = "oracle"]`.
  - Per kind, batch-render the originals and the preamble head plus canonical body (the
    engine's regeneration text).
  - It fails when an original renders and ours does not.
  - The rendered originals that fail also serve to check `INVALID`: the file names must match.
- ADR-0010 covers:
  - `alp-graphlike` and why;
  - the §3 contracts;
  - Grid Layout as a wrapper;
  - the M4 kind-folder policy;
  - the conformance suite as the acceptance 2–4 gate.

### U-C2: shared syntax and scene helpers
- **`scan.rs`.** A `Scanner<'a>` over `&str` with byte positions. It never panics on char
  boundaries and never recurses. Methods:
  - `new(src, pos)`, `pos`, `rest`, `eof`;
  - `skip_spaces() -> Span` (spaces and tabs only);
  - `eat(&str) -> Option<Span>`;
  - `eat_keyword(kw) -> Option<Span>` (respects word boundaries);
  - `ident(impl Fn(char) -> bool) -> Option<Span>`;
  - `quoted() -> Option<(Span, Span)>` (whole and inner; does not consume an unterminated
    string);
  - `markdown_string() -> Option<(Span, Span)>`;
  - `until(impl Fn(char) -> bool) -> Span`;
  - `line_comment() -> Option<Span>` (`%%` but not `%%{`);
  - `newline() -> Option<Span>` (LF or CRLF);
  - `rest_of_line() -> Span`.
  - Also a free function `lines(src, from) -> impl Iterator<Item = (Span, Span)>` (content and
    line ending), plus `pub const MAX_DEPTH: usize = 1000` and
    `pub const MAX_INPUT: usize = 10 << 20`, unless they already exist.
- **`styling.rs`.**
  - `parse_style_statement(line: &str, at: usize) -> Option<Result<StyleStmt, Diagnostic>>`
    for `classDef a,b css`, `class a,b cls`, `cssClass "a,b" cls` and `style id css`. Every
    name and value carries a span. `None` means the line is not a styling statement.
  - `split_class_marks(s, at) -> (Span /*id*/, Vec<Span>)` for `id:::a:::b`.
  - Writers: `write_class_def`, `write_class`, `write_style`.
  - The grammar matches flowchart's (`flowchart/parser/styling.rs` is the reference).
- **`ident.rs`.**
  - `fresh_id(prefix, taken: &dyn Fn(&str) -> bool, reserved: &[&str]) -> String`, giving
    `prefix1`, `prefix2`, …
  - `slug_id(label, taken, reserved)`.
  - `is_word_id(s)`.
- **`text.rs`.** `display_text(raw) -> String`: decode entities, turn `<br>` into a newline,
  strip markdown markers. Port it from `flowchart/scene.rs`; flowchart switches over in U-G.
- **`mermaid_theme.rs`.**
  - Contents: `Theme`, `theme_for(theme, look)`, `Css`, `parse_css`, `parse_color` and `Paint`,
    from `flowchart/style.rs`.
  - Pre-populate every variable an M4 kind needs, for the themes default, dark, forest, neutral
    and redux-color:
    - general: primary, secondary, tertiary, line, text, title;
    - clusters: cluster fill and stroke;
    - notes: note fill, stroke and text;
    - labels: edge-label background;
    - ER: odd and even attribute rows;
    - State: start/end (special state) and inner end;
    - composite background;
    - Use Case: actor, use case and boundary fill and stroke, include and extend line;
    - requirement background, border and relation colour;
    - `flowContainerStroke`;
    - lane fills.
  - Read the values from mermaid@12.3.0's theme files in `tools/oracle/node_modules/mermaid/dist`.
  - These are Mermaid's colours, not brand colours, and this is the only file allowed to hold
    them.
- **`edge.rs`.**
  - `enum Marker { None, Arrow, OpenArrow, Circle, Cross, TriangleHollow, DiamondFilled,
    DiamondHollow, Lollipop, CirclePlus, CrowExactlyOne, CrowZeroOrOne, CrowOneOrMore,
    CrowZeroOrMore }`.
  - `rounded_polyline`.
  - `retract(Marker) -> f64`.
  - `marker_prims(m, tip, dir, stroke, fill, width) -> Vec<Prim>`.
  - `edge_prims(route, Stroke, start, end, radius, fill) -> Vec<Prim>`.
  - `end_label_pos(route, at_start, offset) -> Point`, for cardinalities.
- **`uml.rs`.**
  - `BoxLine { text, bold }`.
  - `Compartments { header: Vec<BoxLine>, sections: Vec<Vec<BoxLine>> }` with
    `size(&dyn TextMeasurer, font, pad) -> Size` and `prims(rect, &Theme, font, pad, Lod)`.
  - `Table { title: Vec<BoxLine>, rows: Vec<Vec<String>> }`, column widths from the widest
    cell, with the same two methods.
- **`basic_shapes.rs`.** `circle`, `bullseye`, `bar`, `ellipse`, `diamond`, `rounded_rect`,
  `note` (folded corner), `package` (tab) and `stick_figure`. Each returns a `BezPath` or
  `Vec<Prim>`.
- **Tests:**
  - scanner fuzz-style proptests: no panics, spans within the input;
  - a styling round-trip table;
  - id-generation tables;
  - marker prims are finite;
  - box sizes grow with their text.

### U-L: layout (only `crates/alp-layout`)

**Step 1, API skeleton** (merge with U-C1 and U-C2). Add the following; until later steps
replace them, every new entry point delegates to today's algorithms.
- To `Options`: `coord: CoordAlgo` (`Barycentric` by default, or `BrandesKoepf`) and
  `routing: Routing` (`Polyline` by default, or `Orthogonal`). Callers construct `Options` with
  `..Default::default()`, so adding fields breaks nothing.
- `pub fn layered_partitioned(g: &Graph, partition: &HashMap<u64, u32>, o: &Options) ->
  Partitioned` (`Partitioned { layout: Layout, bands: HashMap<u32, Rect> }`).
- `pub fn route_orthogonal(edges: &[(u64, u64)], rects: &HashMap<u64, Rect>,
  obstacles: &[Rect], o: &Options) -> Vec<Vec<Point>>`.
- `pub fn place_labels(routes: &[Vec<Point>], sizes: &[Option<Size>], nodes: &[Rect]) ->
  Vec<Option<Point>>`, a generic port of `flowchart/labels.rs`.
- `route_edges` follows `o.routing`.
- Do not add fields to `Graph`, `Node` or `Edge`: flowchart builds them with struct literals.

**Step 2, Brandes–Köpf** (`src/bk.rs`):
- the four vertical alignments (up/down × left/right) with type-1 conflict marking;
- horizontal compaction by blocks;
- balanced by the median of the four;
- the existing separation projection as a final safety pass.
Dummy chains end up straight.

**Step 3, orthogonal layered routing** (`src/ortho.rs`):
- Edges run vertically through their dummy nodes (in TB; transpose for the other directions)
  and horizontally in the gaps between ranks.
- Within each gap, slots are assigned ELK-style: the horizontal segments form a dependency
  graph that is ordered to minimise crossings, and the gap widens to fit the slots.
- Back edges (reversed by cycle breaking) leave and enter on the side ports. They are routed
  through their own dummy chain, which BK keeps beside the main column, so they cross no forward
  edge in a simple loop.
- Self-loops keep the current loop shape, squared off.
- Clusters: segments stay inside the cluster that owns both ends.
- Corner rounding stays with the renderer (`edge_corner_radius`).

**Step 4, partitions** (`src/partition.rs`):
- Ranks are shared.
- Ordering inside each rank sorts by partition first, then barycentre.
- Each partition gets an x-band (y in LR) as wide as its widest rank slice plus spacing.
- The bands are returned for lane drawing.

**Step 5, free orthogonal router** (`src/free_route.rs`), used for reroute after a drag and
for grids:
- Try, in order, the two L routes and the three Z routes (split at the midpoint and at the
  thirds) between facing sides.
- Pick the one with fewest obstacle hits, then fewest bends, then shortest.
- If all of them hit an obstacle, run A* on a sparse grid: coordinates from the obstacle borders
  ± margin, inside the bounding box of the endpoints grown by 200, with a bend penalty.
- Finally, nudge parallel overlapping segments 8 pt apart.

**Tests:**
- Existing `props.rs` and `golden.rs` under both values of `coord` and `routing`: no overlaps,
  flow downstream, clusters contain their members, determinism.
- New properties:
  - every orthogonal segment is axis-aligned;
  - route ends lie on the boundary of their end rectangles;
  - no layered orthogonal route enters a node that is not one of its ends;
  - in the free router, any route that crosses an obstacle is counted and asserted to be 0 on
    the random grids of proptest;
  - every node of a partition lies inside its band.
- Golden: in the cycle A→B→C→A, the back edge crosses 0 forward edges with
  `Routing::Orthogonal`.
- `tests/perf.rs`: 500 nodes in under 500 ms with BK and orthogonal routing (release).
- `benches/layout.rs` gains the BK and orthogonal variants.

ADR-0011 records the algorithms and the fact that the defaults stay unchanged until U-L3.

### U-G: extract `alp-graphlike` (behaviour-neutral first)

1. **Freeze a baseline.** Before moving anything, write the canonical serialisation of all 116
   flowchart corpus files and the `cargo test -p alp-diagrams` result to
   `target/m4-baseline/`. Afterwards both must be byte-identical.
2. **Create the crate.** `crates/alp-graphlike` depends on alp-core, alp-mermaid-common,
   alp-layout, alp-render, indexmap, kurbo and serde_json; dev-dependencies alp-testkit and
   proptest. Use the same `[lints]` as the workspace. Add it to `alp-diagrams/Cargo.toml`.
3. **Move with `git mv` and fix paths with `sed`.** Never retype moved code: it is about 9,000
   lines, and retyping would also break the 300-line limit.
   - Move: `lexer`, `model`, `parser/`, `serialize`, `plan`, `edits`, `scene`, `layout`,
     `labels`, `palette` (builders only), `shapes`, `shape_paths`, `shape_paths_extra`, `icons`.
   - Switch to the U-C2 modules and delete the local copies: `style.rs` becomes
     `alp_render::mermaid_theme`, `edge_draw.rs` becomes `alp_render::edge`, and `display_text`
     becomes `alp_mermaid_common::text`.
   - Rename `Flowchart` to `GraphModel`.
   - Stays in alp-diagrams: `flowchart/tests.rs` and `alp-diagrams/tests/flowchart_parse.rs`,
     rewritten to use `alp_graphlike::GraphModel`.
   - Rename the oracle test to `oracle_serializer_output_renders`.
4. **`pub struct Dialect`** (`src/dialect.rs`), all `&'static`. Fields:
   - `id: DiagramTypeId`;
   - `headers` (canonical first) and `new_header` (written for new documents);
   - `containers: &[ContainerKw]` with `ContainerKw { keyword, id: IdRule (Optional | Required
     | None), semantic: bool, element_kind: &str }`:
     - flowchart: `subgraph`, optional id, semantic;
     - agentflow: `flow`, required id, semantic; `global`, no id, not semantic (nodes inside
       stay top level and remember the region, so the serializer writes the block back);
   - `keyword_nodes: &[KeywordNode { keyword, element_kind, shape }]`, for agentflow's
     `connector id["Label"]`;
   - `shape_aliases: &[(&str, &str)]`, alias to canonical key. The alias text is kept as written
     on output; new nodes write the alias;
   - `meta: MetaPolicy`:
     - `Closed { node, edge, container }` (flowchart's current lists, which warn on anything
       else);
     - `Open { acted: &[..], warn: &["__proto__", "constructor", "prototype"] }`, where unknown
       keys are kept and written back in source order;
   - `grid_inline: bool`, which accepts and edits `row`, `column`, `horizontalAlign` and
     `verticalAlign` as node and container metadata;
   - `reserved_ids`;
   - `id_prefix: (&str, &str)`, for nodes and containers;
   - `validate_extra: Option<fn(&GraphModel) -> Vec<Diagnostic>>`.
   - `GraphModel::kind_id()` returns `dialect.id`. `flowchart.rs` defines `FLOWCHART` with
     exactly today's behaviour.
5. **Public surface** (what the kind files call):
   - `parse(&'static Dialect, &ParseInput) -> ParseOutcome`;
   - `plan(&dyn DiagramModel, &Cst, &ModelCommand) -> Option<Vec<TextEdit>>`;
   - `prepare(&GraphModel, &dyn TextMeasurer) -> Prepared` (the `lay::Graph` plus id maps);
   - `to_geometry`, `auto_layout`, `reroute`;
   - `build_scene(&GraphModel, &Geometry, &SceneContext, &SceneHooks)`, where `SceneHooks` has
     `underlay`, `node_badges: Option<fn(&GraphModel, &Node) -> Vec<String>>` and
     `container_style`;
   - palette builders `shape_sections(filter)`, `edge_items(&[..])` and `node_fields()`,
     `edge_fields()`, `container_fields()`;
   - `icon_scene`;
   - `shapes::{lookup, classic_for, classic_openers, SHAPES}` and `shape_paths::outline`, also
     used by Block.
6. **Planner extensions** after the neutral move, each with diff tests in `alp-graphlike`:
   - `Reorder` of a container block: delete the block, re-insert it before its sibling, check
     with `checked_plan`;
   - a minimal `Reparent` when the node is declared alone on its own line: move that line before
     the target's `end`. Otherwise it falls back as today;
   - a `Batch` whose commands all `SetProperty` metadata keys of the same element: rewrite its
     `@{ }` once, or append one;
   - setting and removing any open-policy metadata key;
   - `Reorder` and the open metadata keys in `edits.rs`.
7. **DoD:**
   - `cargo test --workspace` green;
   - the baseline is byte-identical;
   - the flowchart oracle is green;
   - `grep -rn "flowchart" crates/alp-graphlike/src` finds only docs comments and the test
     dialect.

### U-L3: switch the defaults
- `Options::default()` becomes `BrandesKoepf` plus `Orthogonal`.
- `alp-graphlike` reroute uses `route_orthogonal` and `place_labels`; delete `labels.rs` if it
  is fully replaced.
- Fix the geometry assertions that break, and only those (alp-graphlike, alp-sync and alp-ui
  tests).
- Check by hand in the app (`cargo xtask bundle`) that the `B -->|No| A` loop in the journey
  example no longer crosses.

### U-UI: New Diagram gallery (minimal §7.2)
- `alp_ui::gallery::Gallery` lists `registry().all()` grouped by `GalleryCategory` in
  `ALL` order, with search over `display_name`, `synonyms` and header keywords. Beta types get a
  "β" badge; types without a parser get a "Code only" badge.
- Choosing a card opens a new document.
  - With templates: from `templates()[0]`, or from a template picker when there are several.
    Grid Layout's two templates (Flowchart base, Agentflow base) act as the §12.2 base popup.
  - Without templates: from `header_keywords()[0]` plus a newline.
- `alp-app/src/main.rs`: ⌘N and the launch window show the gallery instead of `DEFAULT_TEXT`.
  The `ALPANA_TAB` switch keeps working.
- Strings are English literals: there is no Fluent scaffolding yet (M8 gap, noted in G.2).
- Tests:
  - egui_kittest: the gallery renders all 33 cards;
  - search for "uml" finds Class;
  - picking Swimlanes opens a document whose code starts with `swimlane-beta`.

## 6. Kind units

**Every kind unit** follows §17.1 in this order:
1. **Corpus.**
   - Run the oracle on the originals. Each one that fails goes into `INVALID` with the code our
     parser reports.
   - Add 4–8 `x-*.mmd` edge cases: comments everywhere, CRLF, BOM, unicode, entity codes,
     frontmatter plus a directive, a very long label, nesting 50 deep where the type nests.
2. **Parser.** Build it on `CstBuilder`, `alp_mermaid_common::scan` and `styling`.
   - Statements are iterative; nesting uses a scope stack capped at `MAX_DEPTH`, and input is
     capped at `MAX_INPUT`.
   - A failed statement becomes an `ERROR` node covering the rest of its line, kept verbatim,
     with a diagnostic.
   - Unknown but well-formed statements become passthrough.
3. **Model.**
   - `elements()` in source order; `property` and `diagram_property`; `validate`; `remap_ids`;
     `source_spans`.
   - Edges use the layout key `from→to#k` (ADR-0003). Elements without ids get a stable
     `kind:scope#k` key.
4. **Canonical serializer.** 4-space indent and a fixed statement order, given per type below.
   Labels are quoted only when needed. Ids are never `ElementId`s.
5. **`apply`** for every command the palette and inspector can produce. Planners are wrapped in
   `checked_plan`.
6. **Scene and layout.**
   - Layered layouts: `alp_layout::layered` with `coord: BrandesKoepf` and
     `routing: Orthogonal`, set explicitly.
   - `reroute` uses `route_orthogonal` and `place_labels`.
   - Colours only from `alp_render::mermaid_theme::theme_for(cx.config.theme(), look)`.
7. **Palette, inspector and templates.**
   - Palette item ids are `<section>:<item>`.
   - Every item has `icon_shape` and an `icon_scene`.
   - Generated ids use `ident::fresh_id` with the prefixes listed per type, avoiding the type's
     reserved words.
8. **Tests:**
   - unit tests in `<kind>/tests.rs` (or `#[cfg(test)]`);
   - an `insta` model-summary snapshot over the corpus (reviewed against the docs page);
   - minimal-edit diff tests, one per planned command, that assert the exact output text;
   - a journey in `alp-ui/tests/journey_<kind>.rs`, using the `Editor` API like
     `journeys.rs`. It creates from `templates()[0]`; adds two palette items; connects them;
     edits a label in place; deletes one element; checks the Code text; then
     `save_text` → `Editor::new` → the same rects (to within 0.5).
9. **`//!` header:** docs URL, Supported, Unsupported (the deferrals below), limits.

In the tables below, **minimal** means a planned text edit, and **fallback** means canonical
regeneration of the body (allowed in M4, but listed).

### K-Class (`class.rs` + `class/{model,parser,serialize,plan,edits,scene,layout,palette,tests}.rs`)

**Grammar** (docs `/syntax/classDiagram.html`, 38 corpus files):
- headers `classDiagram` and `classDiagram-v2`, kept as written;
- `direction`;
- class declarations: `class X`, `X["label"]`, `X~T~` (nested generics kept raw), `X:::c`;
- the block `class X { … }` with one member per line and `<<annotation>>` inside;
- `X : member` lines;
- members: visibility `+ - # ~`; a method is anything with `(…)`, with an optional return type;
  `$` and `*` classifiers;
- the standalone `<<Interface>> X`;
- relations, the full B.3 grammar: `["c"] [typeL]link[typeR] ["c"]` with type ∈
  `<| * o > < |> ()` and link ∈ `-- ..`, an optional `: label`, and lollipops;
- `namespace N { }` and `N["Label"]` (11.15), nested both by syntax and by dotted names;
- notes: `note "t"` and `note for X "t"`;
- `link`, `callback` and `click` (both forms), recorded and never executed;
- `classDef`, `class A,B c` and `cssClass "A,B" c`, with `style` and comments;
- `acc*`.
- Where `class A,B c` (styling) and a declaration could be confused, follow corpus files
  034–037 and the docs.

**Model and elements:**
- `class` (node);
- `namespace` (container);
- `note` (node; its link to the target is drawn by the scene and is not an edge);
- `relation` (edge).
- Members are the property `members`, `MultilineText` with one raw member per line.

**Serializer order:**
`direction`, namespaces with their classes, top-level classes (block form when they have
members or an annotation), relations, notes, interaction, `classDef`/`class`/`cssClass`/
`style`, passthrough.

**Edits:**

| Command | Plan |
|---|---|
| label, generic | minimal (span replace or insert) |
| id | minimal: every mention (declarations, relations, notes, styling) |
| annotation | minimal: replace or insert the `<<X>>` line |
| members | minimal: replace the `{ }` body, or create a block when the class has none; colon-form members are rewritten into the block (several lines) |
| relation kind, line, two-way, cardinalities, label | minimal: operator, card and label spans |
| `direction` | minimal |
| AddElement (class, namespace, note) | minimal: append at the end of the container |
| Connect | minimal: after the last relation |
| Reconnect | minimal |
| RemoveElements | minimal: the declaration, its member lines, its relations, its notes and its styling references |
| Reparent | fallback |
| Batch | fallback |

**Palette** per §12.5.
- Classifiers: Class, Interface, Abstract, Enumeration, Service.
- Namespace.
- Note, Note for class.
- Nine relation styles.
- Id prefixes: `Class`, `ns`.

**Inspector.**
- Class: id, label, generic, annotation (an Enum with none, Interface, Abstract, Service,
  Enumeration), members, classes.
- Relation: kind, two-way, from and to cardinality, label.
- Note: text.
- Namespace: id, label.

**Layout:** layered, namespaces as clusters, sizes from `uml::Compartments`.

**Scene:**
- the box: «annotation», a bold name, `~T~` shown as `<T>`, attributes, methods;
- markers: hollow triangle (inheritance, realization), filled and hollow diamond, open arrow,
  lollipop;
- cardinalities at `end_label_pos`;
- notes drawn with `basic_shapes::note` and a dashed tie to their class.

**Deferred:**
- the members table editor;
- inline "+ member" and dragging members;
- italic and underline for `*` and `$` (`Prim::Text` has bold only);
- `hideEmptyMembersBox`;
- the compact rendering of `hierarchicalNamespaces: false`;
- markdown inside members.

**Tests:**
- operator table: every B.3 combination parses, round-trips and has the expected markers;
- member parser table;
- rename touches every mention;
- `note for` an unknown class gives a warning.

### K-State (`state.rs` + `state/…`)

**Grammar** (22 corpus files):
- `stateDiagram-v2` and `stateDiagram`, kept as written;
- `direction`, at top level and inside composites;
- states: `Id`; `state "D" as Id`; `Id : desc` (repeated lines join into a multi-line
  description);
- composites: `state Id { … }`, nested;
- `state Id <<choice|fork|join>>`;
- `[*]` as start and end;
- transitions `a --> b`, with an optional `: label`;
- `--` regions inside a composite;
- notes: `note left|right of X : t` and the block form `note … end note`;
- `classDef`, `class a,b c`, `a:::c` (not on `[*]`);
- `style` if the docs list it;
- comments and `acc*`.

**Model and elements:**
- `state` (node; `kind` is one of normal, choice, fork, join);
- `composite` (container);
- `region` (container without a border, only inside a composite that has `--`);
- `start` and `end`: one each per scope, so a scope's `[*]` references share one element, with
  layout keys `[*]start:<scope>` and `[*]end:<scope>`;
- `note` (node);
- `transition` (edge).

**Serializer order** per scope: `direction`; declarations that need one (description, alias or
stereotype); composites (recursively, with `--` between regions); transitions; notes. Then
styling.

**Edits:**

| Command | Plan |
|---|---|
| description and label | minimal: replace the alias string or the `Id : desc` line, or insert it after the declaration |
| id | minimal: every mention |
| kind | minimal: insert or replace `<<x>>` |
| note text and side | minimal |
| transition label | minimal |
| AddElement (state, choice, fork, join, composite, note) | minimal: append in the scope |
| Connect | minimal: append in the innermost common scope, after its last transition |
| Reconnect, RemoveElements | minimal |
| Reparent (the §12.6 rule), adding a region divider | fallback |

**Palette** per §12.6. Id prefixes: `s`, `choice`, `fork`, `join`.

**Layout:**
- layered; composites as clusters, regions as nested clusters stacked along the direction;
- start and end are 14 pt circles; a fork or join is a 70×7 bar (rotated in LR); choice is a
  28 pt diamond.

**Scene:**
- rounded states with a description divider;
- a composite has a title bar; regions are separated by dashed dividers;
- start is a filled circle and end a bullseye;
- notes with a dashed tie.

**Deferred:** the minimal reparent rule, minimal region editing, v1-specific rendering.

**Tests:**
- `[*]` identity survives reconcile (geometry kept after an unrelated code edit);
- concurrency parses into regions;
- the multi-line note block;
- nesting 1,000 deep is capped with a diagnostic and does not overflow the stack.

### K-ER (`er.rs` + `er/…`)

**Grammar** (25 corpus files):
- `erDiagram`; `direction`;
- entities: `NAME`, `"Quoted name"`, aliases `p[Person]` and `a["…"]`; markdown and unicode
  names;
- attribute blocks with `type name [PK|FK|UK, …] ["comment"]`:
  - a type starts with a letter and may contain digits, `-`, `_`, `()` and `[]`, with an
    optional trailing `?`;
  - a name may start with `*`;
- relationships: symbolic `|o o| || }o o{ }| |{` with `--` or `..`; every word form in §12.7,
  including `to` and `optionally to`; the label is a word or a quoted string (`""` allowed);
- subgraphs: `subgraph id … end`, with `direction` inside; a relationship end may be a
  subgraph;
- `style`, `classDef`, `class`, `:::`, comments.

**Model and elements:**
- `entity` (node);
- `subgraph` (container);
- `relationship` (edge), which stores whether it was written in symbolic or word form.
- Attributes are the property `attributes`: `MultilineText`, one `type name KEYS "comment"`
  per line.
- Several attribute blocks for one entity are merged; edits go to the first.

**Serializer:**
- relationships are symbolic, unless the source used word form;
- order: `direction`, subgraphs, entities with attributes, then relationships;
- the existing source order is kept for relationships.

**Edits:**

| Command | Plan |
|---|---|
| alias, id (every mention) | minimal |
| attributes | minimal: replace the block body, or insert a block after the entity's last statement |
| cardinalities, identifying, label | minimal: replace the operator token; a word-form edit writes symbolic for that relation only |
| AddElement, Connect, Reconnect, RemoveElements | minimal |
| Reparent | fallback |

**Palette** per §12.7. The identifying toggle is an inspector Bool. Id prefix: `ENTITY`.

**Layout:** layered with subgraph clusters.

**Scene:** `uml::Table` (alternating row fills); crow's-foot markers; dashed lines for
non-identifying relationships.

**Deferred:**
- inline row editing and dragging rows;
- clicking an end to cycle its cardinality;
- ⌥-click to toggle identifying.

**Tests:**
- operator table: all 32 symbolic combinations plus every word form;
- the word form is kept;
- attribute type grammar (`string?`, `varchar(255)`, `*name`);
- a relationship to a subgraph.

### K-Requirement (single `requirement.rs`)

**Grammar** (9 corpus files):
- `requirementDiagram`; `direction`;
- the six requirement block types, with fields `id:`, `text:` (bare text to the end of the line,
  or quoted, or markdown), `risk:` and `verifymethod:` (both case-insensitive);
- `element name { type: …, docref: … }`;
- names, quoted or bare;
- relations `a - rel -> b` and `b <- rel - a`, with the seven relation types;
- `style`, `classDef`, `class`, `:::`, following corpus files 007–009.

**Model and elements:**
- `requirement` (node; `type` holds the block keyword);
- `element` (node);
- `relation` (edge; it stores whether it was written forward or backward).

**Serializer order:** requirements, elements, relations, styling. Fields are written in the
order id, text, risk, verifymethod, and in the source's case for existing values.

**Edits:**

| Command | Plan |
|---|---|
| any field | minimal: replace its value, or insert the field line in the block |
| type | minimal: the block keyword only (§12.12) |
| id (every mention) | minimal |
| relation type | minimal: one token |
| relation direction | minimal: rewrite the line |
| AddElement, Connect, RemoveElements | minimal |

**Palette** per §12.12. Id prefixes: `req`, `elem`.

**Layout:** layered.

**Scene:**
- the box: «type», a bold name, then field lines;
- risk is shown as text in an outlined pill, coloured from theme colours only (no new colours);
- `contains` has a `CirclePlus` at its source, every other relation an arrow, and the label is
  `«rel»`.

**Deferred:** coloured risk badges.

**Tests:**
- changing the type changes one token;
- backward relations round-trip;
- bare `text:` with punctuation.

### K-UseCase (`usecase.rs` + `usecase/…`)

**Grammar** (24 corpus files; §12.13 in full, one statement per physical line, no `;`):
- `direction`;
- actors: `actor Id`, `actor Id("Label")`, `@{ type: hollow|awesome, icon, business }`. Any
  other key is an error;
- use cases: `Id("…")` (ellipse), `Id[…]` (rectangle), and a bare `"Label"` (the id is the
  label with every non-word character replaced by `_`);
- `<<Stereotype>>` and `:::c`;
- system boundaries: `systemBoundary id["T"]@{ type: rect|package }:::c … end`, one level deep,
  with only actor and use-case declarations inside;
- relationships:
  - the associations `--> <-- -- --o o-- --x x--`;
  - `A -- "l" --> B`;
  - `..> : include` and `..> : extend`;
  - `--|>`;
  - extra dashes set the minimum length;
  - edge ids `A e1@--> B`, with `e1@{ animate | animation }`;
- `note for X "t"`;
- `json Id@{ … }:::c`: the strict JSON is kept raw and validated with `serde_json`;
- labels: unquoted, quoted or markdown, with entity codes and no backslash escapes;
- styling, with `\,` escapes; `;` is rejected;
- `acc*`.
- Corpus file 024 ("constructs that parse but mean something else") must produce exactly the
  model the docs describe.

**Model and elements:**
- `actor` (node);
- `usecase` (node; it records whether the id was derived from the label);
- `boundary` (container);
- `note` (node);
- `json` (node);
- `relation` (edge).

**Rules enforced in `apply` with `ModelError::Invalid`:**
- include and extend connect use cases only;
- generalisation is actor→actor or use case→use case;
- a JSON table accepts only plain associations;
- notes attach only to actors and use cases;
- boundaries accept only actors and use cases.

**Serializer order:** `direction`, actors, top-level use cases, boundaries, notes, JSON tables,
relationships, styling.

**Edits:**

| Command | Plan |
|---|---|
| label | minimal |
| shape (ellipse or rectangle) | minimal: the delimiters |
| variant, icon, business | minimal: rewrite the `@{ }` |
| stereotype, relation kind and label, min length | minimal |
| id | minimal: every mention; a derived id becomes an explicit `New("label")` |
| AddElement | minimal: at top level, or before the boundary's `end` |
| Connect, RemoveElements | minimal |
| Reparent into or out of a boundary | fallback |

**Palette** per §12.13. Id prefixes: `actor`, `uc`, `boundary`, `json`.

**Layout:** layered (LR is common); boundaries as clusters; actors are 40×60 plus their label.

**Scene:**
- stick-figure actors;
- ellipses and rectangles;
- a package boundary has a tab;
- dashed include and extend lines with «include»/«extend» labels;
- a hollow triangle for generalisation;
- JSON tables via `uml::Table`.

**Deferred:**
- awesome and icon actors (drawn as plain actors);
- `colorScheme: rotate`;
- animation (kept as data only);
- the "not allowed" cursor (the drop error is shown instead);
- a JSON editor (the inspector uses `MultilineText` with validation).

**Tests:**
- every connection rule;
- derived ids, and renaming them;
- the actor metadata key error;
- corpus file 024.

### K-Block (`block.rs` + `block/{model,parser,serialize,plan,layout,scene,palette,tests}.rs`)

**Grammar** (30 corpus files; 028–030 are documented-incorrect and go in `INVALID` if Mermaid
rejects them):
- `block` and `block-beta`, kept as written;
- `columns N|auto`;
- blocks in reading order, several per line;
- `id:n` spans;
- labels, and shapes through `alp_graphlike::shapes::classic_openers` and `classic_for`;
- `block:id[:span] … end` with its own `columns`;
- `space` and `space:n`;
- block arrows `id<["l"]>(right|left|up|down|x|y|x, down)`;
- edges `-->`, `---`, `-- "l" -->`;
- `style`, `classDef`, `class`, comments.

**Model:**
- a container tree: the root and composites hold ordered items (Block, Space, Composite, Arrow)
  plus the edges and the styling.
- Elements: `block` and `arrow` (nodes), `space` (node), `composite` (container), `edge`.

**`derived_geometry() = true`.**

**Layout** (`block/layout.rs`, written for this type):
- Per container: `columns` (or all items in one row for `auto`); the column width is the widest
  single-span child; spans wrap to the next row; a composite is sized from its children.
- The traversal is post-order with an explicit stack, capped at `MAX_DEPTH`.
- Edges use `route_orthogonal`.

**`placement_command`:**
- On a move, the centre of the moved block picks a target container and cell index. The result
  is `Batch[Reparent?, Reorder { id, before }]`, or an `AddElement` of `space` with a span when
  the drop lands past the last item.
- A horizontal resize sets `span` to the rounded number of column units.
- Resizing a composite's right edge sets its `columns`.

**Serializer:**
- per container: `columns`, then items in reading order, one per line, with nested composites
  in their place;
- edges at the end of the root;
- styling last.
- Several-per-line source lines are kept by the minimal edits; regeneration writes one per
  line.

**Edits:**

| Command | Plan |
|---|---|
| label, shape (delimiters), span (`:n` insert, replace, remove), columns, arrow direction, edge properties | minimal |
| AddElement | minimal: a new line at the end of the container |
| Connect | minimal: append to the root |
| RemoveElements | minimal: remove the token and its spacing; delete the line if it becomes empty |
| Reorder | minimal: remove the token, then insert it before the target (two edits, checked) |
| Batch | fallback |

**Palette** per §12.21. Id prefixes: `b`, `blk`, `arrow`.

**Scene:**
- shapes through `alp_graphlike::shape_paths`;
- block arrows as arrow polygons, written in this kind;
- faint column guides per container;
- spaces as dashed cells at full level of detail.

**Deferred:**
- inserting and removing `space` automatically for an exact cell drop; M4 reorders, and pads
  only at the end;
- several blocks per line in canonical output.

**Tests:**
- layout goldens: columns 3, spans, spaces, nested composites, `auto`;
- the placement command for a drop and for a resize;
- reorder diff tests;
- the misplaced-styling corpus files report the expected diagnostic.

### K-Swimlane (single `swimlane.rs`, on `alp-graphlike`)

**Dialect:**
- headers `swimlane-beta [TB|TD|BT|LR|RL]` (default TB);
- container `subgraph`, optional id, semantic;
- flowchart's closed metadata policy and reserved ids;
- id prefixes `n` and `lane`;
- `validate_extra`:
  - a node listed in two lanes: warning (the first lane wins);
  - a lane left empty because of that: warning (Mermaid removes it);
  - a subgraph nested in a lane: warning ("drawn as a plain box").

**Semantics:**
- Every top-level subgraph is a lane.
- Nodes outside every lane are allowed; Mermaid draws them as they are. Check the corpus and
  keep them in a trailing "unassigned" band.

**Layout:**
- `alp_graphlike::prepare`, then `alp_layout::layered_partitioned`, with lane index as the
  partition and lanes in source order.
- Bands are full height in TB/BT and full width in LR/RL, with a header strip.

**`placement_command`:** dragging a lane header past its neighbour gives `Reorder` of the lane.
A node dropped into another lane already arrives as `Reparent` from the canvas, and U-G's
minimal reparent covers the simple case.

**Scene:**
- `alp_graphlike::build_scene`, with an `underlay` hook that draws the bands (theme lane fills)
  and headers;
- cross-lane edges get a small hand-off dot where they cross a band edge.

**Defaults:** redux-color and neo, as `defaults()` already says.

**Palette:** Lane; the Basic shapes (`shape_sections(&["basic"])`); "More shapes…" (the full
catalogue); edges as in flowchart.

**Inspector:** lane id, label and order; node and edge fields from `alp-graphlike`.

**Edits:**

| Command | Plan |
|---|---|
| everything flowchart already plans | minimal |
| lane Reorder | minimal (U-G) |
| a node into a lane | minimal when its declaration is alone on its line, else fallback |

**Deferred:** the "label cross-lane hand-offs" suggestion.

**Tests:**
- the lane diagnostics;
- every node rect lies inside its lane band;
- lane reorder and node-into-lane diff tests.

### K-Agentflow (single `agentflow.rs`, on `alp-graphlike`)

**Dialect:**
- headers `agentflow-beta` and `agentflow`; `new_header = "agentflow-beta"` (§1 item 1);
- containers: `flow` (required id, semantic, element kind `flow`) and `global` (no id, not
  semantic);
- `keyword_nodes`: `connector id["Label"]`;
- shape aliases: task→`rounded`, tool→`subroutine`, input→`lean-r`, decision→`diam`,
  refdoc→`lin-doc`, action→`hex`. Use the canonical keys in `alp_graphlike::shapes`. The alias
  is kept on output;
- `MetaPolicy::Open`:
  - acted on: shape, label, labelType, view, algorithm, curve, animate, animation;
  - convention keys: description, instruction, model, params, returns, value, example,
    connectorRef;
  - every other key is kept, with a warning on `__proto__`, `constructor` and `prototype`;
- `grid_inline: true`;
- id prefixes `n` and `flow`.

**Semantic warnings** (`validate_extra`):
- a reference edge `-.-` whose target is not a refdoc or a connector;
- a `connectorRef` whose part before the dot names no declared connector.
- Read the Agentflow guide pages (shapes, triggers, diagnostics, cheat sheet). They are not in
  the corpus.
  - Fetch them read-only from `packages/mermaid/src/docs/agentflow/` at commit `2086904e`.
  - If there is no network, implement only §12.33 and the corpus, and list the gap in the
    `//!` header.

**Layout:**
- layered; flows are clusters;
- a `view: collapsed` flow is laid out as a single node, with its edges redirected to it;
- `algorithm` is stored but ignored, and that is documented.

**Scene:**
- `build_scene` with `node_badges`: the `model` and `connectorRef` pills;
- `container_style`: flows use the theme's `flowContainerStroke`; `global` has a dashed border
  and the label "global";
- connectors use the connector shape.

**Palette** per §12.33.

**Inspector:**
- node: id, label, shape alias, the convention keys as Text, and the extra metadata as
  `MultilineText` of `key: value` lines;
- flow: id, label, instruction, model, collapsed, algorithm;
- connector: id, label, protocol, endpoint.

**Edits:**

| Command | Plan |
|---|---|
| every metadata key | minimal: through U-G's open-policy set and remove |
| everything flowchart plans | minimal |
| global-block membership changes | fallback |

**Tests:**
- the alias is kept;
- unknown metadata keys round-trip in order;
- multi-line `@{ }` blocks;
- connectors;
- `global`;
- collapsed flows;
- the oracle uses the `agentflow-beta` header.

### K-Grid (single `grid_layout.rs`)

**`parse`:**
- Requires `input.base`; without it, report an error diagnostic.
- Calls `base.parse(input)` and wraps the result as
  `GridModel { base_kind, base: Box<dyn DiagramModel>, map, cfg }`.
  - `map` is `config.grid.placements`, read with `config::deep_get`.
  - `cfg` holds columns, the gaps, padding, `titleGap`, the alignments and `edgeCornerRadius`.

**`DiagramModel`:**
- Delegates to `base`; `kind_id` is `grid_layout`.
- `property` for `row`, `column`, `horizontalAlign` and `verticalAlign`: the inline value
  wins, then the map value.
- `validate` adds:
  - `GRID_INVALID_COORDINATE`: not a safe integer;
  - `GRID_CELL_ALIGNMENT_CONFLICT`;
  - a warning for map keys starting with `__`.

**`plan_edits`, `templates`, `palette`, `inspector_schema`:**
- `plan_edits` delegates to `base_kind.plan_edits(&*grid.base, …)`.
- `templates`: "Flowchart grid" (the §12.2 example) and "Agentflow grid"
  (`agentflow-beta`), both with `layout: grid` frontmatter.
- `palette` is the base kind's.
- `inspector_schema` is the base kind's plus a "Grid cell" section: row, column, horizontal
  align, vertical align.

**`derived_geometry() = true`.**

**`auto_layout`** (written in this kind):
1. Ask `base_kind.auto_layout` for sizes only.
2. Place by the §12.2 rules:
   - explicit cells first;
   - row only: first free column;
   - column only: first free row;
   - neither: row-major scan with `columns`, or `ceil(sqrt(n))`;
   - siblings in the same cell stack in declaration order;
   - sparse tracks collapse;
   - coordinates are local to the parent container, with padding and `titleGap`;
   - direction does not rotate the grid.
3. Route with `alp_layout::route_orthogonal`, then `place_labels`.

**`build_scene`:** the track guides (one empty track on each side) under the scene of
`base_kind.build_scene(&*base, …)`.

**`placement_command`:**
- Inline-capable bases (dialects with `grid_inline`, which in practice means
  `base.property(id, "row")` is supported): the target cell becomes
  `Batch[SetProperty row, SetProperty column]`, planned minimally by U-G's metadata batch.
- Other bases: `None`, plus an info diagnostic: "placement-map editing comes later; edit
  `config.grid.placements` in Code".

**Corpus** (hand-written, about 10 `x-*.mmd` files, each detected as `grid_layout`):
- the §12.2 example;
- a map plus inline placement (inline wins);
- zero and negative coordinates;
- sparse collapse;
- stacking;
- a nested subgraph with its local grid;
- row-only and column-only placement;
- an invalid coordinate (in `INVALID`);
- an agentflow base;
- a state base using the map.

**Deferred:**
- placement-map writes, and with them the "Inline placements" preference;
- Normalise grid;
- line hops;
- `GRID_ROUTE_NOT_FOUND`.

**Tests:**
- the placement algorithm table;
- a drag gives a minimal inline edit of one line;
- a state-base grid renders and refuses the drag;
- the oracle accepts the output (§1 item 2).

## 7. Definition of done

**Every unit:**
- `cargo fmt --all -- --check` passes in the unit's worktree.
- `cargo clippy --workspace --all-targets -- -D warnings` passes.
- `cargo test --workspace` passes.
- No `unsafe`.
- No colour literal outside `alp-render/src/mermaid_theme.rs` and the generated brand file.
  Check with `git diff | grep -nE '#[0-9a-fA-F]{3,8}\b|Color\([0-9]'`.
- No file outside the unit's list was touched (check `git status`).

**Kind units, in addition:**
- `ALPANA_KIND=<id> cargo test -p alp-sync --test conformance` passes.
- `ALPANA_REQUIRE_ORACLE=1 ALPANA_KIND=<id> cargo test -p alp-sync --test oracle_kinds -- --ignored`
  passes.
- `cargo test -p alp-ui --test journey_<id>` passes.
- The `insta` summary snapshot has been reviewed.
- The `//!` header is updated.
- `INVALID` matches what the oracle rejects.

**M4 exit (INT):**
- `cargo xtask ci` is green, oracle included. Confirm the oracle tests ran: search the output
  for `oracle_`.
- `cargo test -p alp-layout --release --test perf` passes, and so does
  `cargo bench -p alp-canvas --bench frame` (both budgets).
- `cargo xtask bundle`, then manually, for each of the nine types:
  1. gallery → create;
  2. add, connect, edit and delete;
  3. check the code;
  4. paste the docs example;
  5. save, reopen, and check the layout is kept.
- Parent edits the spec:
  - §4.1 and §4.2: `alp-graphlike`;
  - §5.3 and §5.5: the new trait methods and `Reorder`;
  - §12.2, §12.12 and §12.33: §1 items 1–3;
  - §16.2: item 7;
  - Appendix G.1 and G.2: M4 status and gaps (the deferrals listed per type).
- Parent updates `docs/EXECUTION_PLAN.md` and `CLAUDE.md` ("M4 done", the new crate).
- Commit and push to `main`, then stop for the user's review (milestone pacing).

## 8. Worker brief (paste into every worker prompt, with the unit's section)

- **Repo and task.**
  - Repo `/Users/rsubramaniam/Projects/Alpana`. Read `CLAUDE.md`, this plan's §0–§3, and your
    unit's section.
  - For a kind unit, also read: ADR-0007 and ADR-0009; `crates/alp-core/src/{kind,model,schema,layout}.rs`;
    the type's spec section; and the type's docs page (`corpus/<kind>/` holds every example).
  - Flowchart (`crates/alp-graphlike` after U-G, `crates/alp-diagrams/src/flowchart/` before)
    is the template for parser, planner and tests.
- **Files.**
  - Touch only the files your unit owns. If you need a change elsewhere, stop and report it in
    your handback; do not make it.
  - Do not edit `Alpana_Specification.md`; the parent does. Report spec and docs disagreements
    in your handback.
  - Do not touch `registry.rs`, `Cargo.lock` or any `Cargo.toml` unless your unit owns them.
    No new external crates.
- **Writing files.**
  - At most about 300 lines per `Write` or `Edit` call. Build big files in chunks: write the
    first part, then append. Larger tool calls time out.
  - In a kind with a folder, keep each submodule under about 800 lines. Single-file kinds may
    grow to ADR-0007's limit of about 3,000 lines; report it if yours would go past that.
  - Move code with `git mv` and `sed`; never retype moved code.
- **Rules.**
  - `unsafe` is forbidden.
  - No hard-coded hex or RGB colours: use `alp_render::mermaid_theme` and never brand
    colours. If a Mermaid theme variable is missing, use the closest existing one and say so in
    the handback.
  - Kind files never import another kind. Shared crates never name a concrete kind or match on
    a `DiagramTypeId`.
  - Treat input as untrusted: no panics (no unchecked indexing or slicing on char boundaries),
    no recursion on input depth (scope stacks capped at 1,000), a 10 MB input cap.
  - Never execute `click`, `callback` or `link` targets; record them only.
  - The official Mermaid 12.3 docs and corpus are the truth. Where the spec disagrees, follow
    the docs and report it.
  - Every planner wraps its plan in `alp_core::plan_check::checked_plan`. A wrong plan must
    return `None`, never reach the engine's debug panic.
- **Testing.**
  - Name oracle tests `oracle_*` and mark them `#[ignore = "oracle"]`.
  - Before finishing, run `cargo fmt --all` in your worktree (only your files should change;
    revert anything else), then the DoD commands (§7).
  - Do not commit, branch or push. Leave the changes in the worktree.
- **Handback.**
  - Which files changed.
  - Test results, with the counts of corpus files passed and invalid.
  - What was deferred.
  - Spec flags.
  - Anything you needed from another unit.

## 9. Risks

| Risk | Mitigation |
|---|---|
| The U-G move breaks Flowchart in subtle ways (paths, visibility, behaviour). | Pure `git mv` first, checked against the byte-identical canonical output of 116 files and the green flowchart oracle. Dialect hooks come in a second step. |
| Parallel worktrees conflict in shared files. | Ownership table (§4). Shared contracts land first (wave 1). The only cross-cutting edit (the `Reorder` arm) is U-C1's. The registry needs no edits. |
| Orthogonal routing is the hardest algorithm and could stall the kinds. | Kinds compile against the step-1 skeleton and keep today's routing until U-L lands. U-L3 switches the defaults last. |
| Grid Layout semantics cannot be checked by the 12.3.0 oracle. | §1 item 2: follow §12.2 exactly, with unit tests of the placement rules; flagged in G.2. |
| A kind blows its size budget (Class, Use Case). | The deferrals are listed per type. Minimal plans may fall back for rare commands; acceptance 4 needs "a single canvas edit changes only the affected lines" for the common ones, which are listed as minimal. |
| A debug panic from a failed plan. | `checked_plan` everywhere; the conformance label-edit check runs in debug. |
| Cold builds in each worktree are slow. | Expected. Run the per-crate tests (`-p alp-diagrams`, `--test conformance`) while working and the whole workspace once at the end. |
| A theme variable is missing in `mermaid_theme`. | U-C2 fills in the full list first. Workers report gaps; they never add colours. |
| `agentflow` and `agentflow-beta` drift in later Mermaid releases. | `new_header` is one constant in the dialect, chosen against the pinned oracle. |
| ADR-0007's folder rule, and the user's main-only rule, when merging worktrees. | Parent confirms the folders with the user at kickoff. Worktree diffs are applied to `main` locally and no branch is pushed. |

# ComplexDiag plan: canvas editing for the 12 "Code only" diagram types

**Branch:** `ComplexDiag` (worktree `../Alpana-ComplexDiag`). Parallel branches: `DAC` (Codex, Diagram-as-Code / Python), `main` (bug fixes). Merge to `main` later.
**Status:** plan only, awaiting approval. No code written yet.
**Research basis:** official Mermaid 12.3 pages (fetched), the local `corpus/<kind>/` examples, PyPI metadata and public editor docs. Items marked *(unverified)* were not confirmed against a primary source.

## Resume Work (bookmark: update after every kind, commit and push to `ComplexDiag`)

**Say "Restart from last point"** and read this section first. Worktree: `/Users/rsmaniam/Projects/Alpana-ComplexDiag` (branch `ComplexDiag`; never edit `/Users/rsmaniam/Projects/Alpana`, which is `main`, or `Alpana-DAC`). Start every shell command with `cd /Users/rsmaniam/Projects/Alpana-ComplexDiag &&`.

**Scope approved by the user:** everything Mermaid can express, now, for all 12 kinds including C4. "DAC only" badge is deferred until the DAC branch merges. After that merge, continue with the rest.

**Method:** shared engine `crates/alp-diagrams/src/linedoc/` (parse, model, commands, minimal-edit planner, `tree::drop_command`, `ui` helpers, `testing` helpers). A kind = `<kind>.rs` (header doc, `KIND`, art) + `<kind>/{grammar,scene,tests}.rs`. Convert a stub with `python3 /private/tmp/claude-501/s/145510520715/scratchpad/cd/conv.py <kind> <Struct>` after writing `<kind>/grammar.rs` with a `{{META}}` placeholder (the scratchpad may be gone; the recipe is: delete the stub's `struct`+`impl DiagramKind`, keep `art` and tests, add `mod grammar; mod scene; #[cfg(test)] mod tests;` and `pub const KIND: &dyn DiagramKind = &LineKind::<grammar::X>::NEW;`, copy the metadata fns into the `Grammar` impl, call `super::illustration(dark)` if the stub has it).

**Per-kind gate (all must pass before commit):** `cargo test -p alp-diagrams <kind>::`; `ALPANA_KIND=<id> cargo test -p alp-sync --test conformance`; `ALPANA_REQUIRE_ORACLE=1 ALPANA_KIND=<id> cargo test -p alp-sync --test oracle_kinds -- --ignored` (needs `tools/oracle/node_modules`, symlinked from the main tree and untracked); `cargo fmt -p alp-diagrams`; `cargo clippy -p alp-diagrams --all-targets -- -D warnings`. Run the full `cargo xtask ci` at the end of each phase.

| Kind | Status |
|---|---|
| framework `linedoc` | done |
| pie | done, pushed |
| mindmap | done, pushed (synonyms and grid_capable restored in the treeview commit) |
| treeview | done, pushed (unit tests, conformance, oracle all pass) |
| treemap | done, pushed (unit tests, conformance, oracle pass; squarified layout, resize rescales value) |
| ishikawa | done, pushed (unit tests, conformance, oracle pass; fishbone layout) |
| xychart | done, pushed (unit tests, conformance, oracle pass; every value is a draggable part) |
| radar | done, pushed (unit tests, conformance, oracle pass; vertices are draggable parts) |
| sankey | done, pushed (unit tests, conformance, oracle pass; flow handles, node rename rewrites every row) |
| venn | done, pushed (unit tests, conformance, oracle pass; ring layout, resize writes size) |
| cynefin | done, pushed (unit tests, conformance, oracle pass; fixed regions, items drag between domains) |
| wardley | done, pushed (unit tests, all 19 corpus files conform, oracle pass; drag writes [visibility, evolution]) |
| c4 | done, pushed (unit tests, conformance, oracle pass; shapes flow in rows in statement order, brace bodies are subtrees) |
| ALL 12 KINDS DONE | QA sweeps (qa_palette, qa_misc, qa_ui) run clean for the new kinds apart from legitimate refusals; workspace tests pass. Next: cargo xtask ci, screenshot check of each kind (ALPANA_SCREENSHOT), then report to the user. Merge with DAC comes after. |

**Gotchas learned:** header entry has reserved id `1<<61`; non-element statements (`kind() == "raw"`, e.g. mindmap decorations) get ids from `1<<60`, so engine renumbering never collides; the engine only renumbers elements. `Reorder{before}` adopts the target's depth. Multi-line statements use `Grammar::needs_more`. After a kind lands, run `cargo test -p alp-ui --test gallery` (the code-only badge test uses Mindmap as its stub example: it still passes only because the test looks the kind up by name; re-check after each kind) and the alp-ui QA sweeps (`cargo test -p alp-ui --test qa_palette -- --ignored --nocapture`, same for `qa_misc`, `qa_ui`) once all kinds are in. The converter script must also copy grid_capable; when you delete a duplicate method from a grammar, check that str.replace did not remove both copies. Grammar::after_edit was replaced by Grammar::check (returns Err to refuse and roll back a command). The converter turns Some(art::..) into Some(super::art::..). `LineItem::parts()` makes sub-elements (series points): ids live in `Entry.parts`, selection/drag resolve through `LineModel::locate`; Haiku commits earlier captured half-edited framework files, so stage only finished paths. Grammar::normalize runs after each command before check (radar pads curves when an axis is added). Grammar::connect takes (entry, Option<part>) ends; Grammar::set_part_hook lets a kind rewrite several statements (Sankey node rename). A Sankey flow's label is "From → To" and editing it re-points that row only. Grammar::set_hook rewrites other statements on a property edit (Wardley component rename). LineItem::outdent prints a closing brace one level shallower than its depth (C4, Wardley pipelines).

## 1. Key findings

1. **All 12 types have official Mermaid syntax.** None is strictly "DAC only" today. They show "Code only" because Alpana has no parser, so `gallery::Entry::new` finds no model for the header-only starter. Once a kind parses its starter, the badge disappears with no gallery change.
2. "Architecture C4" is two things: `architecture-beta` is already implemented; the stub is **C4** (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment`).
3. **Where Mermaid is genuinely too weak**, so DAC (Python) adds value:
   - **C4:** Mermaid's C4 is experimental. Placement is statement order only; there are no tags, sprites, links or legends. A Structurizr-style Python model (`buildzr`) can express more. This is the one real "DAC only" candidate, for the features Mermaid cannot carry.
   - **Wardley, Cynefin, Ishikawa:** Mermaid beta. No Python library gives a verified advantage; they stay Mermaid.
   - The other eight have no Python-only capability gap.
4. **Python rendering is not free.** matplotlib, squarify, matplotlib-venn and graphviz (needs the Graphviz binary) give browser-free SVG. plotly static export needs kaleido and Chrome, so it is unsuitable for a sandboxed helper. This is input for Codex's DAC work, not something this branch builds.

## 2. Recommendation on "DAC only"

Build the badge mechanism, but label nothing "DAC only" yet.

- Replace `Entry::code_only: bool` with a tri-state **`Editing { Canvas, CodeOnly, DacOnly }`**. A kind reports `DacOnly` through a new default method `DiagramKind::mermaid_coverage()` (`Full | Partial | None`), set only when Mermaid cannot carry the feature.
- Until the DAC branch lands an engine, `DacOnly` has no consumer. The gallery change is merged after DAC and wired to its engine id.
- Per-feature gaps (C4 tags, sprites, links) become "available when using Python" hints in the inspector, not a type-level badge.

## 3. Common infrastructure (Phase 0, built once)

| Piece | Where | Purpose |
|---|---|---|
| Indent-tree CST helper | `alp-mermaid-common` | Shared by mindmap, treemap, treeView, ishikawa: indent levels, sibling order, minimal re-indent edits, move/reparent as span edits. |
| Axis/scale + polar helpers | `alp-render` | Nice ticks, value-to-pixel scales, arc and sector paths (pie, radar, xychart, wardley axes). |
| Handle toolkit | `alp-canvas` | Reusable drag handles (slice boundary, bar top, radar vertex, link width) that emit a `placement_command` with a numeric prop. |
| Coverage tri-state | `alp-core`, `alp-ui` | Section 2. |
| Test kit | `alp-diagrams` tests | For every kind: corpus round trip, byte-identical re-save, one-edit-one-line, `mmdc` oracle, `derived_geometry` true. |

All 12 kinds use `derived_geometry() == true` (ADR-0012): the sidecar stores only the camera; a drag reaches the model through `placement_command`. No new `ModelCommand` variant unless a phase proves it needs one (then an ADR). Each kind follows ADR-0007: one `<kind>.rs` entry point with a `<kind>/` folder (`model, parser, serialize, plan, edits, layout, scene, palette, tests`) as `quadrant/` and `kanban/` do.

## 4. Per-type design

Grammar column is from the official docs; "write-back" is what a canvas gesture changes in the text.

### Phase 1: indented trees (shared CST helper)

**Mindmap** (`mindmap`). Indent tree; shapes `id[text] (text) ((text)) ))text(( )text( {{text}}`; `::icon()`, `:::class`.
- Layout: tidy tree (Reingold-Tilford/Buchheim; flextree for variable node size), radial option. Reference: markmap (MIT).
- Canvas: Tab = child, Enter = sibling, drag a node onto another = reparent (re-indent), shape/icon/class in inspector.
- Pitfalls: Tab/Enter must create the node and enter label edit in one step; collapse state lives in the sidecar.

**TreeView** (`treeView-beta`). Indent or box-drawing; trailing `/` = directory; `:::highlight`, `## description`, `icon(pack:name)`.
- Layout: indented list. Preserve the author's style (indent vs box-drawing) on edit.
- Canvas: drag to reorder/reparent, Delete with confirm, rename, icon picker. Icon packs are not bundled by Mermaid; use `alp-icons`.

**Ishikawa** (`ishikawa-beta`). First line = effect, then categories, causes, sub-causes by indent.
- Layout: spine with ribs alternating above/below; causes branch off each rib at a fixed angle. Category set is user data (do not hard-code 6 Ms).
- Canvas: add category/cause under selection, reorder, reparent.
- Open: quoting rules are undocumented; test against `mmdc`.

**Treemap** (`treemap-beta`). Indent hierarchy; `"Section"`, `"Leaf": value`, `:::class`, `classDef`.
- Layout: squarified (Bruls, Huizing, van Wijk 2000). Reference: d3-hierarchy / squarify.
- Canvas: edit value (inspector, or drag a tile edge to rescale against its sibling), reparent by drag, class from palette. Tiny leaves need a minimum hit size and a list fallback.

### Phase 2: data charts (handles write numbers)

**Pie** (`pie [showData]`, `title`, `"label" : value`). Clockwise in source order.
- Canvas: drag a slice boundary to change two adjacent values (sum preserved); drag a slice to reorder; add/delete slice. Negative values are rejected by Mermaid; refuse in the editor.
- Config: `textPosition`, `donutHole`, `legendPosition`, `highlightSlice` in the inspector.

**XY chart** (`xychart`, `x-axis`, `y-axis`, `bar`, `line`, `horizontal`).
- Canvas: drag a bar top or line point to set its value; axis min/max and categories in the inspector; add series. Series colours come from the palette only (Mermaid limit).

**Radar** (`radar-beta`; `axis`, `curve`, `max`, `min`, `ticks`, `graticule`).
- Canvas: drag a vertex along its axis to set the value; add/rename axis; one curve per series. Both curve value forms (list, keyed by axis id) must round-trip; keep the author's form.

**Sankey** (`sankey`; CSV `source,target,value`).
- Layout: d3-sankey algorithm (relaxation, alignment from `nodeAlignment`). Reference: d3-sankey (BSD-3).
- Canvas: drag a link-width handle to change the value (write back to the row, not just geometry); draw a link between two nodes; rename a node (rewrites every row that uses it). Node order within a column is derived, so it is not draggable.
- Pitfall: CSV quoting and `%%` comments must survive edits.

### Phase 3: positional and framework diagrams

**Venn** (`venn-beta`; `set A["Alpha"]:20`, `union A,B["AB"]:3`, indented `text`, `style`).
- Layout: area-proportional circles (venn.js approach: MDS start plus least-squares fit); fall back to equal circles when no exact solution exists.
- Canvas: change size (inspector, or resize handle), create a union by dragging an overlap, add text nodes. Sets must precede unions that use them: the editor enforces order.

**Cynefin** (`cynefin-beta`; domains `clear complicated complex chaotic confusion`, quoted items, `a --> b : "label"`).
- Layout: fixed domain regions. Confusion shows at most 3 items plus "+N more".
- Canvas: drag an item between domains (moves its line to the other block), draw a transition between domains. Self-loops are silently ignored by Mermaid, so refuse them.

**Wardley** (`wardley-beta`; `component N [vis, evo]`, `anchor`, `note`, `evolve`, `pipeline`, links `->`, `+>`, `-.->`).
- Positions are semantic: `[visibility, evolution]` in 0..1. A drag writes the two numbers (rounded to 2 decimals); evolution stays on X, visibility on Y.
- Canvas: drag components, anchors and notes; draw links; evolve-arrow handle; decorators in the inspector. This is the one Phase 3 kind where a drag changes a coordinate in the text, so the "one edit changes one line" test applies to the coordinate token.

### Phase 4: C4

**C4** (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment`; `Person/System/Container/Component(...)`, `Boundary`, `Rel*`, `Update*Style`, `UpdateLayoutConfig`).
- Layout: layered (Dagre-like) inside boundaries, using the existing `alp-layout` engine, plus Mermaid's `c4ShapeInRow` / `c4BoundaryInRow`. Mermaid itself lays out in statement order, so Alpana's canvas layout is a preview. Dragging rewrites statement order only, and the sidecar cannot store free positions for it. This is where the DAC branch adds value.
- Canvas: palette of the element kinds, draw `Rel`, direction variants `Rel_U/D/L/R`, boundaries as containers, styles through `Update*Style`.
- Biggest kind: five headers, positional and `$name=` named arguments (must be preserved on edit). Split into 4a (Context + Container) and 4b (Component, Dynamic, Deployment).

## 5. Order and size

| Phase | Kinds | Rough size |
|---|---|---|
| 0 | infrastructure, coverage tri-state | 1 |
| 1 | mindmap, treeView, ishikawa, treemap | 4 |
| 2 | pie, xychart, radar, sankey | 4 |
| 3 | venn, cynefin, wardley | 3 |
| 4 | C4 (a, b) | 2 |

One commit per kind. Each kind is done when: corpus examples all parse; unchanged re-save is byte-identical; each canvas edit changes only its own lines; `mmdc` accepts the serializer output; kittest drive test for create/edit/drag/undo; the gallery badge is gone; wiki page updated.

## 6. Risks and open questions

- **Beta syntax drifts** (`*-beta` keywords change between Mermaid releases). Detect both the `-beta` and bare forms; pin tests to the 12.3 corpus.
- Corpus coverage differs per type; any doc statement marked "not documented" above needs an `mmdc` probe before the parser accepts or refuses it.
- Reparenting by drag in four indent-tree kinds is the highest-risk edit (re-indent of a whole subtree); the shared helper must be proven first (Phase 1 starts with mindmap).
- `main.rs` is shared with Codex and Gemini; keep `alp-app` changes to near zero (kinds register through `registry.rs`).
- Decision for the owner: C4 is the only DAC-only candidate. Do we ship Mermaid C4 canvas editing now (Phase 4) or hold C4 until the DAC engine exists?

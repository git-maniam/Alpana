# M5 plan: the Structured family

**Status: done.** See [Outcome](#8-outcome).

Scope (spec §17): Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling and Packet, on slot-based canvas tools (§5.4). Exit: acceptance 1–4 of §16.3 for these nine types. Worker brief: [M4_PLAN.md](M4_PLAN.md) §8. Kind steps: M4_PLAN §6 steps 1–9.

## 0. Decisions

- **All nine kinds use `derived_geometry() == true`.** Every position is computed from the model (lifelines, lanes, time axis, columns, bit rows). The sidecar stores only the camera.
  - A drag reaches the model only through `placement_command` (wired in M4).
  - Spec §5.7's sentence about ordinal sidecar keys for sequence messages and gantt tasks becomes moot.
- **Structured canvas = three small contract additions plus one change in meaning (§2).** No new `ModelCommand` variant and no new `FieldType`. Slot position travels as props defined by each kind. Dates, durations and `after` ids are `Text`/`Identifier` fields validated by `apply` (`ModelError::Invalid`).
- **ZenUML is a real kind with reduced scope, not a wrapper.** Its grammar is unrelated to `sequenceDiagram`, and ADR-0007 forbids one kind importing another. Detection-only would fail acceptance 1. It shares drawing with Sequence through `alp-render::lifeline`.
- **Folders (confirmed by the user at kickoff).** Each kind gets `<kind>.rs` plus a private `<kind>/` folder. Packet and Journey stay single files if they finish under 1,500 lines.
- **Merging as in M4.** Workers use separate git worktrees and do not commit. The parent applies diffs to `main` in wave order and runs `cargo xtask ci` between merges. No branch is pushed.
- **The registry needs no edit:** all nine kinds are registered as M2 stubs.

## 1. Spec/docs disagreements (verify each with `tools/oracle`, mermaid 12.3.0; the parent updates the spec)

1. **ZenUML "not bundled" (§12.18).** The oracle's mermaid-cli registers `@mermaid-js/mermaid-zenuml` 1.0.1, so `mmdc` renders it. Verify an obviously broken file fails. If ZenUML never errors, add a self-check (our output re-parses with zero diagnostics) and record it in G.2. Keep the inspector info note.
2. **GitGraph header (§12.14).** Corpus has `gitGraph:`, `gitGraph LR:`, `TB:`, `BT:`. Verify `switch`, `branch x order: n`, quoted branch names, `cherry-pick … parent:`. Accept every header form, keep as written.
3. **Gantt (§12.9).** Corpus has `weekend friday`, `until b c` (several ids), `vert` tasks, `tickInterval 1decade`, trailing `%%` on a task line; verify duration units (ms, s, m, h, d, w, M, y).
4. **Packet (§12.22).** Verify whether `mmdc` rejects gaps/overlaps (then they are parse errors, with an `INVALID` code); `packet` without `-beta`; `bitOrder` is v12.
5. **Kanban duplicate ids** (`kanban/003`). Verify it renders. Duplicate is a warning; second element's layout key falls back to `kanban:<column>#k`.
6. **Event Modeling frame order** (`eventmodeling/010` has frames 03, 02, 04). Verify from the SVG whether x follows frame number or source order; it decides the slot rule.
7. **Journey (§12.8).** Verify score 0, 7, 3.5 and a task without actors. Mermaid's acceptance sets the parse rule; the spec's 1–5 and "at least one actor" become warnings.
8. **Timeline (§12.17).** Verify `LR|TD` (is `TB` accepted?), `<br>` in section names, `:` inside event text.
9. **Sequence (Appendix B.2).** Verify half and stick arrow glyphs, central-connection `()` forms, `participant X@{…} as Alias` order, decimal `autonumber` arguments.
10. **Gantt "Convert to fixed start date?" (§12.9).** No confirmation contract: dragging a task whose start is `after X` is refused with a reason (§2 item 4); change it in the inspector. Record in G.2.
11. **GitGraph ⌥-drag cherry-pick (§12.14)** clashes with ⌥-drag duplicate. The Merge and Cherry-pick palette items set the default connector (`PaletteAction::EdgeStyle`); `Connect` from a commit to a lane then produces `merge` or `cherry-pick`.
12. **Doc drift:** the `ModelCommand::AddElement` comment in `alp-core/src/model.rs` (lines 67–69) mentions an `after` field that does not exist. U-C1 fixes it.

## 2. Contract additions (U-C1; every default keeps FreeGraph behaviour byte-identical)

1. **`DiagramKind::slot_command`** (`alp-core/src/kind.rs`, default `None`):
   ```rust
   /// Structured kinds: rewrite a command created at canvas point `at` (palette drop,
   /// connect release) so it lands in the slot under that point: insertion index, lane,
   /// section, time, bit. Usually the same command with kind-specific slot props added.
   fn slot_command(&self, model: &dyn DiagramModel, geometry: &Geometry,
       cmd: &ModelCommand, at: Point, measurer: TextMeasurerRef<'_>) -> Option<ModelCommand> { None }
   ```
   `alp-sync` `apply_command_at`, for derived kinds with `Some(at)`: replace `cmd` with `slot_command(…)` when it returns `Some`. One command gives one planned insert (minimal edit, no Batch fallback).
2. **`CanvasAction::Connect` gains `at: Point`** (release point). `alp-ui/src/editor/actions.rs` passes it through `apply_command_at`. Update every construction site: canvas, `panels.rs`, journeys, demo source.
3. **Element behaviour:**
   ```rust
   pub enum DragAxis { Free, Horizontal, Vertical, Locked }
   pub struct ElementBehaviour { pub drag: DragAxis, pub resize: ResizeEdges /* bitflags N,E,S,W */ }
   fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour; // default Free + all (nodes), Locked (edges)
   ```
   `CanvasElement` gains `behaviour`. The canvas constrains the move delta and shows only allowed resize handles. An edge whose drag is not `Locked` can be dragged by its body and emits `SetRects` with its row rect. Derived kinds may put such edges in `Geometry::rects` (update the docs). `alp-ui/src/editor/source.rs` uses `geometry.rects[edge]` when present, else the route's bounding box.
4. **Refusal reason.** `ChangeReport` gains `refused: Option<String>`, filled when `placement_command` or `slot_command` yields a command that `apply` rejects with `ModelError::Invalid(r)`. The status bar shows it; shapes snap back.
5. **Drop indicator.** `fn slot_indicator(&self, model, geometry, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)>` (default `None`); `CanvasSource::drop_indicator(moving, at)`; one overlay line in `alp-canvas/src/view/overlay.rs`.
6. **`Reorder` meaning (doc only):** `before` may name a sibling in another container of the same kind, and the element moves there. `Reparent` keeps "move to the end of the container".
7. **Tests.** Engine tests in `alp-sync/tests/engine.rs` with a toy derived kind: `slot_command` for add and connect, one undo step, the refusal reason, the behaviour axis honoured. Add `alp-ui/tests/support/structured.rs` with slot drop and drag helpers.

## 3. Shared helpers (U-C2; kind-neutral, never names a kind)

- **`alp-render::mermaid_theme`:** every colour the nine kinds need, for all five themes, as Mermaid's own constants. Sequence (actor, signal, activation, labelBox, loopText, sequenceNumber, note); Gantt (section 0–2, task/active/done/crit, grid, todayLine, exclude, vertLine); Git (`git0–7`, `gitInv0–7`, `gitBranchLabel0–7`, commit and tag label); `cScale0–11` and `cScaleLabel0–11`; Journey (`fillType0–7`, actor palette, face); Packet; Kanban priority stripes; Event Modeling reuses `em_*`. Workers report gaps; they never add colours.
- **`alp-render::lifeline`** (Sequence, ZenUML): participant headers (actor, boundary, control, entity, database, collections, queue icons built on `basic_shapes`), lifelines, activation bars, messages (solid/dotted, self-loop, central connection), fragment frames with label tab and branch dividers, notes, sequence-number badges; plus `alp-render::edge::Marker` variants: filled, open, cross, half-top, half-bottom, stick.
- **`alp-render::bands`:** lane/column bands with header labels, alternating fills, tick axis with labels and grid lines, vertical marker line.
- **`alp-mermaid-common::indent`:** an indentation outline of body lines (depth, span; mixed tab/space rule stated). Used by Kanban, Timeline, Journey; M6 reuses it.
- **`alp-mermaid-common::meta`:** lossless `@{ key: value, … }` and JSON-object reader with value spans and an edit helper. Used by Kanban metadata and Sequence participant `@{ "type", "alias" }`.
- **No `alp-layout` changes.** Gantt's date engine (dayjs subset, durations, excludes, weekends, `after`/`until`, d3 `axisFormat`) stays in `gantt/`.

## 4. Units, ownership, waves

Paths in K- rows are under `crates/alp-diagrams/src/` and `crates/alp-ui/tests/`. "Corpus" means `corpus/<kind>/INVALID` and new `x-*.mmd` only.

| Unit | Owns | Needs | Days |
|---|---|---|---|
| U-C1 contracts | `alp-core/src/{kind,layout,model(doc)}.rs`; `alp-sync/src/document.rs`, `tests/{engine,support}`; `alp-canvas/src/{source.rs,view/**}`; `alp-ui/src/editor/{actions,source}.rs`; Connect call sites in tests/examples; `alp-ui/tests/support/structured.rs`; ADR-0012 | — | 2 |
| U-C2 helpers | `alp-render/src/{mermaid_theme,lifeline,bands,edge}.rs`, `lib.rs`; `alp-mermaid-common/src/{indent,meta}.rs`, `lib.rs` | — | 2 |
| K-Sequence | `sequence.rs`, `sequence/**`; corpus; `journey_sequence.rs` | C1, C2 | 5 |
| K-Gantt | `gantt.rs`, `gantt/**` | C1, C2 | 4 |
| K-GitGraph | `gitgraph.rs`, `gitgraph/**` | C1, C2 | 3 |
| K-EventModeling | `eventmodeling.rs`, `eventmodeling/**` | C1, C2 | 3 |
| K-Kanban | `kanban.rs`, `kanban/**` | C1, C2 | 2 |
| K-Packet | `packet.rs` | C1, C2 | 1.5 |
| K-Timeline | `timeline.rs`, `timeline/**` | C1, C2 | 2 |
| K-Journey | `journey.rs` | C1, C2 | 1.5 |
| K-ZenUML | `zenuml.rs`, `zenuml/**` | C1, C2 | 4 |
| INT | spec, plans, CLAUDE.md, Appendix G, final CI and bundle | all | 1 |

**Waves** (at most 6 workers):
- **Wave 0:** U-C1 and U-C2. U-C2 delivers `indent`, `meta` and the theme fields first; the parent merges them so parser work can start.
- **Wave 1:** Sequence, Gantt, GitGraph, Event Modeling, Kanban, Packet. Kinds may start corpus and parser on the skeleton before U-C1 lands.
- **Wave 2:** Timeline, Journey, then ZenUML (after Sequence reports `lifeline` gaps).
- **Wave 3:** INT.

## 5. Per-type scope

Every kind follows M4_PLAN §6 steps 1–9, wraps every planner in `checked_plan`, and provides `slot_command`, `placement_command` and `element_behaviour`. Canonical-regeneration fallbacks must be listed in the `//!` header.

- **Sequence** (folder, ~5–6k lines: `lex, parser, model, serialize, edits, plan, layout, scene, palette, tests`). All §12.4 syntax: participants, actor and typed `@{}`, create/destroy, box, all B.2 arrows incl. half arrows and central connections, `+`/`-`, activate/deactivate, notes, nested fragments (capped at `MAX_DEPTH`), rect, autonumber, `link`/`links` (recorded only), `accTitle`/`accDescr`. Canvas: participants Horizontal (`Reorder`, implicit participants get explicit lines), messages Vertical edges (`Reorder`; end drag gives `Reconnect`), connect lifeline to lifeline with the row from `at`, notes by drop side, fragment dropped at a row, activation toggle as message prop. Fallback: "Surround with", box membership, adding a branch.
- **ZenUML** (folder, ~3.5–4.5k lines). Title, participants and `@Annotator`, `as`, sync `A.m(args) { … }`, async `A->B: t`, `new`, assignment, `return`, `@return`/`@reply`, `//` comments, while/for/forEach/loop/if/else/opt/par/try/catch/finally. Expressions kept as opaque spans. Deferred: re-nesting by drag, assignment-type editing, markdown in comments. Inspector shows the §12.18 note as `Field.help`.
- **GitGraph** (folder, ~3k). Every header form; commit `id`/`type`/`tag`; `branch [order]`; checkout/switch; `merge`; `cherry-pick id [parent]`. `replay.rs` mirrors Mermaid's branch pointer and diagnoses unknown branch, self-merge, duplicate ids. Branches are lanes (LR/TB/BT); a commit dropped on a lane inserts `checkout b` plus `commit`; connect commit→lane gives merge or cherry-pick by default connector; a reorder that breaks history is refused with a reason. Deferred: drag-to-empty creates a branch.
- **Gantt** (folder, ~4k). title, dateFormat, axisFormat, tickInterval, weekday, weekend, excludes, todayMarker, displayMode, sections; tasks with tags, id, start/after, end/duration/until; `click` recorded only. Date engine follows Mermaid semantics (computed in UTC). Canvas: horizontal drag = new start (fixed starts only), East resize = duration/end snapped to the tick, vertical drag = `Reorder`/section move, connect bar to bar = `after`. Deferred: date picker, live today line.
- **Timeline** (folder, ~2k). `timeline [LR|TD]`, title, section, period with events, continuation lines, `<br>`, `disableMulticolor`. Periods reorder or move between sections; events are child elements of their period.
- **User Journey** (file or folder, ~1.6–2k). title, section, task with score and actors. A task drag = horizontal reorder/section move plus vertical score change (snapped, `SetProperty`). Actors are legend chips (drag onto a task, or inspector token list). Test "arrange" replaces "connect".
- **Kanban** (folder, ~2k). Columns `id[Title]`; tasks with optional id; `@{ assigned, ticket, priority }` via `meta`; `ticketBaseUrl` (⌘-click with confirmation; http/https only). Cards move between columns; column headers Horizontal; "+ Add task" via `slot_command`; priority stripe.
- **Event Modeling** (folder, ~3k). `tf`/`timeframe`, `rf`/`resetframe`, type aliases, `Namespace.Entity`, inline data with backtick type, `[[ref]]`, `data` blocks, `->> nn`, compact and relaxed notation kept per file. Lanes are namespace × type; a drop creates a frame with the next free number in timeline order (§1 item 6); connect to an earlier frame gives `->> nn`; reset toggle. Deferred: data-block code editor.
- **Packet** (file, ~1.5–1.8k). `packet`/`packet-beta`, title, `a`, `a-b`, `+n`, comments, `bitsPerRow`, `showBits`, `bitOrder`. East resize = new width, shifts later `+n` and refuses overlaps; drag = reorder rewriting affected ranges; drop after last adds a field; a wrapped field has one hit rect per row segment.

## 6. Definition of done and exit

**Every unit:** M4_PLAN §7 (fmt, clippy `-D warnings`, workspace tests, no `unsafe`, no colour literals outside `mermaid_theme.rs`, only owned files touched).

**Kind units:**
- `ALPANA_KIND=<id> cargo test -p alp-sync --test conformance` green.
- `ALPANA_REQUIRE_ORACLE=1 ALPANA_KIND=<id> cargo test -p alp-sync --test oracle_kinds -- --ignored` green.
- `journey_<id>`: template → two slot drops → connect/arrange → in-place label edit → delete → Code text → `save_text` → reopen → identical rects.
- `INVALID` equals exactly what the oracle rejects; the `insta` summary is reviewed; the `//!` header lists supported, unsupported and fallbacks.

**M5 exit (INT):** `cargo xtask ci` green including the oracle; both perf budgets pass; manual bundle check per type (gallery → create, add, arrange/connect, edit, delete, check code, paste docs example, save, reopen); spec edits (§5.3, §5.5, §5.7, §12.x per §1, Appendix B.2, G.1, G.2); ADR-0012; update `CLAUDE.md` and `EXECUTION_PLAN.md`; push to `main`; stop for review.

## 7. Risks

| Risk | Mitigation |
|---|---|
| Canvas contract changes regress FreeGraph kinds | Every default reproduces today's behaviour; the M4 conformance and journey suites run in U-C1's DoD. |
| Gantt date semantics (dayjs, excludes, time zones) | Hand-written `x-*` cases with computed dates in unit tests; the oracle proves only syntax (G.2). UTC only. |
| ZenUML oracle too lenient | Self-check that our output re-parses cleanly; opaque spans keep round trips exact. |
| Sequence size and nesting edits | Folder, submodules under 800 lines; rare edits fall back (listed); `checked_plan` everywhere. |
| GitGraph reorder changes history meaning | Replay after every planned edit; refuse with a reason. |
| Packet/Event Modeling renumbering touches many lines | Acceptable under acceptance 4; diff tests assert the exact set. |
| Missing theme variables | U-C2 fills all five themes first; workers report gaps. |
| Merge conflicts in shared files | Ownership table; wave 0 first; no registry edits. |

## 8. Outcome

**Shipped:** the nine Structured kinds (Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey, Kanban, Event Modeling, Packet), each a `<kind>.rs` entry point plus a private `<kind>/` folder, all with derived geometry; the contracts of [ADR-0012](adr/0012-structured-canvas-contracts.md); the shared helpers of §3; the "Threshold and floor" UI ([UI_DIRECTION.md](UI_DIRECTION.md)). Spec §5.3–§5.7, §12 and Appendix G carry the oracle findings (§1 items 1–11 are resolved there; item 12 was fixed by U-C1).

**Deviations from this plan:**
- Packet is a folder, not a single file, and an East resize shifts the later fields (`+n` lines keep their text, absolute ranges are rewritten) instead of refusing overlaps.
- ZenUML's oracle is weak: `mmdc` never fails on ZenUML syntax errors, so `INVALID` is empty and a self-check (canonical output re-parses with zero diagnostics) stands in.
- Gantt has no "Convert to fixed start date?" dialog: dragging a task whose start is `after X` is refused with a reason.
- GitGraph's ⌥-drag cherry-pick is a `connector` property (`merge` or `cherry-pick`) chosen from the palette connectors; drag-to-empty creating a branch is deferred.
- Where Mermaid accepts input the spec called an error (Journey scores, Gantt duplicate ids, Event Modeling unknown references), the kind warns instead.
- Edits that fall back to canonical regeneration are listed in each kind's `//!` header.

**Known gaps:** the deferrals and canvas gaps in spec G.1, and the oracle harness not flagging error SVGs (G.2).

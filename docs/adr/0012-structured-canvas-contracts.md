# 0012: Structured canvas contracts

**Status:** accepted (extends ADR-0009's command model and ADR-0010's derived geometry)

M5 adds nine Structured-family types (Sequence, ZenUML, GitGraph, Gantt, Timeline, User Journey,
Kanban, Event Modeling, Packet). Their positions are computed from the model: lifelines, lanes,
time axes, columns, bit rows. The canvas therefore edits a *slot* (an insertion index, a lane, a
time, a bit) rather than a free position. All nine kinds use `derived_geometry() == true`, so the
sidecar stores only the camera, and a drag reaches the model only through
`DiagramKind::placement_command`.

This record covers the contract additions that make that possible. No new `ModelCommand` variant
and no new `FieldType` is needed: a slot travels as props defined by each kind, and dates,
durations and `after` ids are `Text` or `Identifier` fields that `apply` validates and refuses with
`ModelError::Invalid`.

Every default reproduces what the free-graph kinds did before M5, so no FreeGraph behaviour
changes.

## Contract changes

### `DiagramKind::slot_command`

```rust
fn slot_command(&self, model: &dyn DiagramModel, geometry: &Geometry,
    cmd: &ModelCommand, at: Point, measurer: TextMeasurerRef<'_>) -> Option<ModelCommand>
```

Rewrites a command created at canvas point `at` (a palette drop, a connector release) so that it
lands in the slot under that point; usually the same command with slot props added. The default
is `None`.

`DocumentEngine::apply_command_opts` calls it only for a kind with `derived_geometry()` and only
when the caller gave a point (`ApplyOptions::at`). If it returns `Some`, that command replaces
`cmd` before planning. One command is one planned insert: a minimal edit, no `Batch` fallback, one
undo step. The slot is read from the geometry the user saw, so the command is resolved against the
current state and not stored.

### `CanvasAction::Connect` carries `at`

`CanvasAction::Connect { from, to, at }` adds the release point in world coordinates. The editor
passes it through `apply_command_at`, so `slot_command` can read the row or time from it. A free
graph never reads it (its `Connect` creates no node, so the engine's placement code ignores it).

### `ElementBehaviour`

```rust
pub enum DragAxis { Free, Horizontal, Vertical, Locked }
pub struct ResizeEdges(u8); // N, E, S, W, NONE, ALL
pub struct ElementBehaviour { pub drag: DragAxis, pub resize: ResizeEdges }
fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour;
```

The types live in `alp_core::layout`. `ResizeEdges` is a small hand-written flag set (no new
crate). The trait default gives nodes and containers `Free` and all four sides, and edges `Locked`
and none. `CanvasElement` gains `behaviour`, and the canvas:

- constrains the move delta of a drag (and the arrow-key nudge) to the allowed axes, applying the
  strictest axis when a selection mixes behaviours, and drops the snap guides of a locked axis;
- offers only the resize handles whose sides are all allowed, and draws only those;
- lets an edge whose drag is not `Locked` be grabbed by its body. It emits `SetRects` with the
  edge's own rectangle, which the engine hands to `placement_command` like any node. A derived
  kind that wants this puts such an edge in `Geometry::rects` (a message row, a Gantt bar);
  `alp-ui`'s `EngineSource` uses that rectangle, else the bounding box of the route.

Cost: `EngineSource` asks the kind only when it has derived geometry, once per element and
revision. Free-graph kinds get the defaults directly, so their per-revision cost is unchanged. The
default method finds the element in `model.elements()`, so a derived kind with many elements
should override it rather than rely on the default.

### Refusal reason

`ChangeReport` gains `refused: Option<String>`. It is set when a command made by
`placement_command` or `slot_command` is refused by `DiagramModel::apply` with
`ModelError::Invalid(reason)`:

- for a placement the shapes snap back (derived kind) or the move is kept as a geometry-only step
  (sidecar kind, as before), and the report carries the reason;
- for a slot rewrite the engine returns `Ok` with a no-op report and `refused` set, not
  `Err`, because the gesture was valid and only its landing spot was not.

`Editor::dispatch` copies it into `last_error`, which the status bar shows. Compound gestures
(connect-to-new, insert-in-edge) stop at a refused first step without undoing anything. A command
that did not come from a hook, and every other `ModelError`, still return `Err` as before.
`ChangeReport::is_noop` ignores `refused`.

### Drop indicator

`DiagramKind::slot_indicator(model, geometry, moving, at) -> Option<(Point, Point)>` (default
`None`) is the line where `moving` (a dragged element, or `None` for a palette item or connector)
would land. `DocumentEngine::slot_indicator` forwards to it for a derived kind;
`CanvasSource::drop_indicator` (default `None`) exposes it; the canvas queries it each frame of a
move, a connector or a palette drag and draws one overlay line (`view/overlay.rs`,
`view/draw.rs`). The call must be cheap.

### `Reorder` meaning

Documentation only: `ModelCommand::Reorder { id, before }` also accepts a `before` that names a
sibling of the same kind in another container, and the element moves there (a Kanban card to
another column, a Timeline period to another section). `Reparent` keeps "move to the end of the
container". The `AddElement` comment no longer mentions an `after` field that never existed: a
position travels in props defined by the kind.

## Consequences

- A structured kind implements `slot_command`, `placement_command`, `element_behaviour` and (for a
  visible insertion bar) `slot_indicator`, on top of M4's `derived_geometry`.
- The conformance and journey suites for the nine kinds can test slot drops through
  `CanvasAction`s only (`alp-ui/tests/support/structured.rs`).
- The Gantt "Convert to fixed start date?" confirmation is not part of the contract: dragging a
  task whose start is `after X` is refused with a reason and the user changes it in the
  inspector.
- Spec §5.3, §5.4 and §5.7 need the matching edits (the parent makes them).

## M6 prep: parts, extent and slot buttons

Three additive contracts close the canvas gaps left by M5. Every default leaves the other kinds
unchanged.

- **`Geometry::parts: HashMap<ElementId, Vec<Rect>>`** (default empty). An element drawn in
  several pieces lists them all; `rects` keeps the one bounding rectangle used for selection and
  resizing. A Packet field that wraps over rows has one part per row (single-row fields have
  none). The canvas asks `CanvasSource::parts(id)` (default empty; the editor source reads
  `Geometry::parts`) and indexes and hit-tests every part, so a click on any row selects the
  field. `Geometry::contains(id, p)` answers the same question for a kind or test.
- **`Geometry::extent: Option<Rect>`** (default `None`). Content that is no element, such as the
  Event Modeling lane headers and bands, is unioned into `Geometry::bounds()`, so fit-to-view,
  the minimap and export include it.
- **`DiagramKind::slot_button(model, geometry, at) -> Option<&'static str>`** (default `None`)
  and the matching `CanvasSource::slot_button(at)`. A kind that draws a button which is no
  element names the palette item it stands for. A plain click (Select tool, editable canvas, no
  armed palette item) on it emits `AddFromPalette { item, at, parent: None }` and selects
  nothing; a double click on it does nothing. The existing `slot_command` then places the new
  element, so Kanban's "+ Add task" slot adds `task:plain` to the column the click is in, at
  the end.

The Packet resize handle still belongs to the last row's segment, as before.

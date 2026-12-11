# ADR-0011: Brandes-Koepf coordinates and orthogonal channel routing

Status: accepted (M4). Both features are opt-in through `Options`; the defaults stay
`CoordAlgo::Barycentric` and `Routing::Polyline` until U-L3, so Flowchart output is unchanged.

## Brandes-Koepf (`alp-layout/src/coord_bk.rs`)

`Options::coord == BrandesKoepf` replaces the barycentre placement of `coord.rs`.

- Type-1 conflicts (a segment crossing an inner dummy-dummy segment) are marked once.
- Four alignments (up/down x left/right) join each node with a median neighbour into blocks;
  the blocks are compacted with the same separation rules as `coord.rs`.
- The result is the mean of the two median values of the four layouts, after aligning them to
  the narrowest one. Long edges (dummy chains) end up in one straight column.
- A final per-layer projection (the isotonic solver of `coord.rs`) is a safety net; the median
  of valid layouts is valid, so it normally does nothing.
- Compaction uses an explicit stack, so deep graphs cannot overflow the call stack.

## Orthogonal channel routing (`alp-layout/src/route_orth.rs`)

`Options::routing == Orthogonal` applies to `layered`, `place_incremental` and `route_edges`.

- Each edge is routed in the frame of its level (cross axis `c`, flow axis `f`; TB, BT, LR and RL
  are the same code). It leaves its upstream end perpendicular to the ranks, runs in the channel
  between two ranks to the column of the next dummy (or the port of the downstream end), and so on.
- Back edges (reversed by cycle breaking) are routed in flow order too, so they follow their dummy
  column beside the nodes and cross no node. Adjacent-rank back edges use the normal channel with
  their own ports.
- Ports on a node side are ordered by the position of the next waypoint and spread at least
  10 pt apart. Straight edges stay straight.
- Horizontal segments of one channel get tracks: overlapping segments are ordered by pairwise
  crossing cost (cycles broken deterministically), disjoint ones share a track, and tracks are
  centred in the channel (at most 10 pt apart, fewer if the channel is narrow).
- Labels sit on their reserved label dummy (always free of nodes). Edges without one
  (fallback routes) use `labels::place_labels`.
- Self loops keep the current squared loop.
- Edges that cross a cluster border (their chain belongs to an enclosing level) and
  `route_edges` calls without a layout use the free router (`free_route.rs`), made axis-aligned.
  Corner rounding stays with the renderer (`edge_corner_radius`).

## Deviations from the plan

- Channels are not widened to fit the tracks; with many parallel segments the track step shrinks
  (to a minimum that may be below 2 pt). Widening needs a rank-spacing pass inside
  `component.rs` and is left for a follow-up if real diagrams need it.
- Back edges use the dummy-column route instead of side ports; it satisfies "outside the node
  columns" without crossing nodes in the same rank.

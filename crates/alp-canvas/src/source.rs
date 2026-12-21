//! The contract between the canvas widget and the document behind it.
//!
//! The canvas never owns or mutates a document. It reads a [`CanvasSource`] and answers every
//! gesture with a list of [`CanvasAction`]s; the host turns those into model and layout commands,
//! then bumps [`CanvasSource::revision`] so the canvas re-reads the source.

use alp_core::{DraftEdge, ElementId, Palette, PropKey, PropValue};
use alp_render::text::TextMeasurer;
use alp_render::{Lod, Scene};
use kurbo::{Point, Rect, Vec2};
use std::collections::HashMap;

pub use alp_core::layout::{DragAxis, ElementBehaviour, ResizeEdges};
pub use alp_core::EdgeEnd;

/// How the canvas treats an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementClass {
    /// A leaf shape: it can be moved, resized, connected and edited.
    Node,
    /// A shape that holds other elements (subgraph, group). It moves with its children.
    Container,
    /// A connection between two elements, drawn along a route.
    Edge,
}

/// One element as the canvas sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasElement {
    /// Stable id.
    pub id: ElementId,
    /// Bounds of a node or container. For an edge, the bounding box of its route.
    pub rect: Rect,
    /// What kind of element this is.
    pub kind: ElementClass,
    /// Locked elements cannot be moved or resized by dragging.
    pub locked: bool,
    /// Containing element, if any.
    pub parent: Option<ElementId>,
    /// Display label, used to seed in-place editing.
    pub label: String,
    /// For edges: source and target.
    pub ends: Option<(ElementId, ElementId)>,
    /// How a drag moves it and which resize handles it has. [`ElementBehaviour::NODE`] for
    /// nodes and containers, [`ElementBehaviour::EDGE`] for edges unless the source says
    /// otherwise. An edge that is not locked is dragged by its body and emits
    /// [`CanvasAction::SetRects`] with its own `rect`.
    pub behaviour: ElementBehaviour,
}

/// What the canvas needs from a document. Every method is called on the UI thread, once or more
/// per frame, so implementations must be cheap (return cached data).
pub trait CanvasSource {
    /// Changes whenever anything the canvas shows changed (elements, geometry, labels). The
    /// canvas rebuilds its spatial index only when this value differs from the last frame's.
    fn revision(&self) -> u64;

    /// Every element, back to front (later elements are drawn above and hit first).
    fn elements(&self) -> &[CanvasElement];

    /// The polyline of an edge in world coordinates, source to target, including both endpoints.
    fn route(&self, edge: ElementId) -> Option<&[Point]>;

    /// The scene for `ids` (already culled to the viewport, in z-order). `preview` holds rects
    /// that override the stored geometry while a drag or resize is in progress; edges attached
    /// to a previewed element are included in `ids` so the source can reroute them.
    fn scene(&self, ids: &[ElementId], preview: &HashMap<ElementId, Rect>, lod: Lod) -> Scene;

    /// Whether the canvas should enlarge small labels at low zoom, omitting overlaps.
    fn adaptive_labels(&self) -> bool {
        false
    }

    /// The palette of this diagram type.
    fn palette(&self) -> &Palette;

    /// False when the code has errors or the diagram cannot be edited on the canvas. Every
    /// mutating gesture is then disabled; pan, zoom and selection keep working.
    fn editable(&self) -> bool;

    /// Text measurement matching the one used for layout.
    fn measurer(&self) -> &dyn TextMeasurer;

    /// The bounds of all content, if any (used for fit-to-view and the minimap).
    fn bounds(&self) -> Option<Rect>;

    /// The pieces of an element drawn in several parts (a Packet field wrapped over rows), in
    /// world coordinates. The canvas hit-tests every piece besides [`CanvasElement::rect`].
    /// Default: none.
    fn parts(&self, id: ElementId) -> &[Rect] {
        let _ = id;
        &[]
    }

    /// The draggable rows inside an element (a class's members), in world coordinates, with a
    /// group number: a row can only be dropped among the rows of its own group. Default: none.
    fn member_rows(&self, id: ElementId) -> Vec<(Rect, u32)> {
        let _ = id;
        Vec::new()
    }

    /// The palette item a click at `at` presses when the diagram draws a button that is no
    /// element (Kanban's "+ Add task"). The canvas turns the click into
    /// [`CanvasAction::AddFromPalette`] and selects nothing. Default: none.
    fn slot_button(&self, at: Point) -> Option<&'static str> {
        let _ = at;
        None
    }

    /// Temporary unconnected canvas connectors waiting to be snapped to shapes (CR-002).
    fn draft_edges(&self) -> &[DraftEdge] {
        &[]
    }

    /// Whether "Surround with" (⌥⌘L) does something in this diagram. Default: no.
    fn can_surround(&self) -> bool {
        false
    }

    /// Structured kinds: the line (in world coordinates) where `moving` (a dragged element) or a
    /// new element (`None`: a palette item or connector being held) would land if released at
    /// `at`. The canvas draws it as one overlay line. Default: none.
    fn drop_indicator(&self, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
        let _ = (moving, at);
        None
    }
}

/// A request from the canvas to the host. The canvas emits them; it never changes the document.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasAction {
    /// Moves and resizes. Layout only (the code does not change). Emitted once, when the
    /// gesture ends; containers carry their descendants' rects along.
    SetRects(Vec<(ElementId, Rect)>),
    /// Delete elements (and what is attached to them).
    Delete(Vec<ElementId>),
    /// Copy elements, shifted by `offset`.
    Duplicate {
        /// Elements to copy.
        ids: Vec<ElementId>,
        /// Shift of the copies.
        offset: Vec2,
    },
    /// Wrap these elements in the kind's surround item (a Sequence fragment).
    SurroundWith(Vec<ElementId>),
    /// Create a palette item. `at` is where the new element's centre goes.
    AddFromPalette {
        /// [`alp_core::PaletteItem::id`].
        item: String,
        /// Centre of the new element, in world coordinates.
        at: Point,
        /// Container to create it in, or `None` for top level.
        parent: Option<ElementId>,
    },
    /// Create a palette item at `at` and connect `from` to it.
    ConnectToNew {
        /// Source element.
        from: ElementId,
        /// [`alp_core::PaletteItem::id`].
        item: String,
        /// Centre of the new element, in world coordinates.
        at: Point,
    },
    /// Connect two existing elements (`from == to` is a self-loop).
    Connect {
        /// Source element.
        from: ElementId,
        /// Target element.
        to: ElementId,
        /// Where the connector was released, in world coordinates (a structured kind reads the
        /// row or time from it).
        at: Point,
    },
    /// Move one end of an edge onto another element.
    Reconnect {
        /// The edge.
        edge: ElementId,
        /// Which end moved.
        end: EdgeEnd,
        /// The new endpoint.
        to: ElementId,
    },
    /// Move elements into a container (`None` = top level).
    Reparent {
        /// Elements to move.
        ids: Vec<ElementId>,
        /// New container.
        parent: Option<ElementId>,
    },
    /// Move one row inside an element (a class member) to the gap `to` (an index among all the
    /// rows, `0..=len`: the row goes before the row now at `to`).
    MoveRow {
        /// The element holding the rows.
        owner: ElementId,
        /// Row index now.
        from: usize,
        /// Gap index it moves to.
        to: usize,
    },
    /// Replace an element's label.
    EditLabel {
        /// The element.
        id: ElementId,
        /// New text; lines are separated by `\n`.
        text: String,
    },
    /// Insert a new node into an edge (A to B becomes A to new to B).
    InsertInEdge {
        /// [`alp_core::PaletteItem::id`].
        item: String,
        /// The edge.
        edge: ElementId,
    },
    /// Undo the last step (the host owns the undo stack).
    Undo,
    /// Redo the last undone step.
    Redo,
    /// Show the element's statement in the Code tab.
    RevealInCode(ElementId),
    /// Use this palette edge item as the default style of new connections.
    SetDefaultEdgeFromPalette(String),
    /// Replace or clear (`points.len() < 2`) manual bend waypoints on a routed edge (CR-001).
    SetEdgeRoute {
        /// The edge.
        edge: ElementId,
        /// Full route points (`>= 2`), or empty to reset back to automatic routing.
        route: Vec<Point>,
    },
    /// Create a temporary unconnected/partially-attached connector on the canvas (CR-002).
    AddDraftEdge {
        /// Optional snapped source node.
        from: Option<ElementId>,
        /// Optional snapped target node.
        to: Option<ElementId>,
        /// Polyline points (`len >= 2`).
        points: Vec<Point>,
        /// Palette edge style id.
        style_item: String,
        /// Human-readable style name.
        label: String,
        /// Edge style properties (`line`, `arrow`, etc.).
        props: Vec<(PropKey, PropValue)>,
    },
    /// Update endpoints or bends on a temporary draft connector (CR-001 / CR-002).
    UpdateDraftEdge {
        /// Synthetic draft edge id.
        id: ElementId,
        /// Optional snapped source node.
        from: Option<ElementId>,
        /// Optional snapped target node.
        to: Option<ElementId>,
        /// Polyline points (`len >= 2`).
        points: Vec<Point>,
    },
    /// Promote a temporary draft connector into a real Mermaid connection once both ends snap
    /// onto shapes (CR-002).
    PromoteDraftEdge {
        /// Synthetic draft edge id.
        id: ElementId,
        /// Source element.
        from: ElementId,
        /// Target element.
        to: ElementId,
        /// Release point in world coordinates.
        at: Point,
        /// Manual bends to preserve if `len > 2`.
        route: Option<Vec<Point>>,
    },
}

/// Edge style armed in Edge Drawing mode (CR-002).
#[derive(Debug, Clone, PartialEq)]
pub struct ArmedEdge {
    /// Palette item id (e.g. `"arrow"`, `"thick"`, `"dotted"`).
    pub item: String,
    /// Display name shown in the canvas drawing banner.
    pub label: String,
    /// Edge properties carried into new freehand/connected edges.
    pub props: Vec<(PropKey, PropValue)>,
    /// Whether the connector may have a free end (an unattached draft). `false` for a
    /// Hierarchy "Branch" (CR-008): it joins two nodes or adds a child, nothing else.
    pub dangling: bool,
}

/// The payload of a palette drag, accepted by the canvas as an egui drag-and-drop payload.
///
/// The palette starts a drag with `response.dnd_set_drag_payload(PaletteDragPayload(item_id))`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteDragPayload(
    /// [`alp_core::PaletteItem::id`] of the dragged item.
    pub String,
);

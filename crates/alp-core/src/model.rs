//! The semantic model of one diagram and the commands that change it (spec §5.3, §5.5,
//! ADR-0004). Nothing here names a concrete diagram type.

use crate::doc::ElementId;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::HashMap;

/// Which family of element something is (`"node"`, `"edge"`, `"subgraph"`, …). Each diagram type
/// defines its own strings; shared code only compares them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ElementKind(pub String);

impl ElementKind {
    /// Convenience constructor.
    pub fn new(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// The name of an editable property (`"label"`, `"shape"`, `"line"`, …). The valid keys of a
/// diagram type are those of its [`crate::schema::InspectorSchema`] and palette items.
pub type PropKey = String;

/// A property value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PropValue {
    /// Remove / reset the property.
    None,
    /// Text, identifier or enum choice.
    Str(String),
    /// Switch.
    Bool(bool),
    /// Integer.
    Int(i64),
    /// Real number.
    Num(f64),
}

impl PropValue {
    /// The string if this is `Str`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            PropValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Which end of an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdgeEnd {
    /// The source end.
    From,
    /// The target end.
    To,
}

/// A semantic change requested by the canvas, the inspector or a quick fix. One enum serves
/// every diagram type (ADR-0004); a type rejects commands that make no sense for it.
///
/// Geometry never appears here: moves and resizes are `LayoutCommand`s on the sidecar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ModelCommand {
    /// Create an element. `id_hint` is a Mermaid id to use if free and valid; otherwise one is
    /// generated (spec §5.2). `parent` is a container, or `None` for top level. The new element
    /// goes at the end of its container unless the kind reads a position from `props` (a slot
    /// prop defined by the kind: insertion index, lane, section, time, bit; see
    /// `DiagramKind::slot_command`).
    AddElement {
        /// Element kind (`"node"`, `"subgraph"`).
        kind: ElementKind,
        /// Preferred Mermaid id.
        id_hint: Option<String>,
        /// Initial properties (`label`, `shape`, …).
        props: Vec<(PropKey, PropValue)>,
        /// Containing element.
        parent: Option<ElementId>,
    },
    /// Delete elements and everything attached to them (edges of deleted nodes). For containers,
    /// `keep_children` keeps their contents (moved up one level).
    RemoveElements {
        /// Elements to delete.
        ids: Vec<ElementId>,
        /// Keep a deleted container's children.
        keep_children: bool,
    },
    /// Set one property on several elements in one step.
    SetProperty {
        /// Targets.
        ids: Vec<ElementId>,
        /// Property.
        key: PropKey,
        /// New value (`PropValue::None` resets it).
        value: PropValue,
    },
    /// Create an edge.
    Connect {
        /// Source element.
        from: ElementId,
        /// Target element.
        to: ElementId,
        /// Initial properties (`line`, `end_marker`, `label`, …).
        props: Vec<(PropKey, PropValue)>,
    },
    /// Move one end of an edge to another element.
    Reconnect {
        /// The edge.
        edge: ElementId,
        /// Which end.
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
    /// Change a diagram-level property that lives in the body (`direction`, …). Frontmatter
    /// settings (`title`, `config.*`) are edited by the engine through the preamble helpers.
    SetDiagramProperty {
        /// Property.
        key: PropKey,
        /// Value.
        value: PropValue,
    },
    /// Move an element within its container's statement order: directly before the sibling
    /// `before`, or to the end of the container when `None` (lanes, Block reading order).
    /// `before` may also name a sibling of the same kind in another container, and the element
    /// moves there (a Kanban card to another column, a Timeline period to another section).
    /// [`ModelCommand::Reparent`] keeps its meaning: move to the end of the container.
    Reorder {
        /// The element to move.
        id: ElementId,
        /// The sibling it goes in front of; `None` means the end of the container.
        before: Option<ElementId>,
    },
    /// Several commands applied as one undo step.
    Batch(Vec<ModelCommand>),
}

/// Why a command was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelError {
    /// An id in the command does not exist.
    #[error("unknown element")]
    UnknownElement,
    /// The command makes no sense here, with a reason shown to the user as a tooltip.
    #[error("{0}")]
    Invalid(String),
    /// This diagram type does not support the command (yet).
    #[error("not supported by this diagram type")]
    Unsupported,
}

/// Read-only description of one element, enough for reconciliation, layout keys, selection and
/// the inspector. Owned so a model can build it on the fly.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementRef {
    /// Stable internal id.
    pub id: ElementId,
    /// Family of element.
    pub kind: ElementKind,
    /// Mermaid identifier, if the element has one.
    pub mermaid_id: Option<String>,
    /// Display label (empty if none).
    pub label: String,
    /// Containing element.
    pub parent: Option<ElementId>,
    /// For edges: source and target.
    pub ends: Option<(ElementId, ElementId)>,
    /// Key under which geometry is stored in the layout sidecar: the Mermaid id, or
    /// `from→to#k` for id-less edges (`k` = index among parallel edges) (ADR-0003).
    pub layout_key: String,
    /// Position among elements of the same kind, in source order.
    pub ordinal: u32,
    /// True for elements that contain others (subgraphs, groups).
    pub is_container: bool,
}

/// Maps elements to the statement they were parsed from, for "Reveal in Code" and selection
/// sync. Offsets are bytes into the text the model was parsed from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpanMap {
    /// Primary span per element.
    pub spans: HashMap<ElementId, Span>,
}

/// Formatting choices for the canonical serializer (spec §10.2).
#[derive(Debug, Clone, PartialEq)]
pub struct SerializeStyle {
    /// Spaces per nesting level.
    pub indent: usize,
    /// Use classic shape syntax (`id{text}`) when the shape has one, else `@{ shape: … }`.
    pub prefer_classic_shapes: bool,
}

impl Default for SerializeStyle {
    fn default() -> Self {
        Self {
            indent: 4,
            prefer_classic_shapes: true,
        }
    }
}

/// The semantic model of one diagram: always what the current code parses to.
pub trait DiagramModel: Send + Sync + Any {
    /// The diagram type this model belongs to.
    fn kind_id(&self) -> crate::kind::DiagramTypeId;

    /// Canonical Mermaid for the body (header and below; no preamble, no layout block).
    /// Deterministic: the same model always gives the same text.
    fn serialize(&self, style: &SerializeStyle) -> String;

    /// Apply a command to the model (the semantic half of verification: the engine compares the
    /// canonical text of `apply` on a clone with the canonical text of the re-parsed edited
    /// source). Must be atomic: on error the model is unchanged.
    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError>;

    /// Every element, in source order.
    fn elements(&self) -> Vec<ElementRef>;

    /// Current value of an element property (the inspector's read side). `None` if the property
    /// does not apply or is unset.
    fn property(&self, id: ElementId, key: &str) -> Option<PropValue>;

    /// Current value of a diagram-level property (`direction`, …).
    fn diagram_property(&self, key: &str) -> Option<PropValue>;

    /// Semantic diagnostics (for example `end` as a node id).
    fn validate(&self) -> Vec<Diagnostic>;

    /// Element → statement spans in the parsed text.
    fn source_spans(&self) -> &SpanMap;

    /// Reassign element ids. `choose` is called once per element in source order with the
    /// freshly parsed description and returns the id to use (reconciliation keeps old ids for
    /// matched elements). Edge endpoints, parents and the span map follow.
    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId);

    /// Deep copy.
    fn clone_box(&self) -> Box<dyn DiagramModel>;

    /// For downcasting inside the diagram type's own file.
    fn as_any(&self) -> &dyn Any;
}

impl Clone for Box<dyn DiagramModel> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

/// High bit marking temporary unconnected canvas connectors so their ids never collide with
/// parsed diagram element ids.
pub const DRAFT_EDGE_TAG: u64 = 1 << 62;

/// True when `id` belongs to a temporary unconnected canvas connector (`DraftEdge`).
pub fn is_draft_edge_id(id: ElementId) -> bool {
    (id.0 & DRAFT_EDGE_TAG) != 0
}

/// High bit marking foreign shapes (ADR-0028): shapes of another diagram kind stored in the
/// layout sidecar, never in the Mermaid text.
pub const FOREIGN_TAG: u64 = 1 << 61;

/// True when `id` belongs to a foreign shape.
pub fn is_foreign_id(id: ElementId) -> bool {
    (id.0 & FOREIGN_TAG) != 0 && (id.0 & DRAFT_EDGE_TAG) == 0
}

/// The element id of the foreign shape stored under the key `fx<n>`.
pub fn foreign_id(n: u64) -> ElementId {
    ElementId(FOREIGN_TAG | n)
}

/// A freehand / partially attached connector on the canvas waiting for both ends to snap onto
/// shapes before becoming valid Mermaid (CR-002).
#[derive(Debug, Clone, PartialEq)]
pub struct DraftEdge {
    /// Synthetic id (`id.0 & DRAFT_EDGE_TAG != 0`).
    pub id: ElementId,
    /// Attached source shape, if snapped.
    pub from: Option<ElementId>,
    /// Attached target shape, if snapped.
    pub to: Option<ElementId>,
    /// Polyline vertices in world coordinates (`len >= 2`), including endpoints and any bends.
    pub points: Vec<kurbo::Point>,
    /// Palette item id (e.g. `"arrow"`, `"thick"`, `"dotted"`).
    pub style_item: String,
    /// Human-readable style name for Problems diagnostics and tooltips.
    pub label: String,
    /// Edge style properties from the palette item (`line`, `arrow`, etc.).
    pub props: Vec<(PropKey, PropValue)>,
}

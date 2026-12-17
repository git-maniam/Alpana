//! Geometry: where elements are on the canvas. Mermaid has no positions, so geometry lives in a
//! sidecar keyed by layout key and is rebuilt from the model (spec §5.7, §10.4, ADR-0003).

use crate::doc::ElementId;
use alp_render::text::TextMeasurer;
use indexmap::{IndexMap, IndexSet};
use kurbo::{Point, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Resolved geometry for the elements of one model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Geometry {
    /// Bounding rectangle per element (nodes, containers). Edges have no entry here, except in a
    /// kind with derived geometry whose edges can be dragged by their body (a sequence message's
    /// row, a Gantt bar): such an edge's rectangle is what the canvas moves and returns in
    /// `SetRects` (see [`ElementBehaviour`]).
    pub rects: HashMap<ElementId, Rect>,
    /// Polyline per edge in canvas points, source to target, including both endpoints on the
    /// shape outlines.
    pub routes: HashMap<ElementId, Vec<Point>>,
    /// Centre of each edge label, if it has a label.
    pub label_pos: HashMap<ElementId, Point>,
    /// Extra rectangles of an element that is drawn in several pieces (a Packet field wrapped
    /// over rows: one rectangle per row). `rects` keeps the element's bounding rectangle for
    /// selection and resizing; hit testing also accepts a point inside any part, so a click on
    /// a row other than the last still finds the element. Empty for every other element.
    pub parts: HashMap<ElementId, Vec<Rect>>,
    /// Content that belongs to no element rectangle (Event Modeling lane headers). Included in
    /// [`Geometry::bounds`] so fit-to-view and export do not cut it off.
    pub extent: Option<Rect>,
}

impl Geometry {
    /// The union of all rectangles and of [`Geometry::extent`].
    pub fn bounds(&self) -> Option<Rect> {
        self.rects
            .values()
            .copied()
            .chain(self.extent)
            .reduce(|a, b| a.union(b))
    }

    /// True when `p` is inside the element's rectangle or, when it has parts, inside any part.
    pub fn contains(&self, id: ElementId, p: Point) -> bool {
        match self.parts.get(&id) {
            Some(parts) if !parts.is_empty() => parts.iter().any(|r| r.abs().contains(p)),
            _ => self.rects.get(&id).is_some_and(|r| r.abs().contains(p)),
        }
    }
}

/// Along which axes a drag moves an element on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DragAxis {
    /// Any direction (nodes and containers).
    #[default]
    Free,
    /// Left and right only (sequence participants, Gantt bars).
    Horizontal,
    /// Up and down only (sequence messages, Kanban cards in a column).
    Vertical,
    /// Not draggable by its body (edges of a free graph).
    Locked,
}

impl DragAxis {
    /// True when the x coordinate may change.
    pub fn allows_x(self) -> bool {
        matches!(self, DragAxis::Free | DragAxis::Horizontal)
    }

    /// True when the y coordinate may change.
    pub fn allows_y(self) -> bool {
        matches!(self, DragAxis::Free | DragAxis::Vertical)
    }
}

/// The sides of an element a resize handle may move. A corner handle needs both of its sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ResizeEdges(u8);

impl ResizeEdges {
    /// No side: the element cannot be resized.
    pub const NONE: Self = Self(0);
    /// Top side.
    pub const N: Self = Self(1);
    /// Right side.
    pub const E: Self = Self(2);
    /// Bottom side.
    pub const S: Self = Self(4);
    /// Left side.
    pub const W: Self = Self(8);
    /// Every side.
    pub const ALL: Self = Self(15);

    /// True when every side of `other` is in `self`.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// True when no side is allowed.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl std::ops::BitOr for ResizeEdges {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// How the canvas lets the user drag and resize one element (spec §5.4). The default of a node
/// or container is free movement and all eight handles; of an edge, locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementBehaviour {
    /// Which way a drag by the body moves it.
    pub drag: DragAxis,
    /// Which sides have resize handles.
    pub resize: ResizeEdges,
}

impl ElementBehaviour {
    /// Nodes and containers: free movement, all handles.
    pub const NODE: Self = Self {
        drag: DragAxis::Free,
        resize: ResizeEdges::ALL,
    };
    /// Edges: no body drag, no handles.
    pub const EDGE: Self = Self {
        drag: DragAxis::Locked,
        resize: ResizeEdges::NONE,
    };
}

impl Default for ElementBehaviour {
    fn default() -> Self {
        Self::NODE
    }
}

/// Saved geometry, in the form stored in the layout block. Keys are layout keys.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutSidecar {
    /// Position and size of elements.
    pub positions: IndexMap<String, Rect>,
    /// Manual edge waypoints (empty: use the automatic route).
    pub waypoints: IndexMap<String, Vec<Point>>,
    /// Collapsed containers (UI state).
    pub collapsed: IndexSet<String>,
    /// Locked elements.
    pub locked: IndexSet<String>,
    /// Z-order, back to front.
    pub z: Vec<String>,
    /// Last camera: origin and zoom.
    pub camera: Option<(Point, f64)>,
    /// Document preset (a vendor look such as `aws`), if the diagram type has presets.
    pub preset: Option<String>,
    /// Canvas-only presentation by layout key (spec `docs/ENTERPRISE_HLD_SPEC.md` §5).
    pub style: StyleMap,
    /// Shapes of another diagram kind placed on this diagram, by key `fx1`, `fx2`, ... (ADR-0028).
    #[serde(default)]
    pub foreign: IndexMap<String, ForeignShape>,
    /// Connectors that have a foreign shape at one end, by key `fl1`, ... (ADR-0028).
    #[serde(default)]
    pub foreign_links: IndexMap<String, ForeignLink>,
    /// OpenTofu settings and properties (CR-010, ADR-0029).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tofu: Option<crate::tofu::TofuSidecar>,
}

/// A shape of another diagram kind placed on a diagram that is not that kind (ADR-0028). It lives
/// only in the layout block, so the Mermaid text stays valid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForeignShape {
    /// Id of the diagram kind the shape comes from (`sequence`).
    pub kind: String,
    /// Palette item id inside that kind (`actor`).
    pub item: String,
    /// Display name of the shape (`Actor`).
    pub name: String,
    /// Text drawn on the shape.
    pub label: String,
    /// Where it sits.
    pub rect: Rect,
}

/// A connector between two shapes, at least one of them foreign (ADR-0028). Ends are model
/// element keys (layout keys) or foreign keys (`fx1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForeignLink {
    /// Source key.
    pub from: String,
    /// Target key.
    pub to: String,
    /// Optional text on the connector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Line type: `solid` (also the default), `thick`, `dotted` or `invisible`.
    #[serde(default = "default_line", skip_serializing_if = "is_default_line")]
    pub line: String,
    /// Marker at the `from` end: `none` (default), `arrow`, `circle` or `cross`.
    #[serde(default = "default_marker", skip_serializing_if = "is_default_marker")]
    pub start: String,
    /// Marker at the `to` end, same values as `start`.
    #[serde(default = "default_marker", skip_serializing_if = "is_default_marker")]
    pub end: String,
}

fn default_line() -> String {
    "solid".to_owned()
}
fn default_marker() -> String {
    "none".to_owned()
}
fn is_default_line(s: &String) -> bool {
    s == "solid"
}
fn is_default_marker(s: &String) -> bool {
    s == "none"
}

impl ForeignLink {
    /// A plain connector without markers.
    pub fn new(from: impl Into<String>, to: impl Into<String>, label: Option<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            label,
            line: default_line(),
            start: default_marker(),
            end: default_marker(),
        }
    }

    /// Replace a value that is not one of the known words by its default (untrusted input).
    #[must_use]
    pub fn validated(mut self) -> Self {
        if !["solid", "thick", "dotted", "invisible"].contains(&self.line.as_str()) {
            self.line = default_line();
        }
        for m in [&mut self.start, &mut self.end] {
            if !["none", "arrow", "circle", "cross"].contains(&m.as_str()) {
                *m = default_marker();
            }
        }
        self
    }

    /// Take the style from the properties of an armed edge item (`line`, `start_marker`,
    /// `end_marker`). Missing or unknown values keep the defaults.
    #[must_use]
    pub fn with_style_props<'a>(
        mut self,
        props: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        for (k, v) in props {
            match k {
                "line" => self.line = v.to_owned(),
                "start_marker" => self.start = v.to_owned(),
                "end_marker" => self.end = v.to_owned(),
                _ => {}
            }
        }
        self.validated()
    }
}

/// Canvas-only presentation: layout key → property → value. The diagram type reads what it knows;
/// the engine only stores it (in the layout block, never in the Mermaid text).
pub type StyleMap = IndexMap<String, IndexMap<String, String>>;

/// A style map with nothing in it, for scenes built without a document.
pub fn no_styles() -> &'static StyleMap {
    static EMPTY: std::sync::LazyLock<StyleMap> = std::sync::LazyLock::new(StyleMap::default);
    &EMPTY
}

impl LayoutSidecar {
    /// Translate every stored rect by `delta`.
    pub fn translate_all(&mut self, delta: Vec2) {
        for r in self.positions.values_mut() {
            *r = *r + delta;
        }
    }
}

/// What the layout algorithm may do.
pub struct LayoutOptions<'a> {
    /// Text measurement for node sizes.
    pub measurer: TextMeasurerRef<'a>,
    /// Gap between nodes in the same rank (Mermaid `nodeSpacing`, default 50).
    pub node_spacing: f64,
    /// Gap between ranks (Mermaid `rankSpacing`, default 50).
    pub rank_spacing: f64,
    /// Elements that already have a position and must not move (incremental layout).
    pub fixed: &'a Geometry,
    /// Elements to place. Empty means "all elements" (full auto-layout; `fixed` is ignored).
    pub place: &'a [ElementId],
}

/// Text measurement handle used by layout and scene building.
pub type TextMeasurerRef<'a> = &'a dyn TextMeasurer;

/// Everything a diagram type needs to turn model + geometry into a scene.
pub struct SceneContext<'a> {
    /// Canvas-only styles of the document, by layout key ([`no_styles`] when there are none).
    pub styles: &'a StyleMap,
    /// Level of detail for the current zoom.
    pub lod: alp_render::Lod,
    /// Draw only these elements (culling); `None` draws everything.
    pub visible: Option<&'a HashSet<ElementId>>,
    /// Rectangles that override the geometry while a drag or resize is in progress.
    pub preview: &'a HashMap<ElementId, Rect>,
    /// Text measurement (must match the layout's).
    pub measurer: TextMeasurerRef<'a>,
    /// Effective configuration: theme, look and the type's own keys.
    pub config: &'a alp_mermaid_common::config::EffectiveConfig,
}

impl SceneContext<'_> {
    /// Mermaid theme colours for this diagram: the effective `theme` and `look`, with the
    /// diagram's `themeVariables` applied (`base` derives its palette from them).
    pub fn theme(&self) -> alp_render::mermaid_theme::Theme {
        let cfg = self.config;
        alp_render::mermaid_theme::theme_with(cfg.theme(), cfg.look(), &|k: &str| {
            let v = cfg.get(&["themeVariables", k])?;
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_f64().map(|n| n.to_string()))
        })
    }

    /// Applies the `handDrawn` look (seeded by `handDrawnSeed`) to a finished `scene`; any other
    /// look leaves it as it is. Call it once on the output of `build_scene`.
    pub fn apply_look(&self, scene: &mut alp_render::Scene) {
        if self.config.look() == "handDrawn" {
            alp_render::rough::roughen(scene, self.config.hand_drawn_seed().unwrap_or(1));
        }
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    #[test]
    fn bounds_include_the_extent_and_contains_honours_parts() {
        let mut g = Geometry::default();
        assert_eq!(g.bounds(), None);
        let id = ElementId(1);
        g.rects.insert(id, Rect::new(0.0, 100.0, 10.0, 110.0));
        assert_eq!(g.bounds(), Some(Rect::new(0.0, 100.0, 10.0, 110.0)));
        g.extent = Some(Rect::new(-50.0, 0.0, 10.0, 200.0));
        assert_eq!(g.bounds(), Some(Rect::new(-50.0, 0.0, 10.0, 200.0)));
        g.extent = None;
        assert!(g.contains(id, Point::new(5.0, 105.0)));
        assert!(!g.contains(id, Point::new(5.0, 5.0)));
        g.parts.insert(
            id,
            vec![
                Rect::new(0.0, 0.0, 10.0, 10.0),
                Rect::new(0.0, 100.0, 10.0, 110.0),
            ],
        );
        assert!(g.contains(id, Point::new(5.0, 5.0)));
        assert!(!g.contains(id, Point::new(5.0, 50.0)));
    }
}

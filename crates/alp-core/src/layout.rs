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
    /// Bounding rectangle per element (nodes, containers). Edges have no entry here.
    pub rects: HashMap<ElementId, Rect>,
    /// Polyline per edge in canvas points, source to target, including both endpoints on the
    /// shape outlines.
    pub routes: HashMap<ElementId, Vec<Point>>,
    /// Centre of each edge label, if it has a label.
    pub label_pos: HashMap<ElementId, Point>,
}

impl Geometry {
    /// The union of all rectangles.
    pub fn bounds(&self) -> Option<Rect> {
        self.rects.values().copied().reduce(|a, b| a.union(b))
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

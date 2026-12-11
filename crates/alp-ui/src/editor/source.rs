//! [`EngineSource`]: a [`CanvasSource`] over a [`DocumentEngine`].
//!
//! The canvas wants cheap, cached data. [`SourceCache`] holds the canvas elements, the palette and
//! the effective config of the document, and rebuilds them only when the engine's revision (or the
//! diagram kind) changed. [`SourceCache::source`] refreshes the cache and hands out the adapter.

use alp_canvas::{CanvasElement, CanvasSource, ElementClass};
use alp_core::layout::ElementBehaviour;
use alp_core::{
    DiagramKind, ElementId, FieldType, InspectorSchema, Palette, PaletteAction, SceneContext,
};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_render::text::TextMeasurer;
use alp_render::{Lod, Scene};
use alp_sync::DocumentEngine;
use kurbo::{Point, Rect};
use std::collections::{HashMap, HashSet};

/// Data derived from the engine, valid for one revision.
pub struct SourceCache {
    revision: Option<u64>,
    kind_id: Option<&'static str>,
    elements: Vec<CanvasElement>,
    palette: Palette,
    schema: InspectorSchema,
    shapes: Vec<(String, String)>,
    config: Option<EffectiveConfig>,
}

impl Default for SourceCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceCache {
    /// An empty cache; the first [`SourceCache::source`] fills it.
    pub fn new() -> Self {
        Self {
            revision: None,
            kind_id: None,
            elements: Vec::new(),
            palette: Palette::default(),
            schema: InspectorSchema::default(),
            shapes: Vec::new(),
            config: None,
        }
    }

    /// The cached palette of the document's kind.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The cached inspector schema of the document's kind.
    pub fn schema(&self) -> &InspectorSchema {
        &self.schema
    }

    /// The shapes of the kind as `(value, label)`, for the inspector's shape picker.
    pub fn shapes(&self) -> &[(String, String)] {
        &self.shapes
    }

    /// Bring the cache up to date with `engine` and return the adapter.
    pub fn source<'a>(
        &'a mut self,
        engine: &'a DocumentEngine,
        measurer: &'a dyn TextMeasurer,
    ) -> EngineSource<'a> {
        self.refresh(engine);
        EngineSource {
            engine,
            cache: self,
            measurer,
        }
    }

    /// Bring the cache up to date with `engine` without creating a source.
    pub fn refresh(&mut self, engine: &DocumentEngine) {
        let kind = engine.kind();
        let kind_id = kind.map(|k| k.id().as_str());
        if self.kind_id != kind_id || self.revision.is_none() {
            self.palette = kind.map(|k| k.palette()).unwrap_or_default();
            self.schema = kind.map(|k| k.inspector_schema()).unwrap_or_default();
            self.shapes = kind.map(shape_catalogue).unwrap_or_default();
            self.kind_id = kind_id;
            self.revision = None;
        }
        if self.revision == Some(engine.revision()) {
            return;
        }
        self.revision = Some(engine.revision());
        self.config = kind.map(|k| effective_config(engine.body(), k.defaults()));
        self.elements = canvas_elements(engine);
    }
}

/// The effective config of a body, built the way the analysis pipeline builds it.
pub fn effective_config(body: &str, defaults: alp_mermaid_common::KindDefaults) -> EffectiveConfig {
    let pre = parse_preamble(body);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &serde_json::Value::Null,
        },
        &defaults,
    )
}

fn bounding(route: &[Point]) -> Option<Rect> {
    let first = route.first()?;
    let mut r = Rect::from_points(*first, *first);
    for p in &route[1..] {
        r = r.union_pt(*p);
    }
    Some(r)
}

/// Containers first, then edges, then nodes: later elements are drawn above and hit first.
///
/// An edge's rectangle is its row in `Geometry::rects` when the kind gives one (a draggable
/// message or bar), else the bounding box of its route. Only a kind with derived geometry is
/// asked for [`DiagramKind::element_behaviour`]; every other kind keeps the free-graph defaults.
fn canvas_elements(engine: &DocumentEngine) -> Vec<CanvasElement> {
    let geo = engine.geometry();
    let custom = engine
        .kind()
        .filter(|k| k.derived_geometry())
        .zip(engine.model());
    let mut containers = Vec::new();
    let mut edges = Vec::new();
    let mut nodes = Vec::new();
    for e in engine.elements() {
        let locked = engine.sidecar().locked.contains(&e.layout_key);
        let (class, rect) = if e.is_container {
            (ElementClass::Container, geo.rects.get(&e.id).copied())
        } else if e.ends.is_some() {
            (
                ElementClass::Edge,
                geo.rects
                    .get(&e.id)
                    .copied()
                    .or_else(|| geo.routes.get(&e.id).and_then(|r| bounding(r))),
            )
        } else {
            (ElementClass::Node, geo.rects.get(&e.id).copied())
        };
        let Some(rect) = rect else { continue };
        let behaviour = match custom {
            Some((kind, model)) => kind.element_behaviour(&**model, e.id),
            None if class == ElementClass::Edge => ElementBehaviour::EDGE,
            None => ElementBehaviour::NODE,
        };
        let el = CanvasElement {
            id: e.id,
            rect,
            kind: class,
            locked,
            parent: e.parent,
            label: e.label.clone(),
            ends: e.ends,
            behaviour,
        };
        match class {
            ElementClass::Container => containers.push(el),
            ElementClass::Edge => edges.push(el),
            ElementClass::Node => nodes.push(el),
        }
    }
    containers.extend(edges);
    containers.extend(nodes);
    containers
}

/// A [`CanvasSource`] reading a [`DocumentEngine`]. Built by [`SourceCache::source`].
pub struct EngineSource<'a> {
    engine: &'a DocumentEngine,
    cache: &'a SourceCache,
    measurer: &'a dyn TextMeasurer,
}

impl CanvasSource for EngineSource<'_> {
    fn revision(&self) -> u64 {
        self.engine.revision()
    }

    fn elements(&self) -> &[CanvasElement] {
        &self.cache.elements
    }

    fn route(&self, edge: ElementId) -> Option<&[Point]> {
        self.engine
            .geometry()
            .routes
            .get(&edge)
            .map(Vec::as_slice)
            .filter(|r| r.len() >= 2)
    }

    fn scene(&self, ids: &[ElementId], preview: &HashMap<ElementId, Rect>, lod: Lod) -> Scene {
        let (Some(model), Some(kind), Some(config)) =
            (self.engine.model(), self.engine.kind(), &self.cache.config)
        else {
            return Scene::new();
        };
        let visible: HashSet<ElementId> = ids.iter().copied().collect();
        let cx = SceneContext {
            lod,
            visible: Some(&visible),
            preview,
            measurer: self.measurer,
            config,
        };
        kind.build_scene(&**model, self.engine.geometry(), &cx)
    }

    fn palette(&self) -> &Palette {
        &self.cache.palette
    }

    fn editable(&self) -> bool {
        !self.engine.has_errors() && self.engine.model().is_some()
    }

    fn measurer(&self) -> &dyn TextMeasurer {
        self.measurer
    }

    fn bounds(&self) -> Option<Rect> {
        self.engine.geometry().bounds()
    }

    fn drop_indicator(&self, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
        self.engine.slot_indicator(moving, at)
    }
}

/// The shapes of a kind as `(value, label)`: the palette items that create the kind of element
/// whose inspector section has a shape picker.
fn shape_catalogue(kind: &dyn DiagramKind) -> Vec<(String, String)> {
    let kinds: Vec<_> = kind
        .inspector_schema()
        .sections
        .into_iter()
        .filter(|s| s.fields.iter().any(|f| f.ty == FieldType::ShapePicker))
        .flat_map(|s| s.applies_to)
        .collect();
    kind.palette()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .filter_map(|i| match i.action {
            PaletteAction::AddElement { kind, .. }
                if kinds.contains(&kind) && !i.icon_shape.is_empty() =>
            {
                Some((i.icon_shape, i.name))
            }
            _ => None,
        })
        .collect()
}

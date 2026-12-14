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

use crate::palette::OtherPalette;
use kurbo::{Point, Rect};
use std::collections::{HashMap, HashSet};

/// Data derived from the engine, valid for one revision.
pub struct SourceCache {
    revision: Option<u64>,
    kind_id: Option<&'static str>,
    elements: Vec<CanvasElement>,
    /// The kind's whole palette; `palette` is it without the parents out of scope.
    full_palette: Palette,
    palette: Palette,
    schema: InspectorSchema,
    shapes: Vec<(String, String)>,
    others: Vec<OtherPalette>,
    config: Option<EffectiveConfig>,
    /// Whether the app is in the dark appearance: the Mermaid theme `dark` is the site default.
    dark: bool,
    /// Bumped when the appearance changes, so the canvas repaints its cached scenes.
    epoch: u64,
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
            full_palette: Palette::default(),
            palette: Palette::default(),
            schema: InspectorSchema::default(),
            shapes: Vec::new(),
            others: Vec::new(),
            config: None,
            dark: false,
            epoch: 0,
        }
    }

    /// Discard cached data and bump the epoch so views treating `revision` as a change key rebuild.
    pub fn invalidate(&mut self) {
        self.revision = None;
        self.kind_id = None;
        self.elements.clear();
        self.config = None;
        self.palette = Palette::default();
        self.full_palette = Palette::default();
        self.schema = InspectorSchema::default();
        self.shapes.clear();
        self.others.clear();
        self.epoch = self.epoch.wrapping_add(1);
    }

    /// Set the appearance. The Mermaid theme of a document without its own `theme` follows it.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.epoch += 1;
            self.revision = None;
        }
    }

    /// The cached palette of the document's kind.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The palettes of every other diagram type, for "Other Shapes" (ADR-0013).
    pub fn others(&self) -> &[OtherPalette] {
        &self.others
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
        // A blank document still shows the starter kind's palette, so the user can start afresh.
        let kind = engine
            .kind()
            .or_else(|| is_blank(engine).then(starter_kind).flatten());
        let kind_id = kind.map(|k| k.id().as_str());
        if self.kind_id != kind_id || self.revision.is_none() {
            self.full_palette = kind.map(|k| k.palette()).unwrap_or_default();
            self.schema = kind.map(|k| k.inspector_schema()).unwrap_or_default();
            self.shapes = kind.map(shape_catalogue).unwrap_or_default();
            self.others = other_palettes(kind_id);
            self.kind_id = kind_id;
            self.revision = None;
        }
        if self.revision == Some(engine.revision()) {
            return;
        }
        self.revision = Some(engine.revision());
        self.config = kind.map(|k| effective_config(engine.body(), k.defaults(), self.dark));
        self.elements = canvas_elements(engine);
        // A nested palette ("AWS › Analytics") shows only the parent the document works in.
        let scope = kind
            .zip(engine.model())
            .and_then(|(k, m)| k.palette_scope(&**m, engine.preset()));
        self.palette = scope_palette(&self.full_palette, scope.as_deref());
    }
}

/// `full` without the sections whose parent ("AWS" of "AWS › Analytics") is not `scope`.
/// Sections without a parent always stay; no scope keeps everything.
fn scope_palette(full: &Palette, scope: Option<&str>) -> Palette {
    let Some(scope) = scope else {
        return full.clone();
    };
    let sections = full
        .sections
        .iter()
        .filter(|s| {
            s.title
                .split_once(alp_core::PARENT_SEP)
                .is_none_or(|(parent, _)| parent == scope)
        })
        .cloned()
        .collect();
    Palette { sections }
}

/// What a blank document becomes when the first shape is added.
pub(crate) const STARTER_SOURCE: &str = "flowchart TD\n";

/// Whether the document has no content at all (for example after the user cleared the code).
pub(crate) fn is_blank(engine: &DocumentEngine) -> bool {
    engine.kind().is_none() && engine.body().trim().is_empty()
}

/// The kind a blank document turns into: a flowchart.
pub(crate) fn starter_kind() -> Option<&'static dyn alp_core::DiagramKind> {
    use alp_sync::document::{KindResolver, RegistryResolver};
    let id = RegistryResolver.analyze(STARTER_SOURCE).kind?;
    RegistryResolver.kind(id)
}

/// The effective config of a body, built the way the analysis pipeline builds it.
pub fn effective_config(
    body: &str,
    defaults: alp_mermaid_common::KindDefaults,
    dark: bool,
) -> EffectiveConfig {
    let pre = parse_preamble(body);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    // The appearance picks the site theme, so a document's own `theme` still wins.
    let site = if dark {
        serde_json::json!({ "theme": "dark" })
    } else {
        serde_json::Value::Null
    };
    EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &site,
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
    pub(super) engine: &'a DocumentEngine,
    pub(super) cache: &'a SourceCache,
    pub(super) measurer: &'a dyn TextMeasurer,
}

impl CanvasSource for EngineSource<'_> {
    fn adaptive_labels(&self) -> bool {
        self.cache.kind_id == Some("architecture")
    }

    fn revision(&self) -> u64 {
        self.engine.revision().wrapping_add(self.cache.epoch << 40)
    }

    fn elements(&self) -> &[CanvasElement] {
        &self.cache.elements
    }

    fn draft_edges(&self) -> &[alp_core::DraftEdge] {
        self.engine.draft_edges()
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
            styles: self.engine.styles(),
            lod,
            visible: Some(&visible),
            preview,
            measurer: self.measurer,
            config,
        };
        let mut scene = kind.build_scene(&**model, self.engine.geometry(), &cx);
        cx.apply_look(&mut scene);
        scene
    }

    fn palette(&self) -> &Palette {
        &self.cache.palette
    }

    fn editable(&self) -> bool {
        is_blank(self.engine) || (!self.engine.has_errors() && self.engine.model().is_some())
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

    fn parts(&self, id: ElementId) -> &[Rect] {
        self.engine
            .geometry()
            .parts
            .get(&id)
            .map_or(&[][..], Vec::as_slice)
    }

    fn slot_button(&self, at: Point) -> Option<&'static str> {
        let (model, kind) = (self.engine.model()?, self.engine.kind()?);
        kind.slot_button(&**model, self.engine.geometry(), at)
    }
}

/// The palettes of every kind that can be switched to except `current`, ordered by gallery
/// category (registry order inside a category).
fn other_palettes(current: Option<&str>) -> Vec<OtherPalette> {
    let mut kinds: Vec<&'static dyn DiagramKind> = alp_sync::convert::switchable_kinds()
        .iter()
        .copied()
        .filter(|k| Some(k.id().as_str()) != current)
        .collect();
    kinds.sort_by_key(|k| {
        alp_core::GalleryCategory::ALL
            .iter()
            .position(|c| *c == k.category())
    });
    kinds
        .into_iter()
        .map(|k| OtherPalette {
            key: k.id().as_str().to_owned(),
            title: k.display_name().to_owned(),
            group: k.category().label().to_owned(),
            palette: k.palette(),
        })
        .collect()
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

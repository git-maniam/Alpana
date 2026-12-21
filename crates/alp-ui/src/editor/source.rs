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
    /// Routes of the connectors that touch a foreign shape (ADR-0028), by connector id.
    foreign_routes: HashMap<ElementId, Vec<Point>>,
    /// The kind's whole palette; `palette` is it without the parents out of scope.
    full_palette: Palette,
    palette: Palette,
    schema: InspectorSchema,
    shapes: Vec<(String, String)>,
    others: Vec<OtherPalette>,
    pub(super) config: Option<EffectiveConfig>,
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
            foreign_routes: HashMap::new(),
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
        self.foreign_routes.clear();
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
        self.foreign_routes.clear();
        append_foreign(engine, &mut self.elements, &mut self.foreign_routes);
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

/// Width and height of a new foreign shape (ADR-0028).
pub(crate) const FOREIGN_SIZE: (f64, f64) = (80.0, 60.0);

/// Where the straight line from the centre of `a` to the centre of `b` leaves `a`.
fn leave(a: Rect, b: Rect) -> Point {
    let (ca, cb) = (a.center(), b.center());
    let (dx, dy) = (cb.x - ca.x, cb.y - ca.y);
    if dx == 0.0 && dy == 0.0 {
        return ca;
    }
    let tx = if dx == 0.0 {
        f64::INFINITY
    } else {
        (a.width() / 2.0) / dx.abs()
    };
    let ty = if dy == 0.0 {
        f64::INFINITY
    } else {
        (a.height() / 2.0) / dy.abs()
    };
    let t = tx.min(ty).min(1.0);
    Point::new(ca.x + dx * t, ca.y + dy * t)
}

/// The straight route between two rectangles, edge to edge.
fn link_route(a: Rect, b: Rect) -> Vec<Point> {
    vec![leave(a, b), leave(b, a)]
}

/// The rectangle of a shape at one end of a foreign connector: a foreign shape or a model element.
fn end_rect(
    engine: &DocumentEngine,
    id: ElementId,
    preview: &HashMap<ElementId, Rect>,
) -> Option<Rect> {
    preview
        .get(&id)
        .copied()
        .or_else(|| engine.foreign_shape(id).map(|f| f.rect))
        .or_else(|| engine.geometry().rects.get(&id).copied())
}

/// Adds a node per foreign shape and an edge per foreign connector to the canvas elements.
fn append_foreign(
    engine: &DocumentEngine,
    elements: &mut Vec<CanvasElement>,
    routes: &mut HashMap<ElementId, Vec<Point>>,
) {
    let none = HashMap::new();
    for (id, f) in engine.foreign() {
        elements.push(CanvasElement {
            id,
            rect: f.rect,
            kind: ElementClass::Node,
            locked: false,
            parent: None,
            label: f.label.clone(),
            ends: None,
            behaviour: ElementBehaviour::NODE,
        });
    }
    for (id, from, to, label) in engine.foreign_links() {
        let (Some(a), Some(b)) = (end_rect(engine, from, &none), end_rect(engine, to, &none))
        else {
            continue;
        };
        let route = link_route(a, b);
        let Some(rect) = bounding(&route) else {
            continue;
        };
        routes.insert(id, route);
        elements.push(CanvasElement {
            id,
            rect,
            kind: ElementClass::Edge,
            locked: false,
            parent: None,
            label: label.unwrap_or_default().to_owned(),
            ends: Some((from, to)),
            behaviour: ElementBehaviour::EDGE,
        });
    }
}

/// Draws the foreign shapes and connectors listed in `visible` into `scene`: the kind's own icon
/// fitted above the label, inside a thin dashed outline. Strokes only, in the Mermaid theme's
/// colours.
fn foreign_scene(
    engine: &DocumentEngine,
    theme: &alp_render::mermaid_theme::Theme,
    visible: &HashSet<ElementId>,
    preview: &HashMap<ElementId, Rect>,
    scene: &mut Scene,
) {
    use alp_render::{Prim, Stroke};
    use kurbo::Shape;
    for (id, f) in engine.foreign() {
        if !visible.contains(&id) {
            continue;
        }
        let r = preview.get(&id).copied().unwrap_or(f.rect);
        let outline = kurbo::RoundedRect::from_rect(r, 6.0).to_path(0.1);
        scene.push(Prim::Path {
            path: outline,
            fill: Some(theme.node_fill),
            stroke: Some(Stroke {
                color: theme.node_stroke,
                width: 1.0,
                dash: Some((4.0, 3.0)),
            }),
        });
        let text = if f.label.is_empty() {
            &f.name
        } else {
            &f.label
        };
        let label_h = 16.0_f64.min(r.height() / 3.0);
        let icon_box = Rect::new(r.x0 + 6.0, r.y0 + 4.0, r.x1 - 6.0, r.y1 - label_h - 2.0);
        if let Some(icon) = crate::editor::source::icon_of(&f.kind, &f.item) {
            // Scene::fitted only fits path outlines. Keep vendor artwork as a native icon.
            if let [Prim::Icon { code, .. }] = icon.prims.as_slice() {
                let side = icon_box.width().min(icon_box.height());
                if side > 0.0 {
                    scene.push(Prim::Icon {
                        code: code.clone(),
                        rect: Rect::from_center_size(icon_box.center(), (side, side)),
                        dark: theme.dark_mode,
                        tint: theme.text,
                        plate: theme.text,
                    });
                }
            } else {
                let fitted = icon.fitted(icon_box, theme.node_stroke, 1.5);
                scene.prims.extend(fitted.prims);
            }
        }
        scene.push(Prim::Text {
            center: Point::new(r.center().x, r.y1 - label_h / 2.0 - 2.0),
            text: text.clone(),
            size: 12.0,
            color: theme.text,
            bold: false,
        });
    }
    for (id, from, to, _) in engine.foreign_links() {
        if !visible.contains(&id) {
            continue;
        }
        let (Some(a), Some(b)) = (
            end_rect(engine, from, preview),
            end_rect(engine, to, preview),
        ) else {
            continue;
        };
        let style = engine.foreign_link(id);
        let line = style.map_or("solid", |l| l.line.as_str());
        if line == "invisible" {
            continue;
        }
        let marker = |m: Option<&str>| match m {
            Some("arrow") => alp_render::edge::Marker::Arrow,
            Some("circle") => alp_render::edge::Marker::Circle,
            Some("cross") => alp_render::edge::Marker::Cross,
            _ => alp_render::edge::Marker::None,
        };
        let width = if line == "thick" {
            theme.edge_width * 1.75
        } else {
            theme.edge_width
        };
        let dash = (line == "dotted").then_some((3.0, 4.0));
        for p in alp_render::edge::edge_prims(
            &link_route(a, b),
            Stroke {
                color: theme.line,
                width,
                dash,
            },
            marker(style.map(|l| l.start.as_str())),
            marker(style.map(|l| l.end.as_str())),
            0.0,
            theme.node_fill,
        ) {
            scene.push(p);
        }
    }
}

/// The stroke drawing of palette item `item` of the kind `kind`, if the kind draws one.
pub(crate) fn icon_of(kind: &str, item: &str) -> Option<Scene> {
    let k = alp_sync::convert::kind_named(kind)?;
    let shape = k
        .palette()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| i.id == item)?
        .icon_shape;
    k.icon_scene(&shape)
}

/// A [`CanvasSource`] reading a [`DocumentEngine`]. Built by [`SourceCache::source`].
pub struct EngineSource<'a> {
    pub(super) engine: &'a DocumentEngine,
    pub(super) cache: &'a SourceCache,
    pub(super) measurer: &'a dyn TextMeasurer,
}

impl CanvasSource for EngineSource<'_> {
    fn can_surround(&self) -> bool {
        self.engine
            .kind()
            .is_some_and(|k| k.surround_item().is_some())
    }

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
            .or_else(|| self.cache.foreign_routes.get(&edge))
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
        if self.engine.has_foreign() {
            foreign_scene(self.engine, &cx.theme(), &visible, preview, &mut scene);
        }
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
        self.engine
            .foreign()
            .into_iter()
            .map(|(_, f)| f.rect)
            .chain(self.engine.geometry().bounds())
            .reduce(|a, b| a.union(b))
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

    fn member_rows(&self, id: ElementId) -> Vec<(Rect, u32)> {
        match (self.engine.model(), self.engine.kind()) {
            (Some(model), Some(kind)) => {
                kind.member_rows(&**model, self.engine.geometry(), id, self.measurer)
            }
            _ => Vec::new(),
        }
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
            palette: without_branch(k),
        })
        .collect()
}

/// The palette of `kind` for the "Other Shapes" list. A Hierarchy kind's Branch connector (CR-008)
/// only joins existing nodes, so it is not offered from another type.
fn without_branch(kind: &dyn DiagramKind) -> Palette {
    let mut palette = kind.palette();
    if kind.branch_connector() {
        for s in &mut palette.sections {
            s.items
                .retain(|i| !matches!(i.action, PaletteAction::EdgeStyle { .. }));
        }
        palette.sections.retain(|s| !s.items.is_empty());
    }
    palette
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

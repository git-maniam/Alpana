//! A [`CanvasSource`] over an `.alpdiag` document (`docs/DAC_SPEC.md`, "Phase 2 design").
//!
//! Every Mermaid block keeps its own [`DocumentEngine`]; this module only composes them. Element
//! ids are remapped to `(item index + 1) << 40 | local id`, block scenes are moved into canvas
//! space, and native shapes and groups are drawn here. Slice 1 is read-only and has no links.

use super::source::{EngineSource, SourceCache};
use alp_canvas::{CanvasElement, CanvasSource, ElementClass};
use alp_core::layout::ElementBehaviour;
use alp_core::{ElementId, Palette};
use alp_dac::{Content, Document, ShapeKind};
use alp_render::basic_shapes::{diamond, ellipse, rounded_rect};
use alp_render::mermaid_theme::{theme_for, Theme};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use alp_sync::{DocumentEngine, EngineSettings, RegistryResolver};
use kurbo::{Point, Rect, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

const LOCAL_BITS: u32 = 40;
const LOCAL_MASK: u64 = (1 << LOCAL_BITS) - 1;
/// Space around a block's content for its frame and title.
const PAD: f64 = 12.0;
const TITLE: f64 = 28.0;

/// The composite id of `local` inside item `index` (`local` 0 is the item itself).
pub fn composite_id(index: usize, local: u64) -> ElementId {
    ElementId((((index as u64) + 1) << LOCAL_BITS) | (local & LOCAL_MASK))
}

/// Split a composite id into `(item index, local id)`.
pub fn split_id(id: ElementId) -> Option<(usize, u64)> {
    let item = id.0 >> LOCAL_BITS;
    (item > 0).then(|| ((item - 1) as usize, id.0 & LOCAL_MASK))
}

struct Block {
    /// The item's id, which survives deletions that shift indices.
    id: String,
    item: usize,
    kind: String,
    engine: DocumentEngine,
    cache: SourceCache,
    /// Added to the block engine's coordinates to get canvas coordinates.
    offset: Vec2,
    /// The frame drawn around the block, in canvas coordinates.
    frame: Rect,
}

/// An `.alpdiag` document and the engines of its blocks.
pub struct CompositeDoc {
    doc: Document,
    blocks: Vec<Block>,
    measurer: Arc<dyn TextMeasurer + Send + Sync>,
    theme: Theme,
    elements: Vec<CanvasElement>,
    routes: HashMap<ElementId, Vec<Point>>,
    bounds: Option<Rect>,
    revision: u64,
}

impl CompositeDoc {
    /// Open `doc`, parsing every block with its own kind.
    pub fn new(doc: Document, measurer: Arc<dyn TextMeasurer + Send + Sync>) -> Self {
        let mut blocks = Vec::new();
        for (index, item) in doc.items.iter().enumerate() {
            if let Content::Block { kind, text } = &item.content {
                let engine = DocumentEngine::with_measurer(
                    Arc::new(RegistryResolver),
                    text,
                    EngineSettings::default(),
                    measurer.clone(),
                );
                blocks.push(Block {
                    id: item.id.clone(),
                    item: index,
                    kind: kind.clone(),
                    engine,
                    cache: SourceCache::new(),
                    offset: Vec2::ZERO,
                    frame: Rect::ZERO,
                });
            }
        }
        let mut this = Self {
            doc,
            blocks,
            measurer,
            theme: theme_for("default", "classic"),
            elements: Vec::new(),
            routes: HashMap::new(),
            bounds: None,
            revision: 1,
        };
        this.rebuild();
        this
    }

    /// The document as stored.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Apply canvas actions. Returns whether the document changed. Only whole items move,
    /// resize and delete here; editing inside a block is not handled yet.
    pub fn apply(&mut self, actions: &[alp_canvas::CanvasAction]) -> bool {
        use alp_canvas::CanvasAction;
        let mut changed = false;
        for action in actions {
            match action {
                CanvasAction::SetRects(rects) => {
                    for (id, rect) in rects {
                        let Some((index, 0)) = split_id(*id) else {
                            continue;
                        };
                        let Some(item) = self.doc.items.get_mut(index) else {
                            continue;
                        };
                        let is_block = matches!(item.content, Content::Block { .. });
                        let new = alp_dac::Rect {
                            x: rect.x0,
                            y: rect.y0,
                            w: if is_block { item.rect.w } else { rect.width() },
                            h: if is_block { item.rect.h } else { rect.height() },
                        };
                        if new != item.rect && alp_dac_rect_ok(new) {
                            item.rect = new;
                            changed = true;
                        }
                    }
                }
                CanvasAction::Delete(ids) => {
                    let mut gone: Vec<usize> = ids
                        .iter()
                        .filter_map(|id| match split_id(*id) {
                            Some((i, 0)) if i < self.doc.items.len() => Some(i),
                            _ => None,
                        })
                        .collect();
                    gone.sort_unstable();
                    gone.dedup();
                    if !gone.is_empty() {
                        self.delete_items(&gone);
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        if changed {
            self.doc.revision += 1;
            self.rebuild();
        }
        changed
    }

    fn delete_items(&mut self, gone: &[usize]) {
        let ids: std::collections::HashSet<String> =
            gone.iter().map(|i| self.doc.items[*i].id.clone()).collect();
        // Contents of a deleted group go too, so no item is left pointing at a missing parent.
        let mut ids = ids;
        loop {
            let before = ids.len();
            for item in &self.doc.items {
                if item.parent.as_ref().is_some_and(|p| ids.contains(p)) {
                    ids.insert(item.id.clone());
                }
            }
            if ids.len() == before {
                break;
            }
        }
        self.doc.items.retain(|i| !ids.contains(&i.id));
        self.doc.links.retain(|l| {
            [&l.from, &l.to].iter().all(|e| match e {
                alp_dac::Endpoint::Item { item, .. } => !ids.contains(item),
                alp_dac::Endpoint::Point { .. } => true,
            })
        });
        // Item indices shifted: rebuild the engines for the blocks that remain.
        let mut old = std::mem::take(&mut self.blocks);
        for (index, item) in self.doc.items.iter().enumerate() {
            if matches!(item.content, Content::Block { .. }) {
                if let Some(pos) = old.iter().position(|b| b.id == item.id) {
                    let mut b = old.swap_remove(pos);
                    b.item = index;
                    self.blocks.push(b);
                }
            }
        }
    }

    /// The source for the canvas.
    pub fn source(&self) -> CompositeSource<'_> {
        CompositeSource { doc: self }
    }

    fn rebuild(&mut self) {
        for b in &mut self.blocks {
            b.cache.refresh(&b.engine);
            let rect = self.doc.items[b.item].rect;
            let content = b
                .engine
                .geometry()
                .bounds()
                .unwrap_or(Rect::new(0.0, 0.0, 120.0, 40.0));
            let origin = Point::new(rect.x, rect.y);
            b.offset = Vec2::new(origin.x + PAD - content.x0, origin.y + TITLE - content.y0);
            b.frame = Rect::new(
                origin.x,
                origin.y,
                origin.x + content.width() + 2.0 * PAD,
                origin.y + content.height() + TITLE + PAD,
            );
        }
        let mut containers = Vec::new();
        let mut edges = Vec::new();
        let mut nodes = Vec::new();
        self.routes.clear();
        let mut order: Vec<usize> = (0..self.doc.items.len()).collect();
        order.sort_by_key(|i| self.doc.items[*i].z);
        for index in order {
            let item = &self.doc.items[index];
            let parent = item.parent.as_ref().and_then(|p| {
                self.doc
                    .items
                    .iter()
                    .position(|i| &i.id == p)
                    .map(|i| composite_id(i, 0))
            });
            let rect = Rect::new(
                item.rect.x,
                item.rect.y,
                item.rect.x + item.rect.w,
                item.rect.y + item.rect.h,
            );
            match &item.content {
                Content::Group { label } => containers.push(element(
                    composite_id(index, 0),
                    rect,
                    ElementClass::Container,
                    parent,
                    label,
                )),
                Content::Shape { label, .. } => nodes.push(element(
                    composite_id(index, 0),
                    rect,
                    ElementClass::Node,
                    parent,
                    label,
                )),
                Content::Block { .. } => {
                    let Some(b) = self.blocks.iter().find(|b| b.item == index) else {
                        continue;
                    };
                    let frame_id = composite_id(index, 0);
                    containers.push(element(
                        frame_id,
                        b.frame,
                        ElementClass::Container,
                        parent,
                        &item.id,
                    ));
                    let src = EngineSource {
                        engine: &b.engine,
                        cache: &b.cache,
                        measurer: &*self.measurer,
                    };
                    for e in src.elements() {
                        let mut el = e.clone();
                        el.id = composite_id(index, e.id.0);
                        el.rect = el.rect + b.offset;
                        // Editing inside a block is slice (c).
                        el.locked = true;
                        el.parent = Some(e.parent.map_or(frame_id, |p| composite_id(index, p.0)));
                        el.ends = e
                            .ends
                            .map(|(a, z)| (composite_id(index, a.0), composite_id(index, z.0)));
                        if let Some(route) = src.route(e.id) {
                            self.routes
                                .insert(el.id, route.iter().map(|p| *p + b.offset).collect());
                        }
                        match el.kind {
                            ElementClass::Container => containers.push(el),
                            ElementClass::Edge => edges.push(el),
                            ElementClass::Node => nodes.push(el),
                        }
                    }
                }
            }
        }
        containers.extend(edges);
        containers.extend(nodes);
        self.elements = containers;
        self.bounds = self
            .elements
            .iter()
            .map(|e| e.rect)
            .reduce(|a, b| a.union(b));
        self.revision = self.revision.wrapping_add(1);
    }

    fn block_of(&self, item: usize) -> Option<&Block> {
        self.blocks.iter().find(|b| b.item == item)
    }

    fn native_scene(&self, item: usize, rect: Rect, lod: Lod) -> Scene {
        let t = &self.theme;
        let stroke = Stroke {
            color: t.node_stroke,
            width: t.stroke_width,
            dash: None,
        };
        let mut scene = Scene::new();
        let (path, fill, label) = match &self.doc.items[item].content {
            Content::Shape { shape, label } => {
                let path = match shape {
                    ShapeKind::Ellipse => ellipse(rect),
                    ShapeKind::Note => rounded_rect(rect, 2.0),
                    ShapeKind::Text => rounded_rect(rect, 0.0),
                    ShapeKind::Box => rounded_rect(rect, 5.0),
                };
                let fill = match shape {
                    ShapeKind::Note => t.note_fill,
                    ShapeKind::Text => Color(0, 0, 0, 0),
                    _ => t.node_fill,
                };
                (path, fill, label)
            }
            Content::Group { label } => (rounded_rect(rect, 5.0), t.cluster_fill, label),
            Content::Block { .. } => return scene,
        };
        let outline = !matches!(
            self.doc.items[item].content,
            Content::Shape {
                shape: ShapeKind::Text,
                ..
            }
        );
        scene.push(Prim::Path {
            path,
            fill: Some(fill),
            stroke: outline.then_some(stroke),
        });
        if lod == Lod::Full && !label.is_empty() {
            let is_group = matches!(self.doc.items[item].content, Content::Group { .. });
            let center = if is_group {
                Point::new(rect.center().x, rect.y0 + 12.0)
            } else {
                rect.center()
            };
            scene.push(Prim::Text {
                center,
                text: label.clone(),
                size: 14.0,
                color: t.text,
                bold: is_group,
            });
        }
        scene
    }

    fn frame_scene(&self, b: &Block, lod: Lod) -> Scene {
        let t = &self.theme;
        let mut scene = Scene::new();
        scene.push(Prim::Path {
            path: rounded_rect(b.frame, 6.0),
            fill: Some(t.cluster_fill),
            stroke: Some(Stroke {
                color: t.cluster_stroke,
                width: 1.0,
                dash: Some((4.0, 3.0)),
            }),
        });
        if lod == Lod::Full {
            scene.push(Prim::Text {
                center: Point::new(b.frame.center().x, b.frame.y0 + TITLE / 2.0),
                text: b.kind.clone(),
                size: 12.0,
                color: t.text,
                bold: true,
            });
        }
        let _ = diamond;
        scene
    }
}

fn alp_dac_rect_ok(r: alp_dac::Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0
}

fn element(
    id: ElementId,
    rect: Rect,
    kind: ElementClass,
    parent: Option<ElementId>,
    label: &str,
) -> CanvasElement {
    CanvasElement {
        id,
        rect,
        kind,
        locked: false,
        parent,
        label: label.to_owned(),
        ends: None,
        behaviour: ElementBehaviour::NODE,
    }
}

/// The adapter handed to the canvas. Items move, resize and delete; their contents do not yet.
pub struct CompositeSource<'a> {
    doc: &'a CompositeDoc,
}

impl CanvasSource for CompositeSource<'_> {
    fn revision(&self) -> u64 {
        self.doc.revision
    }

    fn elements(&self) -> &[CanvasElement] {
        &self.doc.elements
    }

    fn route(&self, edge: ElementId) -> Option<&[Point]> {
        self.doc.routes.get(&edge).map(Vec::as_slice)
    }

    fn scene(&self, ids: &[ElementId], preview: &HashMap<ElementId, Rect>, lod: Lod) -> Scene {
        let doc = self.doc;
        let mut by_item: Vec<(usize, Vec<ElementId>)> = Vec::new();
        for id in ids {
            let Some((item, local)) = split_id(*id) else {
                continue;
            };
            match by_item.iter_mut().find(|(i, _)| *i == item) {
                Some((_, v)) => v.push(ElementId(local)),
                None => by_item.push((item, vec![ElementId(local)])),
            }
        }
        by_item.sort_by_key(|(i, _)| *i);
        let mut scene = Scene::new();
        for (item, locals) in by_item {
            if item >= doc.doc.items.len() {
                continue;
            }
            let Some(block) = doc.block_of(item) else {
                let it = &doc.doc.items[item];
                let rect = preview
                    .get(&composite_id(item, 0))
                    .copied()
                    .unwrap_or(Rect::new(
                        it.rect.x,
                        it.rect.y,
                        it.rect.x + it.rect.w,
                        it.rect.y + it.rect.h,
                    ));
                scene.prims.extend(doc.native_scene(item, rect, lod).prims);
                continue;
            };
            if locals.iter().any(|l| l.0 == 0) {
                scene.prims.extend(doc.frame_scene(block, lod).prims);
            }
            let inner: Vec<ElementId> = locals.into_iter().filter(|l| l.0 != 0).collect();
            if inner.is_empty() {
                continue;
            }
            let local_preview: HashMap<ElementId, Rect> = preview
                .iter()
                .filter_map(|(id, r)| match split_id(*id) {
                    Some((i, l)) if i == item => Some((ElementId(l), *r - block.offset)),
                    _ => None,
                })
                .collect();
            let src = EngineSource {
                engine: &block.engine,
                cache: &block.cache,
                measurer: &*doc.measurer,
            };
            let s = src.scene(&inner, &local_preview, lod);
            scene
                .prims
                .extend(s.translated(block.offset.x, block.offset.y).prims);
        }
        scene
    }

    fn palette(&self) -> &Palette {
        static EMPTY: std::sync::OnceLock<Palette> = std::sync::OnceLock::new();
        EMPTY.get_or_init(Palette::default)
    }

    fn editable(&self) -> bool {
        true
    }

    fn measurer(&self) -> &dyn TextMeasurer {
        &*self.doc.measurer
    }

    fn bounds(&self) -> Option<Rect> {
        self.doc.bounds
    }
}

/// The `.alpdiag` canvas: a [`CompositeDoc`] with its own camera and selection.
pub struct CompositeView {
    /// The document.
    pub doc: CompositeDoc,
    /// Camera, tool and selection.
    pub view: alp_canvas::CanvasView,
}

impl CompositeView {
    /// Open `doc`, text measured with the fonts of `ctx`.
    pub fn new(ctx: &egui::Context, doc: Document) -> Self {
        let measurer = Arc::new(alp_canvas::EguiMeasurer::new(ctx));
        let mut view = alp_canvas::CanvasView::default();
        view.request_fit_all();
        Self {
            doc: CompositeDoc::new(doc, measurer),
            view,
        }
    }

    /// Draw the canvas and apply the gestures it reports. Returns whether the document changed.
    pub fn ui(&mut self, ui: &mut egui::Ui, theme: &crate::theme::Theme) -> bool {
        self.view.colors = Some(super::ui::canvas_colors(theme));
        let actions = self.view.show(ui, &self.doc.source());
        self.doc.apply(&actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_dac::{Item, Rect as DRect, MAGIC, SCHEMA_VERSION};
    use alp_render::text::ApproxMeasurer;

    fn item(id: &str, x: f64, content: Content) -> Item {
        Item {
            id: id.into(),
            parent: None,
            rect: DRect {
                x,
                y: 0.0,
                w: 80.0,
                h: 40.0,
            },
            z: 0,
            content,
        }
    }

    fn doc() -> Document {
        Document {
            magic: MAGIC.into(),
            schema_version: SCHEMA_VERSION,
            id: "d".into(),
            revision: 0,
            items: vec![
                item(
                    "flow",
                    0.0,
                    Content::Block {
                        kind: "flowchart".into(),
                        text: "flowchart TD\n    A[Start] --> B[End]\n".into(),
                    },
                ),
                item(
                    "note",
                    600.0,
                    Content::Shape {
                        shape: ShapeKind::Note,
                        label: "hi".into(),
                    },
                ),
            ],
            links: vec![],
        }
    }

    fn all_ids(c: &CompositeDoc) -> Vec<ElementId> {
        c.source().elements().iter().map(|e| e.id).collect()
    }

    #[test]
    fn composite_ids_round_trip() {
        let id = composite_id(3, 77);
        assert_eq!(split_id(id), Some((3, 77)));
        assert_eq!(split_id(ElementId(5)), None);
    }

    #[test]
    fn block_elements_are_remapped_and_placed_inside_the_frame() {
        let c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let src = c.source();
        let els = src.elements();
        let frame = els.iter().find(|e| e.id == composite_id(0, 0)).unwrap();
        assert_eq!(frame.kind, ElementClass::Container);
        let inside: Vec<_> = els
            .iter()
            .filter(|e| split_id(e.id).is_some_and(|(i, l)| i == 0 && l != 0))
            .collect();
        assert!(inside.len() >= 3, "two nodes and an edge: {inside:?}");
        for e in &inside {
            assert!(
                frame.rect.contains_rect(e.rect),
                "{:?} outside {:?}",
                e.rect,
                frame.rect
            );
            assert!(e.parent.is_some());
        }
        // The note sits where the document says.
        let note = els.iter().find(|e| e.id == composite_id(1, 0)).unwrap();
        assert_eq!(note.rect.x0, 600.0);
        assert!(src.editable());
        assert!(src.bounds().unwrap().x1 >= 680.0);
    }

    #[test]
    fn scene_draws_blocks_and_shapes_in_canvas_space() {
        let c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let src = c.source();
        let scene = src.scene(&all_ids(&c), &HashMap::new(), Lod::Full);
        assert!(!scene.is_empty());
        let texts: Vec<&str> = scene
            .prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        for want in ["Start", "End", "hi", "flowchart"] {
            assert!(texts.contains(&want), "{want} missing in {texts:?}");
        }
        let frame = src
            .elements()
            .iter()
            .find(|e| e.id == composite_id(0, 0))
            .unwrap()
            .rect;
        let start = scene
            .prims
            .iter()
            .find_map(|p| match p {
                Prim::Text { text, center, .. } if text == "Start" => Some(*center),
                _ => None,
            })
            .unwrap();
        assert!(frame.contains(start), "{start:?} not in {frame:?}");
    }

    #[test]
    fn invalid_block_text_does_not_break_the_document() {
        let mut d = doc();
        d.items[0].content = Content::Block {
            kind: "flowchart".into(),
            text: "flowchart TD\n    A -->\n".into(),
        };
        let c = CompositeDoc::new(d, Arc::new(ApproxMeasurer));
        assert!(c
            .source()
            .elements()
            .iter()
            .any(|e| e.id == composite_id(1, 0)));
    }

    #[test]
    fn moving_and_resizing_items_changes_only_their_rects() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let rev = c.source().revision();
        let changed = c.apply(&[CanvasAction::SetRects(vec![
            (composite_id(1, 0), Rect::new(10.0, 20.0, 110.0, 80.0)),
            // A block moves but keeps its own size; elements inside a block are ignored.
            (composite_id(0, 0), Rect::new(5.0, 6.0, 9999.0, 9999.0)),
            (composite_id(0, 3), Rect::new(0.0, 0.0, 1.0, 1.0)),
        ])]);
        assert!(changed);
        assert_ne!(c.source().revision(), rev);
        let items = &c.document().items;
        assert_eq!((items[1].rect.x, items[1].rect.y), (10.0, 20.0));
        assert_eq!((items[1].rect.w, items[1].rect.h), (100.0, 60.0));
        assert_eq!((items[0].rect.x, items[0].rect.y), (5.0, 6.0));
        assert_eq!((items[0].rect.w, items[0].rect.h), (80.0, 40.0));
        let frame = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == composite_id(0, 0))
            .unwrap()
            .rect;
        assert_eq!((frame.x0, frame.y0), (5.0, 6.0));
        assert!(alp_dac::validate(c.document()).is_ok());
        // Nothing to do: no change, no new revision.
        let rev = c.source().revision();
        assert!(!c.apply(&[CanvasAction::SetRects(vec![(
            composite_id(1, 0),
            Rect::new(10.0, 20.0, 110.0, 80.0)
        )])]));
        assert_eq!(c.source().revision(), rev);
    }

    #[test]
    fn deleting_a_group_removes_contents_and_links_and_keeps_other_blocks() {
        use alp_canvas::CanvasAction;
        use alp_dac::{Endpoint, Link};
        let mut d = doc();
        d.items.insert(
            0,
            Item {
                id: "g".into(),
                parent: None,
                rect: DRect {
                    x: 0.0,
                    y: 300.0,
                    w: 50.0,
                    h: 50.0,
                },
                z: 0,
                content: Content::Group { label: "G".into() },
            },
        );
        d.items[2].parent = Some("g".into()); // the note is in the group
        d.links.push(Link {
            id: "l".into(),
            from: Endpoint::Item {
                item: "note".into(),
                element: None,
            },
            to: Endpoint::Item {
                item: "flow".into(),
                element: None,
            },
            label: String::new(),
            directed: true,
        });
        assert!(alp_dac::validate(&d).is_ok());
        let mut c = CompositeDoc::new(d, Arc::new(ApproxMeasurer));
        assert!(c.apply(&[CanvasAction::Delete(vec![composite_id(0, 0)])]));
        let doc = c.document();
        assert_eq!(doc.items.len(), 1, "only the flowchart block is left");
        assert!(doc.links.is_empty());
        assert!(alp_dac::validate(doc).is_ok());
        // The block's engine followed it to its new index.
        let src = c.source();
        assert!(src.elements().iter().any(|e| e.id == composite_id(0, 0)));
        let scene = src.scene(
            &src.elements().iter().map(|e| e.id).collect::<Vec<_>>(),
            &HashMap::new(),
            Lod::Full,
        );
        assert!(scene
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Text { text, .. } if text == "Start")));
    }

    /// `ALPANA_COMPOSITE_SVG=/path.svg cargo test -p alp-ui composite_svg` writes the scene for
    /// a visual check.
    #[test]
    fn composite_svg_for_eyes() {
        let Some(path) = std::env::var_os("ALPANA_COMPOSITE_SVG") else {
            return;
        };
        let c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let src = c.source();
        let scene = src.scene(&all_ids(&c), &HashMap::new(), Lod::Full);
        let bounds = src.bounds().unwrap().inflate(20.0, 20.0);
        std::fs::write(path, alp_render::svg::to_svg(&scene, bounds)).unwrap();
    }
}

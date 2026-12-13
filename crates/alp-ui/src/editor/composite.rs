//! A [`CanvasSource`] over an `.alpdiag` document (`docs/DAC_SPEC.md`, "Phase 2 design").
//!
//! Every Mermaid block keeps its own [`Editor`] (so its kind, commands, minimal text edits and
//! layout block are the ones of a plain Mermaid document); this module only composes them.
//! Element ids are remapped to `(item index + 1) << 40 | local id`, block scenes are moved into
//! canvas space, and native shapes and groups are drawn here. One undo stack covers everything:
//! a step is either a change to the canvas itself or "undo/redo inside this block".
//! Links are not handled yet.

use super::source::EngineSource;
use super::Editor;
use alp_canvas::{CanvasAction, CanvasElement, CanvasSource, ElementClass};
use alp_core::layout::ElementBehaviour;
use alp_core::{ElementId, Palette};
use alp_dac::{Content, Document, Item, Link, ShapeKind};
use alp_render::basic_shapes::{ellipse, rounded_rect};
use alp_render::mermaid_theme::{theme_for, Theme};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const LOCAL_BITS: u32 = 40;
const LOCAL_MASK: u64 = (1 << LOCAL_BITS) - 1;
/// Space around a block's content for its frame and title.
const PAD: f64 = 12.0;
const TITLE: f64 = 28.0;
const HISTORY_LIMIT: usize = 200;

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
    editor: Editor,
    /// The block-space point that maps to the item's top-left corner. Fixed when the block is
    /// opened, so content that grows leftwards does not make the whole block jump.
    anchor: Point,
    /// Added to the block's coordinates to get canvas coordinates.
    offset: Vec2,
    /// The frame drawn around the block, in canvas coordinates.
    frame: Rect,
}

/// Items taken out of the document by a delete, kept for undo.
struct Removed {
    items: Vec<(usize, Item)>,
    links: Vec<(usize, Link)>,
    blocks: Vec<Block>,
}

/// One entry of the undo or redo stack: what to do to step in that direction.
enum Step {
    /// Put these item rectangles back.
    Rects(Vec<(String, alp_dac::Rect)>),
    /// Put this label back on a shape or group.
    Label(String, String),
    /// Undo (`redo` false) or redo inside a block.
    Block { id: String, redo: bool },
    /// Reinsert deleted items.
    Restore(Removed),
    /// Delete these items again.
    Remove(Vec<String>),
}

/// An `.alpdiag` document and the editors of its blocks.
pub struct CompositeDoc {
    doc: Document,
    blocks: Vec<Block>,
    measurer: Arc<dyn TextMeasurer + Send + Sync>,
    theme: Theme,
    elements: Vec<CanvasElement>,
    routes: HashMap<ElementId, Vec<Point>>,
    bounds: Option<Rect>,
    revision: u64,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

fn to_rect(r: alp_dac::Rect) -> Rect {
    Rect::new(r.x, r.y, r.x + r.w, r.y + r.h)
}

fn rect_ok(r: alp_dac::Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0
}

impl CompositeDoc {
    /// Open `doc`, parsing every block with its own kind.
    pub fn new(doc: Document, measurer: Arc<dyn TextMeasurer + Send + Sync>) -> Self {
        let mut blocks = Vec::new();
        for (index, item) in doc.items.iter().enumerate() {
            if let Content::Block { kind, text } = &item.content {
                let mut editor = Editor::build(text, measurer.clone(), false);
                editor.cache.refresh(&editor.engine);
                let content = editor
                    .engine
                    .geometry()
                    .bounds()
                    .unwrap_or(Rect::new(0.0, 0.0, 120.0, 40.0));
                blocks.push(Block {
                    id: item.id.clone(),
                    item: index,
                    kind: kind.clone(),
                    editor,
                    anchor: Point::new(content.x0 - PAD, content.y0 - TITLE),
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
            undo: Vec::new(),
            redo: Vec::new(),
        };
        this.rebuild();
        this
    }

    /// The document as stored, block text included.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Whether [`CompositeDoc::undo`] has a step.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether [`CompositeDoc::redo`] has a step.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undo the last step. Returns whether anything changed.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let inverse = self.run(step);
        self.redo.push(inverse);
        self.changed();
        true
    }

    /// Redo the last undone step. Returns whether anything changed.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        let inverse = self.run(step);
        self.undo.push(inverse);
        self.changed();
        true
    }

    /// Record `step` (what undoes the change just made) and drop the redo stack.
    fn record(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push(step);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
    }

    fn changed(&mut self) {
        self.doc.revision += 1;
        self.rebuild();
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.doc.items.iter().position(|i| i.id == id)
    }

    fn block_index(&self, item: usize) -> Option<usize> {
        self.blocks.iter().position(|b| b.item == item)
    }

    /// Perform `step` and return the step that reverses it.
    fn run(&mut self, step: Step) -> Step {
        match step {
            Step::Rects(rects) => {
                let mut old = Vec::new();
                for (id, rect) in rects {
                    if let Some(i) = self.index_of(&id) {
                        old.push((id, self.doc.items[i].rect));
                        self.doc.items[i].rect = rect;
                    }
                }
                Step::Rects(old)
            }
            Step::Label(id, text) => {
                let old = self.index_of(&id).map_or_else(String::new, |i| {
                    match &mut self.doc.items[i].content {
                        Content::Shape { label, .. } | Content::Group { label } => {
                            std::mem::replace(label, text)
                        }
                        Content::Block { .. } => String::new(),
                    }
                });
                Step::Label(id, old)
            }
            Step::Block { id, redo } => {
                if let Some(b) = self.blocks.iter_mut().find(|b| b.id == id) {
                    let _ = b.editor.dispatch(if redo {
                        CanvasAction::Redo
                    } else {
                        CanvasAction::Undo
                    });
                }
                self.sync_text(&id);
                Step::Block { id, redo: !redo }
            }
            Step::Restore(removed) => {
                let ids = removed.items.iter().map(|(_, i)| i.id.clone()).collect();
                for (index, item) in removed.items {
                    self.doc.items.insert(index.min(self.doc.items.len()), item);
                }
                for (index, link) in removed.links {
                    self.doc.links.insert(index.min(self.doc.links.len()), link);
                }
                self.blocks.extend(removed.blocks);
                self.reindex();
                Step::Remove(ids)
            }
            Step::Remove(ids) => Step::Restore(self.remove_items(&ids.into_iter().collect())),
        }
    }

    fn reindex(&mut self) {
        for b in &mut self.blocks {
            if let Some(i) = self.doc.items.iter().position(|i| i.id == b.id) {
                b.item = i;
            }
        }
    }

    /// Take `ids` and everything inside them out of the document.
    fn remove_items(&mut self, ids: &HashSet<String>) -> Removed {
        let mut ids = ids.clone();
        // Contents of a deleted group go too, so no item points at a missing parent.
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
        let mut removed = Removed {
            items: Vec::new(),
            links: Vec::new(),
            blocks: Vec::new(),
        };
        let items = std::mem::take(&mut self.doc.items);
        for (index, item) in items.into_iter().enumerate() {
            if ids.contains(&item.id) {
                removed.items.push((index, item));
            } else {
                self.doc.items.push(item);
            }
        }
        let links = std::mem::take(&mut self.doc.links);
        for (index, link) in links.into_iter().enumerate() {
            let touches = [&link.from, &link.to].iter().any(|e| match e {
                alp_dac::Endpoint::Item { item, .. } => ids.contains(item),
                alp_dac::Endpoint::Point { .. } => false,
            });
            if touches {
                removed.links.push((index, link));
            } else {
                self.doc.links.push(link);
            }
        }
        let blocks = std::mem::take(&mut self.blocks);
        for b in blocks {
            if ids.contains(&b.id) {
                removed.blocks.push(b);
            } else {
                self.blocks.push(b);
            }
        }
        self.reindex();
        removed
    }

    /// Write a block's current text back into its item.
    fn sync_text(&mut self, id: &str) {
        let (Some(i), Some(b)) = (self.index_of(id), self.blocks.iter().find(|b| b.id == id))
        else {
            return;
        };
        if let Content::Block { text, .. } = &mut self.doc.items[i].content {
            *text = b.editor.save_text();
        }
    }

    /// Run `action` (ids already local, rects in block space) on the block of `item`.
    fn block_dispatch(&mut self, item: usize, action: CanvasAction) -> bool {
        let Some(bi) = self.block_index(item) else {
            return false;
        };
        let id = self.blocks[bi].id.clone();
        let editor = &mut self.blocks[bi].editor;
        let before = editor.engine.revision();
        let _ = editor.dispatch(action);
        if editor.engine.revision() == before {
            return false;
        }
        self.sync_text(&id);
        self.record(Step::Block { id, redo: false });
        true
    }

    /// Apply canvas actions. Returns whether the document changed.
    pub fn apply(&mut self, actions: &[CanvasAction]) -> bool {
        let mut changed = false;
        for action in actions {
            changed |= self.apply_one(action);
        }
        if changed {
            self.changed();
        }
        changed
    }

    fn apply_one(&mut self, action: &CanvasAction) -> bool {
        match action {
            CanvasAction::Undo => self.undo_no_rebuild(),
            CanvasAction::Redo => self.redo_no_rebuild(),
            CanvasAction::SetRects(rects) => self.set_rects(rects),
            CanvasAction::Delete(ids) => self.delete(ids),
            CanvasAction::EditLabel { id, text } => match split_id(*id) {
                Some((index, 0)) => self.set_label(index, text),
                Some((index, local)) => self.block_dispatch(
                    index,
                    CanvasAction::EditLabel {
                        id: ElementId(local),
                        text: text.clone(),
                    },
                ),
                None => false,
            },
            CanvasAction::Duplicate { ids, offset } => {
                let mut changed = false;
                for (index, locals) in self.inner_ids(ids) {
                    changed |= self.block_dispatch(
                        index,
                        CanvasAction::Duplicate {
                            ids: locals,
                            offset: *offset,
                        },
                    );
                }
                changed
            }
            CanvasAction::Connect { from, to, at } => match (split_id(*from), split_id(*to)) {
                (Some((a, la)), Some((b, lb))) if a == b && la != 0 && lb != 0 => {
                    let off = self.offset_of(a);
                    self.block_dispatch(
                        a,
                        CanvasAction::Connect {
                            from: ElementId(la),
                            to: ElementId(lb),
                            at: *at - off,
                        },
                    )
                }
                _ => false,
            },
            CanvasAction::Reconnect { edge, end, to } => match (split_id(*edge), split_id(*to)) {
                (Some((a, le)), Some((b, lt))) if a == b && le != 0 && lt != 0 => self
                    .block_dispatch(
                        a,
                        CanvasAction::Reconnect {
                            edge: ElementId(le),
                            end: *end,
                            to: ElementId(lt),
                        },
                    ),
                _ => false,
            },
            CanvasAction::Reparent { ids, parent } => {
                let mut changed = false;
                for (index, locals) in self.inner_ids(ids) {
                    let parent = match parent.and_then(split_id) {
                        Some((i, l)) if i == index && l != 0 => Some(ElementId(l)),
                        _ => None,
                    };
                    changed |= self.block_dispatch(
                        index,
                        CanvasAction::Reparent {
                            ids: locals,
                            parent,
                        },
                    );
                }
                changed
            }
            CanvasAction::SetEdgeRoute { edge, route } => match split_id(*edge) {
                Some((index, local)) if local != 0 => {
                    let off = self.offset_of(index);
                    self.block_dispatch(
                        index,
                        CanvasAction::SetEdgeRoute {
                            edge: ElementId(local),
                            route: route.iter().map(|p| *p - off).collect(),
                        },
                    )
                }
                _ => false,
            },
            _ => false,
        }
    }

    // `apply` rebuilds once at the end, so history steps run from a gesture must not rebuild.
    fn undo_no_rebuild(&mut self) -> bool {
        match self.undo.pop() {
            Some(step) => {
                let inverse = self.run(step);
                self.redo.push(inverse);
                true
            }
            None => false,
        }
    }

    fn redo_no_rebuild(&mut self) -> bool {
        match self.redo.pop() {
            Some(step) => {
                let inverse = self.run(step);
                self.undo.push(inverse);
                true
            }
            None => false,
        }
    }

    fn offset_of(&self, item: usize) -> Vec2 {
        self.block_index(item)
            .map_or(Vec2::ZERO, |b| self.blocks[b].offset)
    }

    /// The ids that point inside a block, grouped by item, as local ids.
    fn inner_ids(&self, ids: &[ElementId]) -> Vec<(usize, Vec<ElementId>)> {
        let mut out: Vec<(usize, Vec<ElementId>)> = Vec::new();
        for id in ids {
            if let Some((index, local)) = split_id(*id) {
                if local == 0 {
                    continue;
                }
                match out.iter_mut().find(|(i, _)| *i == index) {
                    Some((_, v)) => v.push(ElementId(local)),
                    None => out.push((index, vec![ElementId(local)])),
                }
            }
        }
        out
    }

    fn set_rects(&mut self, rects: &[(ElementId, Rect)]) -> bool {
        let moved_blocks: HashSet<usize> = rects
            .iter()
            .filter_map(|(id, _)| match split_id(*id) {
                Some((i, 0)) if self.block_index(i).is_some() => Some(i),
                _ => None,
            })
            .collect();
        let mut old = Vec::new();
        let mut inner: Vec<(usize, Vec<(ElementId, Rect)>)> = Vec::new();
        for (id, rect) in rects {
            let Some((index, local)) = split_id(*id) else {
                continue;
            };
            if index >= self.doc.items.len() {
                continue;
            }
            if local == 0 {
                let item = &mut self.doc.items[index];
                let is_block = matches!(item.content, Content::Block { .. });
                let new = alp_dac::Rect {
                    x: rect.x0,
                    y: rect.y0,
                    w: if is_block { item.rect.w } else { rect.width() },
                    h: if is_block { item.rect.h } else { rect.height() },
                };
                if new != item.rect && rect_ok(new) {
                    old.push((item.id.clone(), item.rect));
                    item.rect = new;
                }
            } else if !moved_blocks.contains(&index) {
                let off = self.offset_of(index);
                match inner.iter_mut().find(|(i, _)| *i == index) {
                    Some((_, v)) => v.push((ElementId(local), *rect - off)),
                    None => inner.push((index, vec![(ElementId(local), *rect - off)])),
                }
            }
        }
        let mut changed = false;
        if !old.is_empty() {
            self.record(Step::Rects(old));
            changed = true;
        }
        for (index, rects) in inner {
            changed |= self.block_dispatch(index, CanvasAction::SetRects(rects));
        }
        changed
    }

    fn set_label(&mut self, index: usize, text: &str) -> bool {
        let Some(item) = self.doc.items.get_mut(index) else {
            return false;
        };
        let id = item.id.clone();
        let slot = match &mut item.content {
            Content::Shape { label, .. } | Content::Group { label } => label,
            Content::Block { .. } => return false,
        };
        if slot == text {
            return false;
        }
        let old = std::mem::replace(slot, text.to_owned());
        self.record(Step::Label(id, old));
        true
    }

    fn delete(&mut self, ids: &[ElementId]) -> bool {
        let top: HashSet<String> = ids
            .iter()
            .filter_map(|id| match split_id(*id) {
                Some((i, 0)) => self.doc.items.get(i).map(|it| it.id.clone()),
                _ => None,
            })
            .collect();
        let mut changed = false;
        let inner = self.inner_ids(ids);
        if !top.is_empty() {
            let removed = self.remove_items(&top);
            if !removed.items.is_empty() {
                self.record(Step::Restore(removed));
                changed = true;
            }
        } else {
            for (index, locals) in inner {
                changed |= self.block_dispatch(index, CanvasAction::Delete(locals));
            }
        }
        changed
    }

    /// The whole canvas as a scene and its bounds, for SVG and PNG export.
    pub fn export_scene(&self) -> Option<(Scene, Rect)> {
        let src = self.source();
        let ids: Vec<ElementId> = src.elements().iter().map(|e| e.id).collect();
        let scene = src.scene(&ids, &HashMap::new(), Lod::Full);
        let bounds = match (src.bounds(), alp_canvas::scene_extent(&scene)) {
            (Some(a), Some(b)) => a.union(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        };
        Some((scene, bounds.inflate(16.0, 16.0)))
    }

    /// How many items the document has.
    pub fn item_count(&self) -> usize {
        self.doc.items.len()
    }

    /// The source for the canvas.
    pub fn source(&self) -> CompositeSource<'_> {
        CompositeSource { doc: self }
    }

    fn rebuild(&mut self) {
        for b in &mut self.blocks {
            b.editor.cache.refresh(&b.editor.engine);
            let rect = self.doc.items[b.item].rect;
            b.offset = Vec2::new(rect.x - b.anchor.x, rect.y - b.anchor.y);
            let content = b
                .editor
                .engine
                .geometry()
                .bounds()
                .unwrap_or(Rect::new(0.0, 0.0, 120.0, 40.0));
            b.frame = Rect::new(
                content.x0 - PAD + b.offset.x,
                content.y0 - TITLE + b.offset.y,
                content.x1 + PAD + b.offset.x,
                content.y1 + PAD + b.offset.y,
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
            let rect = to_rect(item.rect);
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
                        engine: &b.editor.engine,
                        cache: &b.editor.cache,
                        measurer: &*self.measurer,
                    };
                    for e in src.elements() {
                        let mut el = e.clone();
                        el.id = composite_id(index, e.id.0);
                        el.rect = el.rect + b.offset;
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
                center: Point::new(b.frame.x0 + PAD + 20.0, b.frame.y0 + 9.0),
                text: b.kind.clone(),
                size: 12.0,
                color: t.text,
                bold: true,
            });
        }
        scene
    }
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
                engine: &block.editor.engine,
                cache: &block.editor.cache,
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

    /// The canvas as SVG.
    pub fn export_svg(&self) -> Option<String> {
        let (scene, bounds) = self.doc.export_scene()?;
        Some(alp_render::svg::to_svg(&scene, bounds))
    }

    /// The canvas as an RGBA8 buffer on white, for PNG export.
    pub fn export_rgba(&self, ctx: &egui::Context, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
        let (scene, bounds) = self.doc.export_scene()?;
        alp_canvas::render_scene_rgba(ctx, &scene, bounds, scale)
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

    fn block_text(c: &CompositeDoc) -> String {
        match &c.document().items[0].content {
            Content::Block { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn inner(c: &CompositeDoc, label: &str) -> ElementId {
        c.source()
            .elements()
            .iter()
            .find(|e| e.label == label && split_id(e.id).is_some_and(|(_, l)| l != 0))
            .unwrap_or_else(|| panic!("no element {label}"))
            .id
    }

    #[test]
    fn editing_inside_a_block_updates_its_text_and_undoes() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let before = block_text(&c);
        let start = inner(&c, "Start");
        assert!(c.apply(&[CanvasAction::EditLabel {
            id: start,
            text: "Begin".into()
        }]));
        let after = block_text(&c);
        assert!(
            after.contains("Begin") && !after.contains("Start"),
            "{after}"
        );
        // Only that line changed (minimal edit through the block's own engine).
        assert_eq!(before.replace("Start", "Begin"), after);
        assert!(alp_dac::validate(c.document()).is_ok());
        assert!(c.source().elements().iter().any(|e| e.label == "Begin"));

        assert!(c.undo());
        assert_eq!(block_text(&c), before);
        assert!(c.redo());
        assert_eq!(block_text(&c), after);
        assert!(c.undo());
        assert!(!c.can_undo());
    }

    #[test]
    fn moving_a_node_inside_a_block_keeps_the_text_and_the_block_in_place() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let text = block_text(&c);
        let item_rect = c.document().items[0].rect;
        let start = inner(&c, "Start");
        let r = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == start)
            .unwrap()
            .rect;
        assert!(c.apply(&[CanvasAction::SetRects(vec![(
            start,
            r + Vec2::new(30.0, 0.0)
        )])]));
        let moved = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == start)
            .unwrap()
            .rect;
        assert!((moved.x0 - (r.x0 + 30.0)).abs() < 1.0, "{r:?} -> {moved:?}");
        assert_eq!(c.document().items[0].rect, item_rect);
        // Moving is layout only: the Mermaid lines are unchanged, the sidecar carries it.
        let after = block_text(&c);
        assert!(after.starts_with(text.trim_end().lines().next().unwrap()));
        assert!(c.undo());
        let back = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == start)
            .unwrap()
            .rect;
        assert!((back.x0 - r.x0).abs() < 1.0);
    }

    #[test]
    fn moving_the_frame_moves_the_whole_block_without_touching_its_layout() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let text = block_text(&c);
        let ids: Vec<ElementId> = c
            .source()
            .elements()
            .iter()
            .filter(|e| split_id(e.id).is_some_and(|(i, _)| i == 0))
            .map(|e| e.id)
            .collect();
        let before: Vec<Rect> = ids
            .iter()
            .map(|id| {
                c.source()
                    .elements()
                    .iter()
                    .find(|e| e.id == *id)
                    .unwrap()
                    .rect
            })
            .collect();
        // The canvas reports the frame and every descendant when a container is dragged.
        let moved: Vec<(ElementId, Rect)> = ids
            .iter()
            .zip(&before)
            .map(|(id, r)| (*id, *r + Vec2::new(100.0, 50.0)))
            .collect();
        assert!(c.apply(&[CanvasAction::SetRects(moved)]));
        assert_eq!(block_text(&c), text, "layout block untouched");
        for (id, r) in ids.iter().zip(&before) {
            let now = c
                .source()
                .elements()
                .iter()
                .find(|e| e.id == *id)
                .unwrap()
                .rect;
            assert!((now.x0 - r.x0 - 100.0).abs() < 1e-6 && (now.y0 - r.y0 - 50.0).abs() < 1e-6);
        }
    }

    #[test]
    fn undo_restores_deleted_items_with_their_block_history() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let start = inner(&c, "Start");
        assert!(c.apply(&[CanvasAction::EditLabel {
            id: start,
            text: "Begin".into()
        }]));
        assert!(c.apply(&[CanvasAction::Delete(vec![composite_id(0, 0)])]));
        assert_eq!(c.document().items.len(), 1);
        assert!(c.undo());
        assert_eq!(c.document().items.len(), 2);
        assert_eq!(c.document().items[0].id, "flow");
        assert!(block_text(&c).contains("Begin"));
        assert!(alp_dac::validate(c.document()).is_ok());
        // The restored block still has its own undo step.
        assert!(c.undo());
        assert!(block_text(&c).contains("Start"));
        assert!(c.redo() && c.redo());
        assert_eq!(c.document().items.len(), 1);
    }
}

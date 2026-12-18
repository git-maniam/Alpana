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
use alp_core::{ElementId, ElementKind, Palette, PaletteAction, PaletteItem, PaletteSection};
use alp_dac::{Content, Document, Item, Link, ShapeKind};
use alp_i18n::{tr, tr_args};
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
/// Links get ids `composite_id(LINK_BASE + i, 0)`, far above any item index.
const LINK_BASE: usize = 1 << 20;

/// The canvas id of link `index`.
pub fn link_id(index: usize) -> ElementId {
    composite_id(LINK_BASE + index, 0)
}

fn link_index(id: ElementId) -> Option<usize> {
    match split_id(id) {
        Some((i, 0)) if i >= LINK_BASE => Some(i - LINK_BASE),
        _ => None,
    }
}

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
    /// Reinsert deleted links.
    LinkRestore(Vec<(usize, Link)>),
    /// Delete these links again.
    LinkRemove(Vec<String>),
    /// Swap in this version of a link (same id): label and endpoint changes.
    LinkSet(Link),
    /// Swap in this version of an item (same id): style changes.
    ItemSet(Item),
    /// Several steps that are one undo step; run in this order.
    Many(Vec<Step>),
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
    palette: Palette,
    /// Style of links drawn next: the armed connector, an arrow at first (CR-009).
    default_style: alp_dac::LinkStyle,
    next_id: u64,
    dark: bool,
    /// The block and typing burst of the last Code-tab edit, so one burst is one undo step.
    last_typing: Option<(String, u64)>,
    /// The item and gesture of the last style edit, so dragging a colour is one undo step.
    last_style: Option<(String, u64)>,
}

/// Default size of a new free shape or group.
fn default_size(content: &Content) -> (f64, f64) {
    match content {
        Content::Shape { shape, .. } => match shape {
            ShapeKind::Box => (120.0, 60.0),
            ShapeKind::Ellipse => (130.0, 70.0),
            ShapeKind::Note => (170.0, 80.0),
            ShapeKind::Text => (140.0, 30.0),
        },
        Content::Group { .. } => (320.0, 220.0),
        Content::Block { .. } => (0.0, 0.0),
    }
}

/// `(item id, name message key, shape)`.
const SHAPE_ITEMS: [(&str, &str, ShapeKind); 4] = [
    ("shape:box", "composite-item-box", ShapeKind::Box),
    (
        "shape:ellipse",
        "composite-item-ellipse",
        ShapeKind::Ellipse,
    ),
    ("shape:note", "composite-item-note", ShapeKind::Note),
    ("shape:text", "composite-item-text", ShapeKind::Text),
];

fn palette_item(id: String, name: &str, hint: &str) -> PaletteItem {
    PaletteItem {
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: String::new(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("item"),
            props: Vec::new(),
        },
    }
}

/// The prefix of the id of a connector palette item (`connector:arrow`).
pub const CONNECTOR_PREFIX: &str = "connector:";

/// How many leading sections of [`composite_palette`] are pinned above the scrolling ones.
pub const PINNED_SECTIONS: usize = 1;

/// The pinned Connectors section: one item per [`alp_dac::CONNECTOR_PRESETS`] entry.
fn connectors_section() -> PaletteSection {
    PaletteSection {
        title: tr("composite-palette-connectors"),
        items: alp_dac::CONNECTOR_PRESETS
            .iter()
            .map(|(id, _)| PaletteItem {
                id: format!("{CONNECTOR_PREFIX}{id}"),
                name: tr(&format!("composite-connector-{id}")),
                aliases: vec!["connector".into(), "edge".into(), "link".into()],
                syntax_hint: tr("composite-hint-connector"),
                icon_shape: String::new(),
                action: PaletteAction::EdgeStyle { props: Vec::new() },
            })
            .collect(),
    }
}

/// The palette of an `.alpdiag` canvas: the pinned connectors, free shapes, then one section per
/// diagram category with every diagram type that can be embedded as a live block.
pub fn composite_palette() -> Palette {
    let mut sections = vec![
        connectors_section(),
        PaletteSection {
            title: tr("composite-palette-shapes"),
            items: SHAPE_ITEMS
                .iter()
                .map(|(id, key, _)| {
                    palette_item((*id).into(), &tr(key), &tr("composite-hint-free-shape"))
                })
                .chain([palette_item(
                    "group".into(),
                    &tr("composite-item-group"),
                    &tr("composite-hint-group"),
                )])
                .collect(),
        },
    ];
    for cat in alp_core::GalleryCategory::ALL {
        let items: Vec<PaletteItem> = alp_sync::convert::switchable_kinds()
            .iter()
            .filter(|k| k.category() == cat && !k.templates().is_empty())
            .map(|k| {
                palette_item(
                    format!("block:{}", k.id().as_str()),
                    k.display_name(),
                    &tr("composite-hint-block"),
                )
            })
            .collect();
        if !items.is_empty() {
            sections.push(PaletteSection {
                title: tr_args("composite-palette-blocks", &[("category", cat.label())]),
                items,
            });
        }
    }
    // Cloud icons, one nested section per vendor category.
    let registry = alp_icons::registry();
    for (prefix, vendor) in [("aws", "AWS"), ("azure", "Azure"), ("gcp", "Google Cloud")] {
        for (category, codes) in registry.categories(prefix) {
            let category = if category.is_empty() {
                tr("composite-palette-general")
            } else {
                category
            };
            let items: Vec<PaletteItem> = codes
                .into_iter()
                .map(|code| {
                    let name = registry
                        .meta(&code)
                        .map_or_else(|| code.clone(), |m| m.name.clone());
                    palette_item(format!("icon:{code}"), &name, &code)
                })
                .collect();
            if !items.is_empty() {
                sections.push(PaletteSection {
                    title: format!(
                        "{}{}{category}",
                        tr_args("composite-palette-icons", &[("vendor", vendor)]),
                        alp_core::PARENT_SEP
                    ),
                    items,
                });
            }
        }
    }
    Palette { sections }
}

/// A straight route from the border of `a` to the border of `b`, along the line between their
/// centres.
fn border_route(a: Rect, b: Rect) -> Vec<Point> {
    fn border(r: Rect, toward: Point) -> Point {
        let c = r.center();
        let d = toward - c;
        let (hw, hh) = (r.width() / 2.0, r.height() / 2.0);
        let tx = if d.x.abs() > f64::EPSILON {
            hw / d.x.abs()
        } else {
            f64::INFINITY
        };
        let ty = if d.y.abs() > f64::EPSILON {
            hh / d.y.abs()
        } else {
            f64::INFINITY
        };
        let t = tx.min(ty);
        if t.is_finite() && t < 1.0 {
            c + d * t
        } else {
            c
        }
    }
    let (ca, cb) = (a.center(), b.center());
    vec![border(a, cb), border(b, ca)]
}

/// One end of a link: an item's rectangle, or a free point.
#[derive(Clone, Copy)]
enum LinkEnd {
    Rect(Rect),
    Point(Point),
}

/// The route of a link: from the border of a shape (or a free point) to the other end, straight
/// or a smooth curve.
fn link_route(a: LinkEnd, b: LinkEnd, curved: bool) -> Vec<Point> {
    let straight = match (a, b) {
        (LinkEnd::Rect(ra), LinkEnd::Rect(rb)) => border_route(ra, rb),
        (LinkEnd::Rect(ra), LinkEnd::Point(p)) => {
            let r = border_route(ra, Rect::from_points(p, p));
            vec![r[0], p]
        }
        (LinkEnd::Point(p), LinkEnd::Rect(rb)) => {
            let r = border_route(Rect::from_points(p, p), rb);
            vec![p, r[1]]
        }
        (LinkEnd::Point(p), LinkEnd::Point(q)) => vec![p, q],
    };
    if curved {
        alp_render::edge::curved_route(straight[0], straight[1], 24)
    } else {
        straight
    }
}

fn to_rect(r: alp_dac::Rect) -> Rect {
    Rect::new(r.x, r.y, r.x + r.w, r.y + r.h)
}

fn rect_ok(r: alp_dac::Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0
}

/// Top-left corners of a graph's nodes: columns by longest path from the sources (rows for
/// `LR`/`RL`), in source order within a column.
fn import_layout(g: &alp_core::ImportGraph) -> Vec<(f64, f64)> {
    let n = g.nodes.len();
    let mut layer = vec![0usize; n];
    for _ in 0..n.min(200) {
        let mut moved = false;
        for e in &g.edges {
            if e.from != e.to
                && e.from < n
                && e.to < n
                && layer[e.to] <= layer[e.from]
                && layer[e.from] + 1 < n
            {
                layer[e.to] = layer[e.from] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let mut seen: HashMap<usize, usize> = HashMap::new();
    let horizontal = matches!(g.rankdir.as_str(), "LR" | "RL");
    (0..n)
        .map(|i| {
            let slot = seen.entry(layer[i]).or_insert(0);
            let along = *slot as f64;
            *slot += 1;
            let (l, o) = (layer[i] as f64, along);
            if horizontal {
                (l * 190.0, o * 110.0)
            } else {
                (o * 190.0, l * 110.0)
            }
        })
        .collect()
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
            palette: composite_palette(),
            default_style: alp_dac::LinkStyle::preset("arrow").unwrap_or_default(),
            next_id: 1,
            dark: false,
            last_typing: None,
            last_style: None,
        };
        this.rebuild();
        this
    }

    /// Use the dark artwork of icons. Redraws when it changes.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// The document as stored, block text included.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The Mermaid body of the block at item `index` (what the Code tab shows).
    pub fn block_source(&self, index: usize) -> Option<&str> {
        let b = self.blocks.iter().find(|b| b.item == index)?;
        Some(b.editor.source())
    }

    /// The kind and item id of the block at `index`.
    pub fn block_label(&self, index: usize) -> Option<(&str, &str)> {
        let b = self.blocks.iter().find(|b| b.item == index)?;
        Some((b.kind.as_str(), b.id.as_str()))
    }

    /// The block's diagnostics and its diagram type, for the Code tab.
    pub fn block_analysis(
        &self,
        index: usize,
    ) -> (
        Vec<alp_mermaid_common::Diagnostic>,
        Option<&'static dyn alp_core::DiagramKind>,
    ) {
        let Some(b) = self.blocks.iter().find(|b| b.item == index) else {
            return (Vec::new(), None);
        };
        (
            b.editor.engine.analysis().diagnostics.clone(),
            alp_sync::convert::kind_named(&b.kind),
        )
    }

    /// One line per problem the block's own analysis reports, errors first.
    pub fn block_problems(&self, index: usize) -> Vec<String> {
        let Some(b) = self.blocks.iter().find(|b| b.item == index) else {
            return Vec::new();
        };
        let mut out: Vec<(bool, String)> = b
            .editor
            .engine
            .analysis()
            .diagnostics
            .iter()
            .map(|d| {
                let error = d.severity == alp_mermaid_common::Severity::Error;
                (!error, d.message.clone())
            })
            .collect();
        out.sort_by_key(|(warn, _)| *warn);
        out.into_iter().map(|(_, m)| m).collect()
    }

    /// Replace the text of the block at `index` (the Code tab). One typing `burst` is one undo
    /// step. Returns whether anything changed. Invalid text is kept: the block shows its last
    /// valid drawing and reports the problem.
    pub fn set_block_source(&mut self, index: usize, text: &str, burst: u64) -> bool {
        let Some(bi) = self.block_index(index) else {
            return false;
        };
        let id = self.blocks[bi].id.clone();
        let editor = &mut self.blocks[bi].editor;
        if editor.source() == text {
            return false;
        }
        editor.set_source(text, alp_sync::SourceChange::Typing { burst });
        self.sync_text(&id);
        if self.last_typing.as_ref() != Some(&(id.clone(), burst)) {
            self.redo.clear();
            self.undo.push(Step::Block {
                id: id.clone(),
                redo: false,
            });
            self.last_typing = Some((id, burst));
        }
        self.changed();
        true
    }

    /// Every block as `(item id, kind, whole file text with its layout block)`, for exporting
    /// one Mermaid file per block.
    pub fn block_files(&self) -> Vec<(String, String, String)> {
        self.blocks
            .iter()
            .map(|b| (b.id.clone(), b.kind.clone(), b.editor.save_text()))
            .collect()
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
        self.last_typing = None;
        self.last_style = None;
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
            Step::LinkRestore(links) => {
                let ids = links.iter().map(|(_, l)| l.id.clone()).collect();
                for (index, link) in links {
                    self.doc.links.insert(index.min(self.doc.links.len()), link);
                }
                Step::LinkRemove(ids)
            }
            Step::LinkRemove(ids) => {
                let set: HashSet<String> = ids.into_iter().collect();
                Step::LinkRestore(self.take_links(&set))
            }
            Step::ItemSet(item) => {
                let old = match self.doc.items.iter_mut().find(|i| i.id == item.id) {
                    Some(slot) => std::mem::replace(slot, item),
                    None => item,
                };
                Step::ItemSet(old)
            }
            Step::LinkSet(link) => {
                let old = match self.doc.links.iter_mut().find(|l| l.id == link.id) {
                    Some(slot) => std::mem::replace(slot, link),
                    None => link,
                };
                Step::LinkSet(old)
            }
            Step::Many(steps) => {
                let mut inverse: Vec<Step> = steps.into_iter().map(|s| self.run(s)).collect();
                inverse.reverse();
                Step::Many(inverse)
            }
        }
    }

    /// Replace the Python-subset part of the canvas (boxes, ellipses and groups) with the graph
    /// `g` read from pasted Python (spec §9.9). Notes, text, blocks and what they sit in stay.
    /// One undo step. Returns why nothing was drawn, if so.
    pub fn redraw_from_graph(&mut self, g: &alp_core::ImportGraph) -> Result<(), String> {
        let is_kept = |c: &Content| {
            matches!(
                c,
                Content::Block { .. }
                    | Content::Shape {
                        shape: ShapeKind::Note | ShapeKind::Text,
                        ..
                    }
            )
        };
        // Groups that hold something kept stay with it.
        let mut protected: HashSet<String> = HashSet::new();
        for item in self.doc.items.iter().filter(|i| is_kept(&i.content)) {
            let mut up = item.parent.clone();
            while let Some(pid) = up {
                if !protected.insert(pid.clone()) {
                    break;
                }
                up = self
                    .doc
                    .items
                    .iter()
                    .find(|i| i.id == pid)
                    .and_then(|i| i.parent.clone());
            }
        }
        let remove: HashSet<String> = self
            .doc
            .items
            .iter()
            .filter(|i| !is_kept(&i.content) && !protected.contains(&i.id))
            .map(|i| i.id.clone())
            .collect();
        let kept = self.doc.items.len() - remove.len();
        if kept + g.nodes.len() + g.groups.len() > alp_dac::MAX_ITEMS {
            return Err(tr("paste-cannot-draw"));
        }
        // Lay the graph out below what stays.
        let top = self
            .doc
            .items
            .iter()
            .filter(|i| !remove.contains(&i.id))
            .map(|i| i.rect.y + i.rect.h)
            .fold(f64::NEG_INFINITY, f64::max);
        let top = if top.is_finite() { top + 80.0 } else { 0.0 };
        let layout = import_layout(g);

        let removed = self.remove_items(&remove);
        let mut group_ids = Vec::new();
        for gr in &g.groups {
            let id = self.fresh_id();
            group_ids.push(id.clone());
            self.doc.items.push(Item {
                id,
                parent: gr.parent.and_then(|p| group_ids.get(p).cloned()),
                rect: alp_dac::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0,
                },
                z: 0,
                style: None,
                content: Content::Group {
                    label: gr.label.clone(),
                },
            });
        }
        let mut new_items: Vec<String> = group_ids.clone();
        let mut node_ids = Vec::new();
        for (n, rect) in g.nodes.iter().zip(&layout) {
            let id = self.fresh_id();
            node_ids.push(id.clone());
            new_items.push(id.clone());
            let icon = n.icon.clone();
            let (w, h) = if icon.is_some() {
                (110.0, 100.0)
            } else {
                (120.0, 60.0)
            };
            self.doc.items.push(Item {
                id,
                parent: n.parent.and_then(|p| group_ids.get(p).cloned()),
                rect: alp_dac::Rect {
                    x: rect.0,
                    y: top + rect.1,
                    w,
                    h,
                },
                z: 0,
                style: icon.map(|icon| alp_dac::Style {
                    icon: Some(icon),
                    ..alp_dac::Style::default()
                }),
                content: Content::Shape {
                    shape: if n.ellipse {
                        ShapeKind::Ellipse
                    } else {
                        ShapeKind::Box
                    },
                    label: n.label.clone(),
                },
            });
        }
        // Each group is the box around what it holds (children first).
        for gi in (0..g.groups.len()).rev() {
            let gid = &group_ids[gi];
            let mut bounds: Option<(f64, f64, f64, f64)> = None;
            for item in self
                .doc
                .items
                .iter()
                .filter(|i| i.parent.as_deref() == Some(gid.as_str()))
            {
                let r = item.rect;
                bounds = Some(match bounds {
                    None => (r.x, r.y, r.x + r.w, r.y + r.h),
                    Some((x0, y0, x1, y1)) => (
                        x0.min(r.x),
                        y0.min(r.y),
                        x1.max(r.x + r.w),
                        y1.max(r.y + r.h),
                    ),
                });
            }
            let (x0, y0, x1, y1) = bounds.unwrap_or((0.0, top, 160.0, top + 100.0));
            if let Some(item) = self.doc.items.iter_mut().find(|i| &i.id == gid) {
                item.rect = alp_dac::Rect {
                    x: x0 - 24.0,
                    y: y0 - 40.0,
                    w: x1 - x0 + 48.0,
                    h: y1 - y0 + 64.0,
                };
            }
        }
        let mut new_links = Vec::new();
        for e in &g.edges {
            let (Some(a), Some(b)) = (node_ids.get(e.from), node_ids.get(e.to)) else {
                continue;
            };
            if self.doc.links.len() >= alp_dac::MAX_LINKS {
                break;
            }
            let id = self.fresh_id();
            new_links.push(id.clone());
            self.doc.links.push(Link {
                id,
                from: alp_dac::Endpoint::Item {
                    item: a.clone(),
                    element: None,
                },
                to: alp_dac::Endpoint::Item {
                    item: b.clone(),
                    element: None,
                },
                label: e.label.clone(),
                directed: e.directed,
                style: None,
            });
        }
        let step = Step::Many(vec![
            Step::LinkRemove(new_links),
            Step::Remove(new_items),
            Step::Restore(removed),
        ]);
        if let Err(e) = alp_dac::validate(&self.doc) {
            // Put everything back as it was.
            let _ = self.run(step);
            self.changed();
            return Err(e.to_string());
        }
        self.record(step);
        self.changed();
        Ok(())
    }

    fn take_links(&mut self, ids: &HashSet<String>) -> Vec<(usize, Link)> {
        let mut taken = Vec::new();
        let links = std::mem::take(&mut self.doc.links);
        for (index, link) in links.into_iter().enumerate() {
            if ids.contains(&link.id) {
                taken.push((index, link));
            } else {
                self.doc.links.push(link);
            }
        }
        taken
    }

    /// The canvas id an endpoint resolves to: the item, or the element of a block it names.
    /// A named element that no longer exists falls back to the block itself.
    fn endpoint_id(&self, end: &alp_dac::Endpoint) -> Option<ElementId> {
        let alp_dac::Endpoint::Item { item, element } = end else {
            return None;
        };
        let index = self.index_of(item)?;
        let local = element.as_ref().and_then(|key| {
            let block = self.blocks.iter().find(|b| b.item == index)?;
            block
                .editor
                .engine
                .elements()
                .iter()
                .find(|e| &e.layout_key == key)
                .map(|e| e.id.0)
        });
        Some(composite_id(index, local.unwrap_or(0)))
    }

    /// The canvas id (none for a free point) and the geometry of one link end, or `None` when
    /// its item or rectangle is missing.
    fn link_end(
        &self,
        end: &alp_dac::Endpoint,
        rect_of: impl Fn(ElementId) -> Option<Rect>,
    ) -> Option<(Option<ElementId>, LinkEnd)> {
        match end {
            alp_dac::Endpoint::Point { x, y } => Some((None, LinkEnd::Point(Point::new(*x, *y)))),
            alp_dac::Endpoint::Item { .. } => {
                let id = self.endpoint_id(end)?;
                Some((Some(id), LinkEnd::Rect(rect_of(id)?)))
            }
        }
    }

    /// The endpoint that names canvas element `id`.
    fn endpoint_for(&self, id: ElementId) -> Option<alp_dac::Endpoint> {
        let (index, local) = split_id(id)?;
        let item = self.doc.items.get(index)?;
        let element = if local == 0 {
            None
        } else {
            let block = self.blocks.iter().find(|b| b.item == index)?;
            let key = block
                .editor
                .engine
                .element(ElementId(local))
                .map(|e| e.layout_key.clone())?;
            Some(key)
        };
        Some(alp_dac::Endpoint::Item {
            item: item.id.clone(),
            element,
        })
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
            CanvasAction::AddFromPalette { item, at, parent } => self.add_item(item, *at, *parent),
            CanvasAction::SetDefaultEdgeFromPalette(item) => {
                if let Some(style) = item
                    .strip_prefix(CONNECTOR_PREFIX)
                    .and_then(alp_dac::LinkStyle::preset)
                {
                    self.default_style = style;
                }
                false
            }
            CanvasAction::AddDraftEdge {
                from,
                to,
                points,
                style_item,
                ..
            } => self.add_drawn_link(*from, *to, points, style_item),
            CanvasAction::Undo => self.undo_no_rebuild(),
            CanvasAction::Redo => self.redo_no_rebuild(),
            CanvasAction::SetRects(rects) => self.set_rects(rects),
            CanvasAction::Delete(ids) => self.delete(ids),
            CanvasAction::EditLabel { id, text } if link_index(*id).is_some() => {
                self.set_link_label(*id, text)
            }
            CanvasAction::Reconnect { edge, end, to } if link_index(*edge).is_some() => {
                self.reconnect_link(*edge, *end, *to)
            }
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
                (Some((a, _)), Some((b, _))) if a != b => self.add_link(*from, *to),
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

    fn add_link(&mut self, from: ElementId, to: ElementId) -> bool {
        let (Some(a), Some(b)) = (self.endpoint_for(from), self.endpoint_for(to)) else {
            return false;
        };
        self.push_link(a, b)
    }

    /// A link in the current default style: one undo step.
    fn push_link(&mut self, from: alp_dac::Endpoint, to: alp_dac::Endpoint) -> bool {
        if self.doc.links.len() >= alp_dac::MAX_LINKS {
            return false;
        }
        let id = self.fresh_id();
        let style = self.default_style;
        self.doc.links.push(Link {
            id: id.clone(),
            from,
            to,
            label: String::new(),
            directed: style.end_arrow,
            style: Some(style),
        });
        self.record(Step::LinkRemove(vec![id]));
        true
    }

    /// A connector drawn by dragging with an armed style: each end sits on a shape when it
    /// snapped to one, else at its free point.
    fn add_drawn_link(
        &mut self,
        from: Option<ElementId>,
        to: Option<ElementId>,
        points: &[Point],
        style_item: &str,
    ) -> bool {
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return false;
        };
        let end = |id: Option<ElementId>, p: &Point| match id {
            Some(id) => self.endpoint_for(id),
            None => Some(alp_dac::Endpoint::Point { x: p.x, y: p.y }),
        };
        let (Some(a), Some(b)) = (end(from, first), end(to, last)) else {
            return false;
        };
        if let Some(style) = style_item
            .strip_prefix(CONNECTOR_PREFIX)
            .and_then(alp_dac::LinkStyle::preset)
        {
            self.default_style = style;
        }
        self.push_link(a, b)
    }

    fn set_link_label(&mut self, edge: ElementId, text: &str) -> bool {
        let Some(link) = link_index(edge).and_then(|i| self.doc.links.get(i)) else {
            return false;
        };
        if link.label == text {
            return false;
        }
        let old = link.clone();
        let mut new = old.clone();
        new.label = text.to_owned();
        let i = link_index(edge).expect("checked");
        self.doc.links[i] = new;
        self.record(Step::LinkSet(old));
        true
    }

    fn reconnect_link(&mut self, edge: ElementId, end: alp_canvas::EdgeEnd, to: ElementId) -> bool {
        let Some(i) = link_index(edge).filter(|i| *i < self.doc.links.len()) else {
            return false;
        };
        let Some(target) = self.endpoint_for(to) else {
            return false;
        };
        let old = self.doc.links[i].clone();
        let mut new = old.clone();
        match end {
            alp_canvas::EdgeEnd::From => new.from = target,
            alp_canvas::EdgeEnd::To => new.to = target,
        }
        if new == old {
            return false;
        }
        self.doc.links[i] = new;
        self.record(Step::LinkSet(old));
        true
    }

    fn fresh_id(&mut self) -> String {
        loop {
            let id = format!("n{}", self.next_id);
            self.next_id += 1;
            if self.index_of(&id).is_none() && self.doc.links.iter().all(|l| l.id != id) {
                return id;
            }
        }
    }

    /// Add a free shape, group or block centred on `at`.
    fn add_item(&mut self, item: &str, at: Point, parent: Option<ElementId>) -> bool {
        let mut style = None;
        let content = if item == "group" {
            Content::Group {
                label: String::new(),
            }
        } else if let Some(shape) = SHAPE_ITEMS.iter().find(|(id, ..)| *id == item) {
            Content::Shape {
                shape: shape.2,
                label: if shape.2 == ShapeKind::Text {
                    tr("composite-item-text")
                } else {
                    String::new()
                },
            }
        } else if let Some(code) = item.strip_prefix("icon:") {
            style = Some(alp_dac::Style {
                icon: Some(code.to_owned()),
                ..alp_dac::Style::default()
            });
            Content::Shape {
                shape: ShapeKind::Box,
                label: alp_icons::registry()
                    .meta(code)
                    .map_or_else(String::new, |m| m.name.clone()),
            }
        } else if let Some(kind) = item.strip_prefix("block:") {
            let Some(template) = alp_sync::convert::kind_named(kind)
                .and_then(|k| k.templates().first().map(|t| t.source))
            else {
                return false;
            };
            Content::Block {
                kind: kind.to_owned(),
                text: template.to_owned(),
            }
        } else {
            return false;
        };
        if self.doc.items.len() >= alp_dac::MAX_ITEMS {
            return false;
        }
        let parent = parent
            .and_then(split_id)
            .and_then(|(i, _)| self.doc.items.get(i))
            .filter(|p| matches!(p.content, Content::Group { .. }))
            .map(|p| p.id.clone());
        let (w, h) = if style.is_some() {
            (110.0, 100.0)
        } else {
            default_size(&content)
        };
        let id = self.fresh_id();
        let rect = alp_dac::Rect {
            x: at.x - w / 2.0,
            y: at.y - h / 2.0,
            w,
            h,
        };
        let is_block = matches!(content, Content::Block { .. });
        let block_kind = match &content {
            Content::Block { kind, text } => Some((kind.clone(), text.clone())),
            _ => None,
        };
        self.doc.items.push(Item {
            id: id.clone(),
            parent,
            rect,
            z: 0,
            style,
            content,
        });
        if let (true, Some((kind, text))) = (is_block, block_kind) {
            let mut b = self.open_block(self.doc.items.len() - 1, &id, kind, &text);
            // A block has no size of its own: centre its content on the drop point.
            let content = b
                .editor
                .engine
                .geometry()
                .bounds()
                .unwrap_or(Rect::new(0.0, 0.0, 120.0, 40.0));
            let item = self.doc.items.last_mut().expect("just pushed");
            item.rect.x = at.x - content.width() / 2.0 - PAD;
            item.rect.y = at.y - content.height() / 2.0 - TITLE;
            b.anchor = Point::new(content.x0 - PAD, content.y0 - TITLE);
            self.blocks.push(b);
        }
        self.record(Step::Remove(vec![id]));
        true
    }

    fn open_block(&self, item: usize, id: &str, kind: String, text: &str) -> Block {
        let mut editor = Editor::build(text, self.measurer.clone(), false);
        editor.cache.refresh(&editor.engine);
        let content = editor
            .engine
            .geometry()
            .bounds()
            .unwrap_or(Rect::new(0.0, 0.0, 120.0, 40.0));
        Block {
            id: id.to_owned(),
            item,
            kind,
            editor,
            anchor: Point::new(content.x0 - PAD, content.y0 - TITLE),
            offset: Vec2::ZERO,
            frame: Rect::ZERO,
        }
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
        let links: HashSet<String> = ids
            .iter()
            .filter_map(|id| link_index(*id))
            .filter_map(|i| self.doc.links.get(i).map(|l| l.id.clone()))
            .collect();
        if !links.is_empty() {
            let taken = self.take_links(&links);
            if !taken.is_empty() {
                self.record(Step::LinkRestore(taken));
                changed = true;
            }
        }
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

    /// The item at `index`.
    pub fn item(&self, index: usize) -> Option<&Item> {
        self.doc.items.get(index)
    }

    /// Set the colours and icon of a shape or group (`None` clears the style). Returns whether
    /// anything changed.
    pub fn set_style(&mut self, index: usize, style: Option<alp_dac::Style>, gesture: u64) -> bool {
        let Some(item) = self.doc.items.get(index) else {
            return false;
        };
        if matches!(item.content, Content::Block { .. }) {
            return false;
        }
        let mut new = item.clone();
        new.style = style.filter(|s| *s != alp_dac::Style::default());
        if new.style == item.style || alp_dac::validate_item_style(&new).is_err() {
            return false;
        }
        let id = new.id.clone();
        let old = std::mem::replace(&mut self.doc.items[index], new);
        // Steps of one gesture (dragging a colour) share a single undo step.
        if self.last_style.as_ref() != Some(&(id.clone(), gesture)) {
            self.record(Step::ItemSet(old));
            self.last_style = Some((id, gesture));
        }
        self.changed();
        true
    }

    /// The link at `index`.
    pub fn link(&self, index: usize) -> Option<&Link> {
        self.doc.links.get(index)
    }

    /// Replace link `index` (same id) with `new`: label, arrow or direction. Returns whether
    /// anything changed.
    pub fn set_link(&mut self, index: usize, new: Link) -> bool {
        let Some(old) = self.doc.links.get(index) else {
            return false;
        };
        if *old == new || old.id != new.id {
            return false;
        }
        let old = std::mem::replace(&mut self.doc.links[index], new);
        if alp_dac::validate(&self.doc).is_err() {
            self.doc.links[index] = old;
            return false;
        }
        self.record(Step::LinkSet(old));
        self.changed();
        true
    }

    /// Lay the top-level items out in wrapped rows, keeping the contents of groups with their
    /// group. One undo step.
    pub fn arrange_items(&mut self) -> bool {
        const ROW_WIDTH: f64 = 1800.0;
        const GAP: f64 = 60.0;
        let size = |i: usize| {
            let item = &self.doc.items[i];
            match self.block_of(i) {
                Some(b) => (b.frame.width(), b.frame.height()),
                None => (item.rect.w, item.rect.h),
            }
        };
        let mut order: Vec<usize> = (0..self.doc.items.len())
            .filter(|i| self.doc.items[*i].parent.is_none())
            .collect();
        order.sort_by(|a, b| {
            let (ra, rb) = (&self.doc.items[*a].rect, &self.doc.items[*b].rect);
            ra.y.total_cmp(&rb.y).then(ra.x.total_cmp(&rb.x))
        });
        if order.is_empty() {
            return false;
        }
        let (mut x, mut y, mut row_h) = (0.0_f64, 0.0_f64, 0.0_f64);
        let mut moves: Vec<(usize, f64, f64)> = Vec::new();
        for i in order {
            let (w, h) = size(i);
            if x > 0.0 && x + w > ROW_WIDTH {
                x = 0.0;
                y += row_h + GAP;
                row_h = 0.0;
            }
            let r = &self.doc.items[i].rect;
            moves.push((i, x - r.x, y - r.y));
            x += w + GAP;
            row_h = row_h.max(h);
        }
        // Move each item and, recursively, what is inside it.
        let mut old = Vec::new();
        for (i, dx, dy) in moves {
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            let mut stack = vec![self.doc.items[i].id.clone()];
            while let Some(id) = stack.pop() {
                for item in &mut self.doc.items {
                    if item.id == id {
                        old.push((item.id.clone(), item.rect));
                        item.rect.x += dx;
                        item.rect.y += dy;
                    } else if item.parent.as_deref() == Some(id.as_str()) {
                        stack.push(item.id.clone());
                    }
                }
            }
        }
        if old.is_empty() {
            return false;
        }
        self.record(Step::Rects(old));
        self.changed();
        true
    }

    /// Re-run the automatic layout of the block at `index` (of the given inner elements, or all
    /// of them when `only` is empty). One undo step in that block.
    pub fn arrange_block(&mut self, index: usize, only: &[ElementId]) -> bool {
        let Some(bi) = self.block_index(index) else {
            return false;
        };
        let id = self.blocks[bi].id.clone();
        let editor = &mut self.blocks[bi].editor;
        let before = editor.engine.revision();
        editor.view.selection = only.to_vec();
        editor.auto_arrange();
        editor.view.selection.clear();
        if editor.engine.revision() == before {
            return false;
        }
        self.sync_text(&id);
        self.record(Step::Block { id, redo: false });
        self.changed();
        true
    }

    /// Set the label of a shape or group. Returns whether anything changed.
    pub fn set_item_label(&mut self, index: usize, text: &str) -> bool {
        if self.set_label(index, text) {
            self.changed();
            true
        } else {
            false
        }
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
        let rects: HashMap<ElementId, Rect> = containers
            .iter()
            .chain(&edges)
            .chain(&nodes)
            .map(|e| (e.id, e.rect))
            .collect();
        for (i, link) in self.doc.links.iter().enumerate() {
            let (Some((ia, ea)), Some((ib, eb))) = (
                self.link_end(&link.from, |id| rects.get(&id).copied()),
                self.link_end(&link.to, |id| rects.get(&id).copied()),
            ) else {
                continue;
            };
            let route = link_route(ea, eb, link.effective_style().curved);
            let mut el = element(
                link_id(i),
                Rect::from_points(route[0], route[route.len() - 1]),
                ElementClass::Edge,
                None,
                &link.label,
            );
            el.ends = ia.zip(ib);
            el.behaviour = ElementBehaviour::EDGE;
            self.routes.insert(el.id, route);
            edges.push(el);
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
        let it = &self.doc.items[item];
        let custom = |c: &Option<String>| {
            c.as_deref()
                .and_then(alp_dac::parse_colour)
                .map(|[r, g, b, a]| Color(r, g, b, a))
        };
        let (custom_fill, custom_stroke, icon) =
            it.style.as_ref().map_or((None, None, None), |s| {
                (custom(&s.fill), custom(&s.stroke), s.icon.clone())
            });
        let mut scene = Scene::new();
        let (path, fill, label) = match &it.content {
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
        let is_group = matches!(it.content, Content::Group { .. });
        let is_text = matches!(
            it.content,
            Content::Shape {
                shape: ShapeKind::Text,
                ..
            }
        );
        // An icon shape is the icon and its caption, with no box unless the user gave it colours.
        let bare_icon = icon.is_some() && custom_fill.is_none() && custom_stroke.is_none();
        if !bare_icon {
            let stroke = Stroke {
                color: custom_stroke.unwrap_or(t.node_stroke),
                width: t.stroke_width,
                dash: None,
            };
            scene.push(Prim::Path {
                path,
                fill: Some(custom_fill.unwrap_or(fill)),
                stroke: (!is_text || custom_stroke.is_some()).then_some(stroke),
            });
        }
        let mut label_at = rect.center();
        if let Some(code) = icon {
            let caption = if label.is_empty() { 4.0 } else { 22.0 };
            let side = (rect.height() - caption - 4.0)
                .min(rect.width() - 8.0)
                .max(16.0);
            let top = rect.y0 + 4.0;
            scene.push(Prim::Icon {
                code,
                rect: Rect::new(
                    rect.center().x - side / 2.0,
                    top,
                    rect.center().x + side / 2.0,
                    top + side,
                ),
                dark: self.dark,
                tint: t.text,
                plate: t.node_fill,
            });
            label_at = Point::new(rect.center().x, rect.y1 - 10.0);
        } else if is_group {
            label_at = Point::new(rect.center().x, rect.y0 + 12.0);
        }
        if lod == Lod::Full && !label.is_empty() {
            scene.push(Prim::Text {
                center: label_at,
                text: label.clone(),
                size: if label_at.y == rect.center().y {
                    14.0
                } else {
                    12.0
                },
                color: t.text,
                bold: is_group,
            });
        }
        scene
    }

    fn link_scene(&self, index: usize, preview: &HashMap<ElementId, Rect>, lod: Lod) -> Scene {
        use alp_render::edge::{edge_prims, Marker};
        let mut scene = Scene::new();
        let Some(link) = self.doc.links.get(index) else {
            return scene;
        };
        let rect_of = |id: ElementId| {
            preview
                .get(&id)
                .copied()
                .or_else(|| self.elements.iter().find(|e| e.id == id).map(|e| e.rect))
        };
        let (Some((_, ea)), Some((_, eb))) = (
            self.link_end(&link.from, rect_of),
            self.link_end(&link.to, rect_of),
        ) else {
            return scene;
        };
        let style = link.effective_style();
        let route = link_route(ea, eb, style.curved);
        let t = &self.theme;
        let stroke = Stroke {
            color: t.line,
            width: match style.line {
                alp_dac::LineType::Thick => t.edge_width * 2.5,
                _ => t.edge_width,
            },
            dash: match style.line {
                alp_dac::LineType::Dotted => Some((2.0, 4.0)),
                _ => None,
            },
        };
        let marker = |on: bool| if on { Marker::Arrow } else { Marker::None };
        scene.prims.extend(edge_prims(
            &route,
            stroke,
            marker(style.start_arrow),
            marker(style.end_arrow),
            0.0,
            t.label_bg,
        ));
        let (first, last) = (route[0], route[route.len() - 1]);
        let mid = route[route.len() / 2];
        if lod == Lod::Full && !link.label.is_empty() {
            scene.push(Prim::Text {
                center: if route.len() == 2 {
                    first.midpoint(last)
                } else {
                    mid
                },
                text: link.label.clone(),
                size: 12.0,
                color: t.text,
                bold: false,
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
            if item >= LINK_BASE {
                scene
                    .prims
                    .extend(doc.link_scene(item - LINK_BASE, preview, lod).prims);
                continue;
            }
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
        &self.doc.palette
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
    palette_panel: crate::palette::PalettePanel,
    thumbs: super::composite_thumbs::Thumbs,
    py_layouter: crate::python_highlight::PythonLayouter,
    /// Show the palette panel (left).
    pub show_palette: bool,
    /// Show the inspector panel (right).
    pub show_inspector: bool,
    code_block: Option<usize>,
    code_burst: u64,
    code_typing: bool,
    code: crate::code_editor::CodeEditor,
    /// A new value each time the pointer is up, so a drag is one gesture.
    gesture: u64,
    /// Label being typed in the inspector: item id and text.
    label_edit: Option<(String, String)>,
    /// The Python side: generated text and what the user made of it.
    python: Option<FhPython>,
    /// Pasted code that waits for the answer to the redraw dialog.
    pending: Option<FhPending>,
    preview: PythonPreview,
}

/// The Python text of a canvas: the program generated for `revision`, and the text shown, which
/// differs while the user has edited it.
struct FhPython {
    revision: u64,
    generated: String,
    text: String,
}

/// Pasted code that has not been answered yet.
enum FhPending {
    /// Mermaid pasted into a block's editor.
    Block {
        index: usize,
        text: String,
        review: crate::paste_dialog::Review,
    },
    /// Python pasted or applied on the Python side.
    Python {
        before: String,
        graph: alp_core::ImportGraph,
        review: crate::paste_dialog::Review,
    },
}

/// Whether a paste is big enough to ask about: a line break or at least 40 bytes more.
fn significant_paste(before: &str, after: &str) -> bool {
    after.len() >= before.len() + 40 || after.matches('\n').count() > before.matches('\n').count()
}

use crate::python_preview::PythonPreview;

impl CompositeView {
    /// Open `doc`, text measured with the fonts of `ctx`.
    pub fn new(ctx: &egui::Context, doc: Document) -> Self {
        let measurer = Arc::new(alp_canvas::EguiMeasurer::new(ctx));
        let mut view = alp_canvas::CanvasView::default();
        view.request_fit_all();
        Self {
            doc: CompositeDoc::new(doc, measurer),
            view,
            thumbs: super::composite_thumbs::Thumbs::default(),
            py_layouter: crate::python_highlight::PythonLayouter::default(),
            palette_panel: {
                // Dev switch for screenshots, like `ALPANA_TAB`.
                let mut panel = crate::palette::PalettePanel::new();
                if let Some(q) = std::env::var_os("ALPANA_PALETTE_SEARCH") {
                    panel.set_search(q.to_string_lossy().into_owned());
                }
                panel.set_pinned(PINNED_SECTIONS);
                panel
            },
            show_palette: true,
            show_inspector: true,
            code_block: None,
            code_burst: 0,
            code_typing: false,
            gesture: 0,
            label_edit: None,
            code: crate::code_editor::CodeEditor::new(("alpdiag-block", 0u8)),
            python: None,
            pending: None,
            preview: PythonPreview::default(),
        }
    }

    /// Auto-arrange: the selected block's contents, else all items of the canvas.
    pub fn arrange(&mut self) -> bool {
        let selected_inner: Vec<ElementId> = self
            .view
            .selection
            .iter()
            .filter_map(|id| split_id(*id))
            .filter(|(_, l)| *l != 0)
            .map(|(_, l)| ElementId(l))
            .collect();
        let changed = match self.selected_block() {
            Some(index) => {
                // Selecting the frame itself arranges the whole block.
                let only = if self
                    .view
                    .selection
                    .iter()
                    .any(|id| split_id(*id) == Some((index, 0)))
                {
                    Vec::new()
                } else {
                    selected_inner
                };
                self.doc.arrange_block(index, &only)
            }
            None => {
                let changed = self.doc.arrange_items();
                self.view.request_fit_all();
                changed
            }
        };
        changed
    }

    /// The single selected link, as an index into the document's links.
    fn selected_link(&self) -> Option<usize> {
        let [id] = self.view.selection[..] else {
            return None;
        };
        link_index(id).filter(|i| self.doc.link(*i).is_some())
    }

    /// The single selected shape or group, as an item index.
    fn selected_native(&self) -> Option<usize> {
        let [id] = self.view.selection[..] else {
            return None;
        };
        let (index, 0) = split_id(id)? else {
            return None;
        };
        let item = self.doc.item(index)?;
        (!matches!(item.content, Content::Block { .. })).then_some(index)
    }

    /// The panel for a selected link: label, arrow, reverse.
    fn link_inspector_ui(
        &mut self,
        ui: &mut egui::Ui,
        theme: &crate::theme::Theme,
        index: usize,
    ) -> bool {
        let Some(link) = self.doc.link(index).cloned() else {
            return false;
        };
        let mut changed = false;
        egui::Panel::right("alp_composite_inspector")
            .frame(crate::theme::chrome::dock_frame(theme))
            .show_separator_line(true)
            .resizable(true)
            .default_size(220.0)
            .size_range(180.0..=360.0)
            .show(ui, |ui| {
                ui.heading(tr("composite-link"));
                ui.add_space(6.0);
                if self
                    .label_edit
                    .as_ref()
                    .is_none_or(|(id, _)| *id != link.id)
                {
                    self.label_edit = Some((link.id.clone(), link.label.clone()));
                }
                let caption = ui.label(tr("composite-label"));
                if let Some((_, text)) = self.label_edit.as_mut() {
                    let response = ui.text_edit_singleline(text).labelled_by(caption.id);
                    if response.lost_focus() && *text != link.label {
                        let mut new = link.clone();
                        new.label = text.clone();
                        changed |= self.doc.set_link(index, new);
                    }
                }
                ui.add_space(8.0);
                let mut arrow = link.directed;
                if ui.checkbox(&mut arrow, tr("composite-arrow-end")).changed() {
                    let mut new = link.clone();
                    new.directed = arrow;
                    if let Some(st) = new.style.as_mut() {
                        st.end_arrow = arrow;
                    }
                    changed |= self.doc.set_link(index, new);
                }
                if ui.button(tr("composite-reverse")).clicked() {
                    let mut new = link.clone();
                    std::mem::swap(&mut new.from, &mut new.to);
                    if let Some(st) = new.style.as_mut() {
                        std::mem::swap(&mut st.start_arrow, &mut st.end_arrow);
                        new.directed = st.end_arrow;
                    }
                    changed |= self.doc.set_link(index, new);
                }
                if ui.button(tr("composite-delete-link")).clicked() {
                    let id = link_id(index);
                    changed |= self.doc.apply(&[CanvasAction::Delete(vec![id])]);
                    self.view.selection.clear();
                }
            });
        changed
    }

    /// The panel on the right for the selected shape or group: label, colours and icon.
    fn inspector_ui(&mut self, ui: &mut egui::Ui, theme: &crate::theme::Theme) -> bool {
        if !self.show_inspector {
            return false;
        }
        if let Some(link) = self.selected_link() {
            return self.link_inspector_ui(ui, theme, link);
        }
        let Some(index) = self.selected_native() else {
            self.label_edit = None;
            return false;
        };
        let Some(item) = self.doc.item(index).cloned() else {
            return false;
        };
        let mut changed = false;
        egui::Panel::right("alp_composite_inspector")
            .frame(crate::theme::chrome::dock_frame(theme))
            .show_separator_line(true)
            .resizable(true)
            .default_size(220.0)
            .size_range(180.0..=360.0)
            .show(ui, |ui| {
                let is_group = matches!(item.content, Content::Group { .. });
                ui.heading(if is_group {
                    tr("composite-item-group")
                } else {
                    tr("composite-shape")
                });
                ui.add_space(6.0);
                // Label: committed when the field loses focus, so typing is one undo step.
                let current = match &item.content {
                    Content::Shape { label, .. } | Content::Group { label } => label.clone(),
                    Content::Block { .. } => String::new(),
                };
                if self
                    .label_edit
                    .as_ref()
                    .is_none_or(|(id, _)| *id != item.id)
                {
                    self.label_edit = Some((item.id.clone(), current.clone()));
                }
                let caption = ui.label(tr("composite-label"));
                if let Some((_, text)) = self.label_edit.as_mut() {
                    let response = ui.text_edit_singleline(text).labelled_by(caption.id);
                    if response.lost_focus() && *text != current {
                        let text = text.clone();
                        changed |= self.doc.set_item_label(index, &text);
                    }
                }
                ui.add_space(8.0);
                let mut style = item.style.clone().unwrap_or_default();
                let before = style.clone();
                for (name, slot) in [
                    (tr("composite-fill"), &mut style.fill),
                    (tr("composite-outline"), &mut style.stroke),
                ] {
                    ui.horizontal(|ui| {
                        let mut on = slot.is_some();
                        if ui.checkbox(&mut on, name).changed() {
                            *slot = on.then(|| "#ffd966".to_owned());
                        }
                        if let Some(text) = slot.as_mut() {
                            let [r, g, b, a] = alp_dac::parse_colour(text).unwrap_or([255; 4]);
                            let mut rgba = [r, g, b, a];
                            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                                *text = if rgba[3] == 255 {
                                    format!("#{:02x}{:02x}{:02x}", rgba[0], rgba[1], rgba[2])
                                } else {
                                    format!(
                                        "#{:02x}{:02x}{:02x}{:02x}",
                                        rgba[0], rgba[1], rgba[2], rgba[3]
                                    )
                                };
                            }
                        }
                    });
                }
                if let Some(code) = style.icon.clone() {
                    ui.add_space(8.0);
                    ui.label(tr("composite-icon"));
                    ui.small(&code);
                    if ui.button(tr("composite-remove-icon")).clicked() {
                        style.icon = None;
                    }
                }
                if style != before {
                    changed |= self.doc.set_style(index, Some(style), self.gesture);
                }
            });
        changed
    }

    /// Whether the selection points into a Mermaid block.
    #[must_use]
    pub fn has_selected_block(&self) -> bool {
        self.selected_block().is_some()
    }

    /// The block the selection points into, as an item index.
    pub fn selected_block(&self) -> Option<usize> {
        self.view
            .selection
            .iter()
            .filter_map(|id| split_id(*id))
            .map(|(i, _)| i)
            .find(|i| self.doc.block_source(*i).is_some())
    }

    /// The Code tab: the Mermaid of the selected block, edited as plain text. Returns whether
    /// the document changed.
    pub fn code_ui(&mut self, ui: &mut egui::Ui, theme: &crate::theme::Theme) -> bool {
        let mut changed = self.paste_dialog(ui.ctx());
        let Some(index) = self.selected_block() else {
            self.python_ui(ui, theme);
            return changed;
        };
        let (kind, id) = self
            .doc
            .block_label(index)
            .map(|(k, i)| (k.to_owned(), i.to_owned()))
            .unwrap_or_default();
        if self.code_block != Some(index) {
            self.code_block = Some(index);
            self.code_burst += 1;
        }
        let mut text = match &self.pending {
            Some(FhPending::Block { index: i, text, .. }) if *i == index => text.clone(),
            _ => self.doc.block_source(index).unwrap_or_default().to_owned(),
        };
        ui.label(tr_args(
            "composite-block-title",
            &[("kind", &kind.to_string()), ("id", &id.to_string())],
        ));
        let (diagnostics, kind_impl) = self.doc.block_analysis(index);
        let keywords: Vec<&'static str> =
            kind_impl.map_or_else(Vec::new, |k| k.keywords().to_vec());
        let word_keywords = keywords.clone();
        let headers: Vec<&'static str> =
            kind_impl.map_or_else(Vec::new, |k| k.header_keywords().to_vec());
        let comment = if kind == "zenuml" {
            alp_mermaid_common::lex::LineComment::SlashSlash
        } else {
            alp_mermaid_common::lex::LineComment::Percent
        };
        let highlight = move |t: &str| {
            alp_mermaid_common::lex::highlight_all(
                t,
                &alp_mermaid_common::lex::LexConfig {
                    keywords: &keywords,
                    header_keywords: &headers,
                    line_comment: comment,
                },
            )
        };
        let color = |c: alp_mermaid_common::TokenClass| theme.syntax_color(c);
        let complete = |t: &str, at: usize| kind_impl.and_then(|k| k.complete(t, at));
        let hover = |t: &str, at: usize| kind_impl.and_then(|k| k.hover(t, at));
        let cx = crate::code_editor::CodeEditorCtx::new(&highlight, &color)
            .diagnostics(&diagnostics)
            .keywords(&word_keywords)
            .assist(Some(&complete), Some(&hover));
        let pasted = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        let before = (pasted && self.pending.is_none()).then(|| text.clone());
        let out = self.code.show(ui, &mut text, &cx);
        if before.is_some_and(|b| out.changed && significant_paste(&b, &text)) {
            // Ask before the pasted code reaches the canvas.
            let a = alp_sync::pipeline::analyze(&text);
            self.pending = Some(FhPending::Block {
                index,
                review: crate::paste_dialog::Review::Mermaid {
                    kind: a.kind_name.unwrap_or("Mermaid").to_owned(),
                    elements: a.model.as_ref().map_or(0, |m| m.elements().len()),
                    errors: a.errors(),
                },
                text,
            });
            return changed;
        }
        if self.pending.is_some() {
            return changed;
        }
        // A fix chosen from the ⌘. menu rewrites the block's source like typing does.
        let fixed = out.fix_chosen.and_then(|(d, f)| {
            let edits = &diagnostics.get(d)?.fixes.get(f)?.edits;
            alp_mermaid_common::apply_edits(&text, edits)
        });
        if let Some(new_text) = fixed {
            self.code_burst += 1;
            return self.doc.set_block_source(index, &new_text, self.code_burst);
        }
        if out.changed {
            self.code_typing = true;
        } else if self.code_typing && !ui.ctx().memory(|m| m.has_focus(self.code.id())) {
            self.code_typing = false;
            self.code_burst += 1;
        }
        changed |= out.changed && self.doc.set_block_source(index, &text, self.code_burst);
        changed
    }

    /// The redraw dialog for code pasted on the canvas side. Returns whether the document
    /// changed.
    fn paste_dialog(&mut self, ctx: &egui::Context) -> bool {
        use crate::paste_dialog::{show, Answer};
        let Some(pending) = self.pending.as_ref() else {
            return false;
        };
        let review = match pending {
            FhPending::Block { review, .. } | FhPending::Python { review, .. } => review,
        };
        let Some(answer) = show(ctx, review) else {
            return false;
        };
        let Some(pending) = self.pending.take() else {
            return false;
        };
        match (pending, answer) {
            (FhPending::Block { index, text, .. }, Answer::Redraw) => {
                self.code_burst += 1;
                self.doc.set_block_source(index, &text, self.code_burst)
            }
            (FhPending::Python { graph, before, .. }, Answer::Redraw) => {
                match self.doc.redraw_from_graph(&graph) {
                    Ok(()) => {
                        self.python = None;
                        true
                    }
                    Err(_) => {
                        if let Some(p) = self.python.as_mut() {
                            p.text = before;
                        }
                        false
                    }
                }
            }
            (FhPending::Python { before, .. }, Answer::Keep | Answer::Rollback) => {
                if let Some(p) = self.python.as_mut() {
                    p.text = before;
                }
                false
            }
            (FhPending::Block { .. }, Answer::Keep | Answer::Rollback) => false,
        }
    }

    /// Whether a preview render is still running (screenshots wait for it).
    pub fn preview_pending(&self) -> bool {
        self.preview.pending()
    }

    /// Start rendering the preview of the current document on a worker thread.
    fn start_preview(&mut self, revision: u64) {
        let document = self.doc.document().clone();
        self.preview.start(revision, move || {
            alp_dac::render::find_runtime()
                .and_then(|rt| alp_dac::render::render_png(&document, &rt))
        });
    }

    /// The preview: a button, and on the right the last rendered image.
    fn preview_ui(&mut self, ui: &mut egui::Ui, revision: u64) {
        if self.preview.controls(ui, revision) {
            self.start_preview(revision);
        }
        self.preview.image_panel(ui);
    }

    /// The Code tab with no block selected: the generated Diagrams (Python) code. It can be
    /// edited or pasted over; Python goes to the canvas only through the redraw dialog.
    fn python_ui(&mut self, ui: &mut egui::Ui, theme: &crate::theme::Theme) {
        let revision = self.doc.document().revision;
        let stale = self
            .python
            .as_ref()
            .is_none_or(|p| p.revision != revision && p.text == p.generated);
        if stale {
            let generated = match alp_dac::python::generate(self.doc.document()) {
                Ok(g) => {
                    let mut out = g.code;
                    if !g.skipped.is_empty() {
                        out.push_str("\n# Not part of the Diagrams subset (left out):\n");
                        for line in &g.skipped {
                            // Item ids are model text: keep the comment on one line.
                            let line: String = line.chars().filter(|c| !c.is_control()).collect();
                            out.push_str(&format!("#   {line}\n"));
                        }
                    }
                    out
                }
                Err(e) => format!("# Cannot generate: {e}\n"),
            };
            self.python = Some(FhPython {
                revision,
                text: generated.clone(),
                generated,
            });
        }
        self.preview_ui(ui, revision);
        let Some(mut pane) = self.python.take() else {
            return;
        };
        let edited = pane.text != pane.generated;
        let (mut apply, mut discard) = (false, false);
        if edited {
            ui.horizontal(|ui| {
                ui.label(tr("python-edited-banner"));
                apply = ui.button(tr("python-apply")).clicked();
                discard = ui.button(tr("python-discard")).clicked();
            });
        } else {
            ui.label(tr("composite-python-readonly"));
        }
        let pasted = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        let before = pasted.then(|| pane.text.clone());
        let mut asked: Option<String> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let r = crate::python_highlight::text_edit(
                ui,
                &mut pane.text,
                &mut self.py_layouter,
                theme,
            );
            if let Some(prev) = before.filter(|p| r.changed() && significant_paste(p, &pane.text)) {
                asked = Some(prev);
            }
        });
        if discard {
            pane.text.clone_from(&pane.generated);
        }
        if apply {
            asked = Some(pane.generated.clone());
        }
        let text = pane.text.clone();
        self.python = Some(pane);
        if let Some(before) = asked {
            self.pending = Some(match alp_sync::python_parse::parse(&text) {
                Ok(p) => FhPending::Python {
                    before,
                    review: crate::paste_dialog::Review::Python {
                        nodes: p.graph.nodes.len(),
                        groups: p.graph.groups.len(),
                        edges: p.graph.edges.len(),
                        ignored: p.ignored.iter().take(50).cloned().collect(),
                        ignored_total: p.ignored_total,
                        becomes_flowchart: false,
                        drops_foreign: 0,
                    },
                    graph: p.graph,
                },
                Err(e) => FhPending::Python {
                    before,
                    graph: alp_core::ImportGraph::default(),
                    review: crate::paste_dialog::Review::Error(match e {
                        alp_sync::python_parse::ParseError::TooLarge => tr("paste-error-too-large"),
                        alp_sync::python_parse::ParseError::NoGraph => tr("paste-error-no-graph"),
                    }),
                },
            });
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
        use crate::palette::PaletteEvent;
        let mut changed = false;
        self.doc.set_dark(theme.appearance.is_dark());
        if !ui.input(|i| i.pointer.any_down()) {
            self.gesture += 1;
        }
        self.palette_panel.set_armed(self.view.armed.clone());
        self.palette_panel
            .set_edge_style(self.view.armed_edge.as_ref().map(|e| e.item.clone()));
        changed |= self.inspector_ui(ui, theme);
        let mut events = Vec::new();
        if self.show_palette {
            egui::Panel::left("alp_composite_palette")
                .frame(crate::theme::chrome::dock_frame(theme))
                .show_separator_line(true)
                .resizable(true)
                .default_size(252.0)
                .size_range(180.0..=380.0)
                .show(ui, |ui| {
                    let palette = self.doc.palette.clone();
                    let dark = theme.appearance.is_dark();
                    let to_render = |c: egui::Color32| Color(c.r(), c.g(), c.b(), c.a());
                    let (tint, plate) =
                        (to_render(theme.text_primary()), to_render(theme.panel_bg()));
                    let thumbs = &self.thumbs;
                    let ctx = ui.ctx().clone();
                    let thumbnail = |item: &alp_core::PaletteItem| {
                        let Some(code) = item.id.strip_prefix("icon:") else {
                            return thumbs.scene(&ctx, item, dark);
                        };
                        let mut scene = Scene::new();
                        scene.push(Prim::Icon {
                            code: code.to_owned(),
                            rect: Rect::new(0.0, 0.0, 24.0, 24.0),
                            dark,
                            tint,
                            plate,
                        });
                        Some(scene)
                    };
                    events = self.palette_panel.show(ui, &palette, theme, &thumbnail);
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                self.view.colors = Some(super::ui::canvas_colors(theme));
                let controls = super::controls::Controls::new(
                    ui.available_rect_before_wrap(),
                    &self.doc.palette,
                    self.view.armed_edge.is_some(),
                );
                let actions = self
                    .view
                    .show_with_overlays(ui, &self.doc.source(), &controls.rects);
                events.extend(controls.show(ui, theme, &mut self.view));
                changed |= self.doc.apply(&actions);
            });
        for event in events {
            match event {
                PaletteEvent::Arm(id) => {
                    self.view.arm_edge(None);
                    self.view.armed = Some(id);
                }
                PaletteEvent::Disarm => self.view.armed = None,
                PaletteEvent::PlaceAtCentre(item) => {
                    self.view.armed = None;
                    let at = self.view.visible_centre();
                    changed |= self.doc.apply(&[CanvasAction::AddFromPalette {
                        item,
                        at,
                        parent: None,
                    }]);
                }
                PaletteEvent::EdgeStyle(id) => {
                    // A second click on the armed connector disarms it.
                    let was_armed = self.view.armed_edge.as_ref().is_some_and(|e| e.item == id);
                    let name = self
                        .doc
                        .palette
                        .sections
                        .iter()
                        .flat_map(|s| &s.items)
                        .find(|i| i.id == id)
                        .map(|i| i.name.clone());
                    let _ = self
                        .doc
                        .apply(&[CanvasAction::SetDefaultEdgeFromPalette(id.clone())]);
                    self.palette_panel.set_edge_style(Some(id.clone()));
                    if was_armed {
                        self.view.arm_edge(None);
                    } else if let Some(label) = name {
                        self.view.arm_edge(Some(alp_canvas::ArmedEdge {
                            item: id,
                            label,
                            props: Vec::new(),
                            dangling: true,
                        }));
                    }
                }
            }
        }
        changed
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
            style: None,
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
                style: None,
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
            style: None,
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

    #[test]
    fn palette_adds_shapes_groups_and_blocks_with_undo() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let add = |c: &mut CompositeDoc, item: &str, x: f64, y: f64| {
            c.apply(&[CanvasAction::AddFromPalette {
                item: item.into(),
                at: Point::new(x, y),
                parent: None,
            }])
        };
        assert!(add(&mut c, "shape:ellipse", 300.0, 500.0));
        assert!(add(&mut c, "group", 900.0, 500.0));
        assert!(add(&mut c, "block:gantt", 300.0, 800.0));
        assert!(!add(&mut c, "nonsense", 0.0, 0.0));
        assert!(alp_dac::validate(c.document()).is_ok());
        assert_eq!(c.document().items.len(), 5);
        let last = c.document().items.last().unwrap().id.clone();
        let frame = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == composite_id(4, 0))
            .unwrap()
            .rect;
        assert!((frame.center().x - 300.0).abs() < 1.0 && (frame.center().y - 800.0).abs() < 40.0);
        assert!(c.undo() && c.undo() && c.undo());
        assert_eq!(c.document().items.len(), 2);
        assert!(c.redo());
        assert_eq!(c.document().items.len(), 3);
        // Ids stay unique after undo and redo.
        assert!(c.document().items.iter().all(|i| i.id != last));
        assert!(add(&mut c, "shape:box", 0.0, 0.0));
        assert!(alp_dac::validate(c.document()).is_ok());
    }

    #[test]
    fn every_embeddable_kind_opens_as_a_block() {
        use alp_canvas::CanvasAction;
        let palette = composite_palette();
        let blocks: Vec<&str> = palette
            .sections
            .iter()
            .flat_map(|s| &s.items)
            .filter(|i| i.id.starts_with("block:"))
            .map(|i| i.id.as_str())
            .collect();
        assert!(blocks.len() >= 30, "{}", blocks.len());
        let mut c = CompositeDoc::new(
            Document {
                items: vec![],
                ..doc()
            },
            Arc::new(ApproxMeasurer),
        );
        for (n, id) in blocks.iter().enumerate() {
            let before = c.document().items.len();
            assert!(
                c.apply(&[CanvasAction::AddFromPalette {
                    item: (*id).into(),
                    at: Point::new(n as f64 * 50.0, 0.0),
                    parent: None,
                }]),
                "{id}"
            );
            assert_eq!(c.document().items.len(), before + 1);
            let frame = composite_id(before, 0);
            let els = c.source().elements().len();
            assert!(c.source().elements().iter().any(|e| e.id == frame), "{id}");
            assert!(els > 0);
        }
        assert!(alp_dac::validate(c.document()).is_ok());
        // The whole canvas draws and exports without panicking.
        let (scene, bounds) = c.export_scene().unwrap();
        assert!(!scene.is_empty() && bounds.width() > 0.0);
        let bytes = alp_dac::encode(c.document()).unwrap();
        assert!(matches!(
            alp_dac::decode(&bytes).unwrap(),
            alp_dac::OpenDocument::Editable(_)
        ));
    }

    #[test]
    fn connectors_are_pinned_first_and_cover_every_style() {
        let palette = composite_palette();
        assert_eq!(PINNED_SECTIONS, 1);
        let pinned = &palette.sections[0];
        assert_eq!(pinned.title, tr("composite-palette-connectors"));
        let ids: Vec<&str> = pinned.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "line",
                "arrow",
                "double-arrow",
                "dotted-line",
                "dotted-arrow",
                "thick-line",
                "thick-arrow",
                "curved-line",
                "curved-arrow"
            ]
            .map(|n| format!("{CONNECTOR_PREFIX}{n}"))
        );
        assert!(pinned
            .items
            .iter()
            .all(|i| matches!(i.action, PaletteAction::EdgeStyle { .. })));
        assert_ne!(palette.sections[1].title, pinned.title);
    }

    #[test]
    fn a_drawn_connector_keeps_its_style_arrowheads_and_one_undo_step() {
        use alp_canvas::CanvasAction;
        use alp_dac::{Endpoint, LineType};
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let note = composite_id(1, 0);
        assert!(c.apply(&[CanvasAction::AddDraftEdge {
            from: Some(note),
            to: None,
            points: vec![Point::new(10.0, 10.0), Point::new(300.0, 200.0)],
            style_item: format!("{CONNECTOR_PREFIX}thick-arrow"),
            label: String::new(),
            props: Vec::new(),
        }]));
        let link = c.document().links[0].clone();
        assert!(matches!(link.from, Endpoint::Item { .. }));
        assert_eq!(link.to, Endpoint::Point { x: 300.0, y: 200.0 });
        let style = link.effective_style();
        assert_eq!(style.line, LineType::Thick);
        assert!(style.end_arrow && !style.start_arrow && !style.curved);
        assert!(alp_dac::validate(c.document()).is_ok());
        // Drawn with an arrowhead: a line plus a marker.
        let scene = c.source().scene(&[link_id(0)], &HashMap::new(), Lod::Full);
        assert!(scene.prims.len() >= 2, "line and arrowhead");
        // A free end stays where it was drawn.
        let route = c.source().route(link_id(0)).unwrap().to_vec();
        assert_eq!(route.last().copied(), Some(Point::new(300.0, 200.0)));
        // One undo removes it, redo brings it back.
        assert!(c.apply(&[CanvasAction::Undo]));
        assert!(c.document().links.is_empty());
        assert!(c.apply(&[CanvasAction::Redo]));
        assert_eq!(c.document().links.len(), 1);
    }

    #[test]
    fn the_armed_style_is_used_for_connections_and_curves_are_smooth() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        assert!(!c.apply(&[CanvasAction::SetDefaultEdgeFromPalette(format!(
            "{CONNECTOR_PREFIX}double-arrow"
        ))]));
        let start = inner(&c, "Start");
        let note = composite_id(1, 0);
        assert!(c.apply(&[CanvasAction::Connect {
            from: start,
            to: note,
            at: Point::ZERO
        }]));
        let s = c.document().links[0].effective_style();
        assert!(s.start_arrow && s.end_arrow);
        assert!(c.apply(&[CanvasAction::AddDraftEdge {
            from: Some(start),
            to: Some(note),
            points: vec![Point::ZERO, Point::new(1.0, 1.0)],
            style_item: format!("{CONNECTOR_PREFIX}curved-arrow"),
            label: String::new(),
            props: Vec::new(),
        }]));
        let route = c.source().route(link_id(1)).unwrap().to_vec();
        assert!(route.len() > 4, "a curve is flattened to many points");
    }

    #[test]
    fn links_join_items_and_block_elements_and_follow_moves() {
        use alp_canvas::CanvasAction;
        use alp_dac::Endpoint;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let start = inner(&c, "Start");
        let note = composite_id(1, 0);
        assert!(c.apply(&[CanvasAction::Connect {
            from: start,
            to: note,
            at: Point::ZERO
        }]));
        let link = c.document().links[0].clone();
        assert_eq!(
            link.from,
            Endpoint::Item {
                item: "flow".into(),
                element: Some("A".into())
            }
        );
        assert_eq!(
            link.to,
            Endpoint::Item {
                item: "note".into(),
                element: None
            }
        );
        assert!(alp_dac::validate(c.document()).is_ok());
        let id = link_id(0);
        let src = c.source();
        let el = src.elements().iter().find(|e| e.id == id).unwrap();
        assert_eq!(el.ends, Some((start, note)));
        let route = src.route(id).unwrap().to_vec();
        assert_eq!(route.len(), 2);
        let note_rect = src.elements().iter().find(|e| e.id == note).unwrap().rect;
        assert!(note_rect.inflate(1.0, 1.0).contains(route[1]));
        let scene = src.scene(&[id], &HashMap::new(), Lod::Full);
        assert!(!scene.is_empty());

        // The link follows the note when it moves.
        let moved = note_rect + Vec2::new(0.0, 200.0);
        assert!(c.apply(&[CanvasAction::SetRects(vec![(note, moved)])]));
        let route2 = c.source().route(id).unwrap().to_vec();
        assert!(route2[1].y > route[1].y + 100.0);

        // Label edit, undo.
        assert!(c.apply(&[CanvasAction::EditLabel {
            id,
            text: "feeds".into()
        }]));
        assert_eq!(c.document().links[0].label, "feeds");
        let scene = c.source().scene(&[id], &HashMap::new(), Lod::Full);
        assert!(scene
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Text { text, .. } if text == "feeds")));
        assert!(c.undo());
        assert_eq!(c.document().links[0].label, "");

        // Renaming the block element's label does not break the link (the key is its id).
        assert!(c.apply(&[CanvasAction::EditLabel {
            id: start,
            text: "Begin".into()
        }]));
        assert_eq!(
            c.source()
                .elements()
                .iter()
                .find(|e| e.id == id)
                .unwrap()
                .ends
                .unwrap()
                .0,
            start
        );

        // Delete the link, undo restores it, deleting its target item removes it.
        assert!(c.apply(&[CanvasAction::Delete(vec![id])]));
        assert!(c.document().links.is_empty());
        assert!(c.undo());
        assert_eq!(c.document().links.len(), 1);
        assert!(c.apply(&[CanvasAction::Delete(vec![note])]));
        assert!(c.document().links.is_empty());
        assert!(c.undo());
        assert_eq!(c.document().links.len(), 1);
        assert!(alp_dac::validate(c.document()).is_ok());
    }

    #[test]
    fn a_link_to_a_missing_element_falls_back_to_its_block() {
        use alp_dac::{Endpoint, Link};
        let mut d = doc();
        d.links.push(Link {
            id: "l".into(),
            from: Endpoint::Item {
                item: "flow".into(),
                element: Some("GONE".into()),
            },
            to: Endpoint::Item {
                item: "note".into(),
                element: None,
            },
            label: String::new(),
            directed: false,
            style: None,
        });
        let c = CompositeDoc::new(d, Arc::new(ApproxMeasurer));
        let el = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == link_id(0))
            .unwrap()
            .clone();
        assert_eq!(el.ends.unwrap().0, composite_id(0, 0));
    }

    #[test]
    fn code_edits_replace_block_text_with_one_undo_per_burst() {
        use alp_dac::{Endpoint, Link};
        let mut d = doc();
        d.links.push(Link {
            id: "l".into(),
            from: Endpoint::Item {
                item: "flow".into(),
                element: Some("A".into()),
            },
            to: Endpoint::Item {
                item: "note".into(),
                element: None,
            },
            label: String::new(),
            directed: true,
            style: None,
        });
        let mut c = CompositeDoc::new(d, Arc::new(ApproxMeasurer));
        let start = inner(&c, "Start");
        let before = block_text(&c);
        assert_eq!(
            c.block_source(0).unwrap(),
            "flowchart TD\n    A[Start] --> B[End]\n"
        );

        // Typing: two edits in one burst, then one in another.
        assert!(c.set_block_source(
            0,
            "flowchart TD\n    A[Start] --> B[End]\n    B --> C[More]\n",
            1
        ));
        assert!(c.set_block_source(
            0,
            "flowchart TD\n    A[Start] --> B[End]\n    B --> C[More]\n    C --> D[Done]\n",
            1
        ));
        assert!(c.source().elements().iter().any(|e| e.label == "Done"));
        // The same element keeps its canvas id and the link still ends on it.
        assert_eq!(inner(&c, "Start"), start);
        assert_eq!(
            c.source()
                .elements()
                .iter()
                .find(|e| e.id == link_id(0))
                .unwrap()
                .ends
                .unwrap()
                .0,
            start
        );
        assert!(c.set_block_source(0, "flowchart TD\n    A[Start] --> B[End]\n", 2));
        assert!(alp_dac::validate(c.document()).is_ok());

        assert!(c.undo()); // burst 2
        assert!(c.source().elements().iter().any(|e| e.label == "Done"));
        assert!(c.undo()); // burst 1, both edits
        assert_eq!(block_text(&c), before);
        assert!(!c.can_undo());

        // Broken text is kept, reported, and leaves the last valid drawing.
        assert!(c.set_block_source(0, "flowchart TD\n    A[Start] -->\n", 3));
        assert!(!c.block_problems(0).is_empty());
        assert!(c.source().elements().iter().any(|e| e.label == "Start"));
        let files = c.block_files();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "flow");
    }

    #[test]
    fn png_previews_decode_in_every_colour_type() {
        for (ct, bytes_per_px) in [
            (png::ColorType::Rgba, 4usize),
            (png::ColorType::Rgb, 3),
            (png::ColorType::Grayscale, 1),
            (png::ColorType::GrayscaleAlpha, 2),
        ] {
            let mut out = Vec::new();
            {
                let mut enc = png::Encoder::new(&mut out, 3, 2);
                enc.set_color(ct);
                enc.set_depth(png::BitDepth::Eight);
                let mut w = enc.write_header().unwrap();
                w.write_image_data(&vec![200u8; 3 * 2 * bytes_per_px])
                    .unwrap();
            }
            let img = crate::python_preview::decode_png(&out).unwrap_or_else(|| panic!("{ct:?}"));
            assert_eq!(img.width() * img.height(), 6);
        }
        assert!(crate::python_preview::decode_png(b"not a png").is_none());
    }

    #[test]
    fn code_tab_draws_for_a_selected_block_and_for_the_python_view() {
        let ctx = egui::Context::default();
        let mut view = CompositeView::new(&ctx, doc());
        let theme = crate::theme::Theme::new(crate::theme::Appearance::Light);
        let frame = |view: &mut CompositeView| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                view.code_ui(ui, &theme);
            });
            out.textures_delta.clear();
        };
        // Nothing selected: the generated Python.
        frame(&mut view);
        assert!(view.python.is_some());
        // A block selected: its own code, with a kind that has keywords.
        view.view.selection = vec![composite_id(0, 0)];
        assert_eq!(view.selected_block(), Some(0));
        frame(&mut view);
        frame(&mut view);
        assert_eq!(view.code_block, Some(0));
    }

    #[test]
    fn icons_and_colours_draw_edit_and_undo() {
        use alp_canvas::CanvasAction;
        use alp_dac::Style;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        // The palette lists vendor icons by category.
        let palette = composite_palette();
        assert!(palette
            .sections
            .iter()
            .any(|s| s.title.starts_with("AWS icons")
                && s.items.iter().any(|i| i.id == "icon:aws:arch-amazon-ec2")));
        // Dropping one makes an icon shape named after the service.
        assert!(c.apply(&[CanvasAction::AddFromPalette {
            item: "icon:aws:arch-amazon-ec2".into(),
            at: Point::new(300.0, 600.0),
            parent: None,
        }]));
        let index = c.document().items.len() - 1;
        let item = &c.document().items[index];
        assert_eq!(
            item.style.as_ref().unwrap().icon.as_deref(),
            Some("aws:arch-amazon-ec2")
        );
        assert!(matches!(&item.content, Content::Shape { label, .. } if label.contains("EC2")));
        assert!(alp_dac::validate(c.document()).is_ok());
        let id = composite_id(index, 0);
        let drawn = |c: &CompositeDoc| c.source().scene(&[id], &HashMap::new(), Lod::Full);
        let scene = drawn(&c);
        assert!(scene
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Icon { code, .. } if code == "aws:arch-amazon-ec2")));
        assert!(
            !scene.prims.iter().any(|p| matches!(p, Prim::Path { .. })),
            "bare icon has no box"
        );

        // Colours bring the box back and are used as given.
        let style = Style {
            fill: Some("#102030".into()),
            stroke: Some("#a0b0c0".into()),
            icon: Some("aws:arch-amazon-ec2".into()),
        };
        assert!(c.set_style(index, Some(style.clone()), 1));
        let scene = drawn(&c);
        assert!(scene.prims.iter().any(|p| matches!(
            p,
            Prim::Path { fill: Some(Color(0x10, 0x20, 0x30, 255)), stroke: Some(st), .. } if st.color == Color(0xa0, 0xb0, 0xc0, 255)
        )));
        // A drag of the colour is one undo step; a new gesture is another.
        let mut s2 = style.clone();
        s2.fill = Some("#102031".into());
        assert!(c.set_style(index, Some(s2.clone()), 1));
        s2.fill = Some("#102032".into());
        assert!(c.set_style(index, Some(s2), 2));
        assert!(c.undo());
        assert_eq!(
            c.document().items[index]
                .style
                .as_ref()
                .unwrap()
                .fill
                .as_deref(),
            Some("#102031")
        );
        assert!(c.undo());
        // Both edits of gesture 1 undo together, back to the bare icon.
        assert_eq!(
            c.document().items[index].style,
            Some(Style {
                icon: Some("aws:arch-amazon-ec2".into()),
                ..Style::default()
            })
        );
        // Invalid styles and blocks are refused.
        assert!(!c.set_style(
            index,
            Some(Style {
                fill: Some("red".into()),
                ..Style::default()
            }),
            9
        ));
        assert!(!c.set_style(
            0,
            Some(Style {
                fill: Some("#ffffff".into()),
                ..Style::default()
            }),
            9
        ));
        // The Python for it uses the provider class.
        let py = alp_dac::python::generate(c.document()).unwrap().code;
        assert!(py.contains("diagrams_aws_compute_EC2("), "{py}");
        // Dark appearance asks for dark artwork.
        c.set_dark(true);
        assert!(drawn(&c)
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Icon { dark: true, .. })));
    }

    #[test]
    fn the_inspector_draws_for_a_selected_shape() {
        let ctx = egui::Context::default();
        let mut view = CompositeView::new(&ctx, doc());
        let theme = crate::theme::Theme::new(crate::theme::Appearance::Light);
        view.view.selection = vec![composite_id(1, 0)];
        assert_eq!(view.selected_native(), Some(1));
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                view.ui(ui, &theme);
            });
            out.textures_delta.clear();
        }
        // A block is not inspected.
        view.view.selection = vec![composite_id(0, 0)];
        assert_eq!(view.selected_native(), None);
    }

    #[test]
    fn arrange_lays_items_out_without_overlap_keeps_groups_whole_and_undoes() {
        let mut d = doc();
        // Everything piled on the origin, one note inside a group.
        for it in &mut d.items {
            it.rect.x = 0.0;
            it.rect.y = 0.0;
        }
        d.items.push(Item {
            id: "g".into(),
            parent: None,
            rect: alp_dac::Rect {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 120.0,
            },
            z: 0,
            style: None,
            content: Content::Group { label: "G".into() },
        });
        d.items.push(Item {
            id: "inner".into(),
            parent: Some("g".into()),
            rect: alp_dac::Rect {
                x: 20.0,
                y: 30.0,
                w: 50.0,
                h: 30.0,
            },
            z: 0,
            style: None,
            content: Content::Shape {
                shape: ShapeKind::Box,
                label: "in".into(),
            },
        });
        let mut c = CompositeDoc::new(d, Arc::new(ApproxMeasurer));
        assert!(c.arrange_items());
        let top: Vec<Rect> = c
            .source()
            .elements()
            .iter()
            .filter(|e| {
                split_id(e.id)
                    .is_some_and(|(i, l)| l == 0 && c.document().items[i].parent.is_none())
            })
            .map(|e| e.rect)
            .collect();
        assert_eq!(top.len(), 3);
        for (i, a) in top.iter().enumerate() {
            for b in &top[i + 1..] {
                assert!(a.intersect(*b).area() < 1.0, "{a:?} overlaps {b:?}");
            }
        }
        // The group's content moved with it.
        let g = &c.document().items[2];
        let inner = &c.document().items[3];
        assert_eq!(
            (inner.rect.x - g.rect.x, inner.rect.y - g.rect.y),
            (20.0, 30.0)
        );
        assert!(alp_dac::validate(c.document()).is_ok());
        assert!(!c.arrange_items(), "already arranged");
        assert!(c.undo());
        assert_eq!(c.document().items[2].rect.x, 0.0);
    }

    #[test]
    fn arranging_a_block_relays_out_only_that_block_and_undoes() {
        use alp_canvas::CanvasAction;
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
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
            r + Vec2::new(300.0, 200.0)
        )])]));
        let moved = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == start)
            .unwrap()
            .rect;
        assert!(c.arrange_block(0, &[]));
        let back = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == start)
            .unwrap()
            .rect;
        assert!((back.x0 - moved.x0).abs() > 50.0, "{moved:?} -> {back:?}");
        assert!(c.undo());
        let again = c
            .source()
            .elements()
            .iter()
            .find(|e| e.id == start)
            .unwrap()
            .rect;
        assert!((again.x0 - moved.x0).abs() < 1.0);
    }

    #[test]
    fn link_inspector_edits_label_arrow_and_direction_with_undo() {
        use alp_dac::{Endpoint, Link};
        let mut d = doc();
        d.links.push(Link {
            id: "l".into(),
            from: Endpoint::Item {
                item: "flow".into(),
                element: None,
            },
            to: Endpoint::Item {
                item: "note".into(),
                element: None,
            },
            label: String::new(),
            directed: true,
            style: None,
        });
        let mut c = CompositeDoc::new(d, Arc::new(ApproxMeasurer));
        let mut l = c.link(0).unwrap().clone();
        l.label = "feeds".into();
        l.directed = false;
        std::mem::swap(&mut l.from, &mut l.to);
        assert!(c.set_link(0, l.clone()));
        assert_eq!(c.link(0).unwrap(), &l);
        assert!(!c.set_link(0, l.clone()), "no change");
        let mut other_id = l.clone();
        other_id.id = "x".into();
        assert!(!c.set_link(0, other_id));
        let mut dangling = l;
        dangling.to = Endpoint::Item {
            item: "missing".into(),
            element: None,
        };
        assert!(!c.set_link(0, dangling), "invalid links are refused");
        assert!(c.undo());
        assert!(c.link(0).unwrap().directed && c.link(0).unwrap().label.is_empty());
    }

    /// `(role, label, value, values of the nodes that label it)`.
    type A11yNode = (
        egui::accesskit::Role,
        Option<String>,
        Option<String>,
        Vec<String>,
    );

    /// The accessibility nodes of one frame: `(role, label, value, labelled_by values)`.
    fn a11y_frame(
        ctx: &egui::Context,
        view: &mut CompositeView,
        theme: &crate::theme::Theme,
    ) -> Vec<A11yNode> {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            view.ui(ui, theme);
        });
        out.textures_delta.clear();
        let update = out
            .platform_output
            .accesskit_update
            .take()
            .expect("accesskit is on");
        let nodes: std::collections::HashMap<_, _> = update.nodes.into_iter().collect();
        nodes
            .values()
            .map(|n| {
                let by = n
                    .labelled_by()
                    .iter()
                    .filter_map(|id| nodes.get(id))
                    .filter_map(|l| l.value().map(str::to_owned))
                    .collect();
                (
                    n.role(),
                    n.label().map(str::to_owned),
                    n.value().map(str::to_owned),
                    by,
                )
            })
            .collect()
    }

    #[test]
    fn the_label_fields_of_the_side_panels_are_named_by_their_captions() {
        use alp_dac::{Endpoint, Link};
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let theme = crate::theme::Theme::new(crate::theme::Appearance::Light);
        let mut d = doc();
        d.links.push(Link {
            id: "l".into(),
            from: Endpoint::Item {
                item: "flow".into(),
                element: None,
            },
            to: Endpoint::Item {
                item: "note".into(),
                element: None,
            },
            label: String::new(),
            directed: true,
            style: None,
        });
        let mut view = CompositeView::new(&ctx, d);
        let named = |nodes: &[A11yNode]| {
            nodes.iter().any(|(role, _, _, by)| {
                matches!(
                    role,
                    egui::accesskit::Role::TextInput | egui::accesskit::Role::MultilineTextInput
                ) && by.iter().any(|v| v == "Label")
            })
        };
        // A link, then a shape: each side panel has a text field named by its "Label" caption.
        view.view.selection = vec![link_id(0)];
        let mut nodes = Vec::new();
        for _ in 0..3 {
            nodes = a11y_frame(&ctx, &mut view, &theme);
        }
        assert!(named(&nodes), "link panel: {nodes:?}");
        view.view.selection = vec![composite_id(1, 0)];
        for _ in 0..3 {
            nodes = a11y_frame(&ctx, &mut view, &theme);
        }
        assert!(named(&nodes), "shape panel: {nodes:?}");
    }

    #[test]
    fn the_view_arranges_and_inspects_links_without_panicking() {
        use alp_dac::{Endpoint, Link};
        let ctx = egui::Context::default();
        let mut d = doc();
        d.links.push(Link {
            id: "l".into(),
            from: Endpoint::Item {
                item: "flow".into(),
                element: None,
            },
            to: Endpoint::Item {
                item: "note".into(),
                element: None,
            },
            label: String::new(),
            directed: true,
            style: None,
        });
        let mut view = CompositeView::new(&ctx, d);
        let theme = crate::theme::Theme::new(crate::theme::Appearance::Light);
        view.view.selection = vec![link_id(0)];
        assert_eq!(view.selected_link(), Some(0));
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                view.ui(ui, &theme);
            });
            out.textures_delta.clear();
        }
        view.view.selection.clear();
        view.arrange();
        view.show_inspector = false;
        view.show_palette = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            view.ui(ui, &theme);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn the_preview_renders_in_the_background_and_shows_an_image() {
        if alp_dac::render::find_runtime().is_err() {
            eprintln!("SKIP: no Python with diagrams or no Graphviz");
            return;
        }
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/examples/mixed.alpdiag"
        ))
        .unwrap();
        let alp_dac::OpenDocument::Editable(example) = alp_dac::decode(&bytes).unwrap() else {
            panic!("example");
        };
        let ctx = egui::Context::default();
        let mut view = CompositeView::new(&ctx, example);
        let theme = crate::theme::Theme::new(crate::theme::Appearance::Light);
        let revision = view.doc.document().revision;
        view.start_preview(revision);
        assert!(view.preview.pending());
        let started = std::time::Instant::now();
        while view.preview.pending() {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                view.code_ui(ui, &theme);
            });
            out.textures_delta.clear();
            assert!(
                started.elapsed() < std::time::Duration::from_secs(60),
                "render timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            view.preview.message().is_none(),
            "{:?}",
            view.preview.message()
        );
        let [w, h] = view.preview.image_size().expect("image decoded");
        assert!(w > 50 && h > 50, "{w}x{h}");
        assert_eq!(view.preview.shown_revision(), Some(revision));
    }

    fn graph_of(py: &str) -> alp_core::ImportGraph {
        alp_sync::python_parse::parse(py).expect("parses").graph
    }

    #[test]
    fn redrawing_from_python_keeps_blocks_and_notes_and_is_one_undo_step() {
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let before = c.document().clone();
        let g = graph_of(
            "from diagrams import Diagram, Cluster, Edge\nfrom diagrams.generic.compute import Rack\n\
             with Diagram('d', direction='LR'):\n    with Cluster('Net'):\n        a = Rack('a')\n        b = Rack('b')\n    c = Rack('c')\n    a >> Edge(label='x') >> c\n    b >> c\n",
        );
        c.redraw_from_graph(&g).expect("drawn");
        let d = c.document();
        // The block and the note stay; 3 shapes, 1 group, 2 links are new.
        assert_eq!(d.items.len(), before.items.len() + 4);
        assert_eq!(d.links.len(), 2);
        assert!(d
            .items
            .iter()
            .any(|i| matches!(&i.content, Content::Group { label } if label == "Net")));
        assert!(alp_dac::validate(d).is_ok());
        assert!(c.undo(), "one step undoes it");
        assert_eq!(c.document().items, before.items);
        assert_eq!(c.document().links, before.links);
        assert!(c.redo());
        assert_eq!(c.document().items.len(), before.items.len() + 4);
    }

    #[test]
    fn a_second_redraw_replaces_the_first() {
        let mut c = CompositeDoc::new(doc(), Arc::new(ApproxMeasurer));
        let one = graph_of(
            "from graphviz import Digraph\ng = Digraph('d')\ng.edge('a', 'b')\ng.edge('b', 'c')\n",
        );
        c.redraw_from_graph(&one).expect("first");
        let python = alp_dac::python::generate(c.document()).unwrap().code;
        let parsed = graph_of(&python);
        c.redraw_from_graph(&parsed).expect("second");
        let again = alp_dac::python::generate(c.document()).unwrap().code;
        assert_eq!(python, again, "generated Python is a fixed point");
    }
}

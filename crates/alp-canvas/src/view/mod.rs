//! The interactive canvas widget: navigation, selection, move/resize, connecting, in-place
//! editing, palette drops and the minimap, for any diagram behind a [`CanvasSource`].
//!
//! All geometry decisions live in the pure modules (`camera`, `hit`, `snap`, `resize`, `edge`,
//! `handles`, `minimap`); this module maps egui input onto them. It never changes the document:
//! every finished gesture becomes a [`CanvasAction`] returned from [`CanvasView::show`].

mod a11y;
mod draw;
mod overlay;

use crate::camera::Camera;
use crate::edge;
use crate::handles::{self, Side};
use crate::hit::HitIndex;
use crate::quickadd;
use crate::resize::{group_selection, hit_handle, resize_rect, scale_all, Handle};
use crate::snap::{snap_move, snap_to_grid, Axis, Guide};
use crate::source::{
    ArmedEdge, CanvasAction, CanvasElement, CanvasSource, DragAxis, EdgeEnd, ElementClass,
    ResizeEdges,
};
use alp_core::{is_draft_edge_id, DraftEdge, ElementId};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Sense, Vec2 as EVec2};
use kurbo::{Point, Rect, Size, Vec2};
use std::collections::{HashMap, HashSet};

pub use draw::export_scene_svg as export_svg;

const GRID: f64 = 20.0;
const GUIDE_PX: f64 = 6.0;
const HANDLE_PX: f64 = 6.0;
const EDGE_TOL_PX: f64 = 6.0;
const EDGE_END_PX: f64 = 8.0;
const SNAP_CONNECT_PX: f64 = 18.0;
const BORDER_BAND_PX: f64 = 12.0;
const MIN_SIZE: Size = Size::new(24.0, 16.0);
/// How far from 100 % the zoom may be for smart zoom to count it as 100 %.
const SMART_ZOOM_TOLERANCE: f64 = 0.02;
/// Containers nest at most this deep when collecting descendants (cycle and stack guard).
const MAX_DEPTH: usize = 1000;

/// The armed tool (spec §8.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    /// Select / move / resize (V).
    #[default]
    Select,
    /// Pan only (H).
    Hand,
    /// Place shapes (S).
    Shape,
}

/// Find a clear position for the minimap, preferring bottom-right. Hide it if none fits.
fn choose_minimap_rect(
    viewport: egui::Rect,
    obstacles: impl Iterator<Item = egui::Rect>,
) -> Option<egui::Rect> {
    let margin = 12.0_f32.min(viewport.width().min(viewport.height()).max(0.0) / 2.0);
    let size = egui::vec2(
        136.0_f32.min((viewport.width() - margin * 2.0).max(0.0)),
        92.0_f32.min((viewport.height() - margin * 2.0).max(0.0)),
    );
    let lo = viewport.min + egui::vec2(margin, margin);
    let hi = viewport.max - egui::vec2(margin, margin) - size;
    let mut candidates = vec![
        egui::Rect::from_min_size(hi, size),
        egui::Rect::from_min_size(egui::pos2(lo.x, hi.y), size),
        egui::Rect::from_min_size(egui::pos2(hi.x, lo.y), size),
        egui::Rect::from_min_size(lo, size),
    ];
    // A label may occupy every corner even when there is free space along a viewport edge or
    // between diagram elements. Check intermediate positions before covering a label.
    for yi in (0..=4).rev() {
        for xi in (0..=4).rev() {
            let x = egui::lerp(lo.x..=hi.x, xi as f32 / 4.0);
            let y = egui::lerp(lo.y..=hi.y, yi as f32 / 4.0);
            candidates.push(egui::Rect::from_min_size(egui::pos2(x, y), size));
        }
    }
    let obstacles: Vec<_> = obstacles.collect();
    candidates
        .into_iter()
        .map(|candidate| {
            let score = obstacles
                .iter()
                .map(|obstacle| {
                    let overlap = candidate.intersect(*obstacle);
                    overlap.width().max(0.0) * overlap.height().max(0.0)
                })
                .sum::<f32>();
            (candidate, score)
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .and_then(|(candidate, score)| (score == 0.0).then_some(candidate))
}

/// Colours the canvas draws with. The app fills these from its theme; the default derives them
/// from the egui visuals so the widget works without one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasColors {
    /// Canvas background.
    pub bg: egui::Color32,
    /// Dot-grid dots.
    pub grid_dot: egui::Color32,
    /// Accent: selection outlines, handle borders, drop lines and the minimap viewport.
    pub accent: egui::Color32,
    /// Translucent selection tint: marquee and drop-target washes.
    pub selection_fill: egui::Color32,
    /// Fill of resize handles.
    pub handle_fill: egui::Color32,
    /// Alignment guides.
    pub guide: egui::Color32,
    /// Minimap background.
    pub minimap_bg: egui::Color32,
    /// Minimap element marks.
    pub minimap_item: egui::Color32,
    /// Minimap border.
    pub minimap_border: egui::Color32,
    /// Empty-canvas motif stroke, carrying its own low alpha.
    pub motif: egui::Color32,
    /// Empty-canvas hint text.
    pub hint_text: egui::Color32,
    /// The eight chrome pigments (opaque, vivid): coloured major pulli dots and the empty-canvas
    /// lotus. Overlay only, never part of a diagram or an export.
    pub hues: [egui::Color32; 8],
}

impl CanvasColors {
    /// Derive the colours from egui visuals.
    pub fn from_visuals(v: &egui::Visuals) -> Self {
        Self {
            bg: v.extreme_bg_color,
            grid_dot: v
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .gamma_multiply(0.35),
            accent: v.selection.stroke.color,
            selection_fill: v.selection.bg_fill.gamma_multiply(0.5),
            handle_fill: v.extreme_bg_color,
            guide: v.warn_fg_color,
            minimap_bg: v.window_fill.gamma_multiply(0.92),
            minimap_item: v.widgets.inactive.fg_stroke.color.gamma_multiply(0.6),
            minimap_border: v.window_stroke.color,
            motif: v
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .gamma_multiply(0.08),
            hint_text: v.widgets.noninteractive.fg_stroke.color.gamma_multiply(0.7),
            hues: [v.widgets.noninteractive.fg_stroke.color; 8],
        }
    }
}

/// Per-frame statistics, for the status bar and benchmarks.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameStats {
    /// Elements drawn this frame (after culling).
    pub visible: usize,
    /// CPU time spent building and painting the scene, in milliseconds.
    pub build_ms: f32,
}

enum Drag {
    None,
    Pan,
    Marquee {
        start: Point,
        base: Vec<ElementId>,
    },
    Move {
        start: Point,
        /// Selected, movable elements (the ones re-parented and duplicated).
        roots: Vec<ElementId>,
        /// Every moving element (roots and the descendants of moving containers) with its
        /// original rect.
        orig: Vec<(ElementId, Rect)>,
        moving: HashSet<ElementId>,
        delta: Vec2,
        duplicate: bool,
        /// Container under the pointer that would adopt the roots.
        drop_target: Option<ElementId>,
    },
    Resize {
        id: ElementId,
        handle: Handle,
        orig: Rect,
        cur: Rect,
    },
    /// Resizing a multi-selection of plain nodes by the handles of its union bounds.
    ResizeGroup {
        handle: Handle,
        orig_bounds: Rect,
        cur_bounds: Rect,
        orig: Vec<(ElementId, Rect)>,
    },
    Connect {
        from: ElementId,
        from_pt: Point,
        cur: Point,
    },
    EdgeEnd {
        edge: ElementId,
        end: EdgeEnd,
        /// The end that stays where it is.
        fixed: Point,
        cur: Point,
    },
    /// Bending an existing edge or draft connector by adding/moving a waypoint (CR-001).
    EdgeBend {
        id: ElementId,
        route: Vec<Point>,
        index: usize,
        is_draft: bool,
        orig: Vec<Point>,
    },
    /// Freehand connector drawing from an armed palette edge style (CR-002).
    DrawConnector {
        edge: ArmedEdge,
        from: Option<ElementId>,
        start_pt: Point,
        cur: Point,
    },
    /// Dragging either endpoint of a temporary draft connector to snap it to a shape (CR-002).
    DraftEnd {
        id: ElementId,
        end: EdgeEnd,
        from: Option<ElementId>,
        to: Option<ElementId>,
        route: Vec<Point>,
        cur: Point,
    },
    /// Dragging a row inside the selected element (a class member) to another place among the
    /// rows of its group.
    Row {
        owner: ElementId,
        from: usize,
        group: u32,
        cur: Point,
    },
    Minimap,
}

#[derive(Clone, Copy)]
enum PendingFit {
    All,
    Selection,
    Zoom100,
    /// Smart zoom: fit all when at 100 %, else 100 % about the point (view centre if `None`).
    Smart(Option<Point>),
    ZoomIn,
    ZoomOut,
}

/// The sides of an element that `h` moves: a corner needs both of its sides.
pub(super) fn handle_sides(h: Handle) -> ResizeEdges {
    match h {
        Handle::NW => ResizeEdges::N | ResizeEdges::W,
        Handle::N => ResizeEdges::N,
        Handle::NE => ResizeEdges::N | ResizeEdges::E,
        Handle::E => ResizeEdges::E,
        Handle::SE => ResizeEdges::S | ResizeEdges::E,
        Handle::S => ResizeEdges::S,
        Handle::SW => ResizeEdges::S | ResizeEdges::W,
        Handle::W => ResizeEdges::W,
    }
}

/// The resize handle of `e` within `radius` of `p`, among the sides its behaviour allows.
fn hit_allowed_handle(e: &CanvasElement, p: Point, radius: f64) -> Option<Handle> {
    let allowed = e.behaviour.resize;
    if allowed == ResizeEdges::ALL {
        return hit_handle(e.rect, p, radius);
    }
    Handle::ALL
        .into_iter()
        .filter(|h| allowed.contains(handle_sides(*h)))
        .map(|h| (h, h.position(e.rect).distance(p)))
        .filter(|(_, d)| *d <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// What a palette item dragged over the canvas would land on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DropHint {
    Edge(ElementId),
    Container(ElementId),
}

/// The quick-add popover shown after a connector is released on empty canvas.
struct QuickAdd {
    from: ElementId,
    at: Point,
    pos: Pos2,
    query: String,
    fresh: bool,
}

/// Canvas state: camera, selection, tool and in-progress gestures.
pub struct CanvasView {
    /// The camera. Saved in the layout sidecar by later milestones.
    pub camera: Camera,
    /// The armed tool.
    pub tool: Tool,
    /// Selected elements, in selection order.
    pub selection: Vec<ElementId>,
    /// Snap to the 20 pt grid (⇧⌘').
    pub snap_grid: bool,
    /// Show the minimap.
    pub show_minimap: bool,
    /// Statistics of the last frame.
    pub stats: FrameStats,
    /// Theme colours; `None` derives them from the egui visuals.
    pub colors: Option<CanvasColors>,
    /// The palette item armed for placement: the next click on the canvas creates it. Esc
    /// disarms. Set by the palette when the user clicks an item.
    pub armed: Option<String>,
    /// Edge style armed in Edge Drawing mode (CR-002). Setting it enters freehand/snap connector
    /// drawing mode until Esc or toggling off.
    pub armed_edge: Option<ArmedEdge>,
    /// Edge id whose bend selector (interior vertices & segment midpoints) was activated by
    /// double-clicking it (CR-001). Cleared when clicking elsewhere or pressing Esc.
    pub bend_editing: Option<ElementId>,
    /// The element whose label is being edited in place. Set it (for example right after a
    /// palette drop created an element) to open the editor; the canvas clears it when the edit
    /// is committed or cancelled.
    pub editing_label: Option<ElementId>,
    index: HitIndex<ElementId>,
    index_rev: Option<u64>,
    pos: HashMap<ElementId, usize>,
    children: HashMap<ElementId, Vec<ElementId>>,
    edges_of: HashMap<ElementId, Vec<ElementId>>,
    drag: Drag,
    minimap_drag_rect: Option<egui::Rect>,
    guides: Vec<Guide>,
    viewport: (f32, f32),
    /// Top-left of the canvas on screen, as of the last frame (anchors smart zoom).
    canvas_min: Pos2,
    pending_fit: Option<PendingFit>,
    pending_focus: Option<ElementId>,
    hover: Option<ElementId>,
    drop_hint: Option<DropHint>,
    drop_line: Option<(Point, Point)>,
    last_item: Option<String>,
    last_placed: f64,
    quick_add: Option<QuickAdd>,
    edit_buf: String,
    edit_seen: Option<ElementId>,
    edit_select_all: bool,
    edit_age: u32,
    ctx_target: Option<ElementId>,
    ctx_pos: Point,
    a11y: a11y::A11y,
}

impl Default for CanvasView {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            tool: Tool::Select,
            selection: Vec::new(),
            snap_grid: true,
            show_minimap: true,
            stats: FrameStats::default(),
            colors: None,
            armed: None,
            armed_edge: None,
            bend_editing: None,
            editing_label: None,
            index: HitIndex::build(std::iter::empty()),
            index_rev: None,
            pos: HashMap::new(),
            children: HashMap::new(),
            edges_of: HashMap::new(),
            drag: Drag::None,
            minimap_drag_rect: None,
            guides: Vec::new(),
            viewport: (800.0, 600.0),
            canvas_min: Pos2::ZERO,
            pending_fit: Some(PendingFit::All),
            pending_focus: None,
            hover: None,
            drop_hint: None,
            drop_line: None,
            last_item: None,
            last_placed: f64::NEG_INFINITY,
            quick_add: None,
            edit_buf: String::new(),
            edit_seen: None,
            edit_select_all: false,
            edit_age: 0,
            ctx_target: None,
            ctx_pos: Point::ZERO,
            a11y: a11y::A11y::default(),
        }
    }
}

fn rect_has(r: Rect, p: Point) -> bool {
    let r = r.abs();
    p.x >= r.x0 && p.x <= r.x1 && p.y >= r.y0 && p.y <= r.y1
}

fn rect_encloses(outer: Rect, inner: Rect) -> bool {
    let (o, i) = (outer.abs(), inner.abs());
    o.x0 <= i.x0 && o.y0 <= i.y0 && o.x1 >= i.x1 && o.y1 >= i.y1
}

fn to_egui(p: Point, cam: &Camera, origin: Pos2) -> Pos2 {
    let (x, y) = cam.world_to_screen(p);
    Pos2::new(origin.x + x, origin.y + y)
}

fn rect_perimeter_anchor(r: Rect, toward: Point) -> Point {
    let r = r.abs();
    let c = r.center();
    let dx = toward.x - c.x;
    let dy = toward.y - c.y;
    if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
        return Point::new(r.x1, c.y);
    }
    let hw = (r.width() / 2.0).max(1.0);
    let hh = (r.height() / 2.0).max(1.0);
    let s = (dx.abs() / hw).max(dy.abs() / hh).max(1e-6);
    Point::new(c.x + dx / s, c.y + dy / s)
}

impl CanvasView {
    /// Arm or clear Edge Drawing mode (CR-002). Arming an edge clears any armed shape and switches
    /// back to the active pointer flow so dragging anywhere on canvas draws a connector.
    pub fn arm_edge(&mut self, edge: Option<ArmedEdge>) {
        self.armed_edge = edge;
        if self.armed_edge.is_some() {
            self.armed = None;
            self.tool = Tool::Select;
        }
    }

    /// Look up a temporary draft connector by its synthetic id.
    pub(super) fn draft_edge<'a>(
        &self,
        src: &'a dyn CanvasSource,
        id: ElementId,
    ) -> Option<&'a DraftEdge> {
        is_draft_edge_id(id)
            .then(|| src.draft_edges().iter().find(|d| d.id == id))
            .flatten()
    }

    /// Route polyline of either a diagram edge or a temporary draft connector.
    pub(super) fn route_of<'a>(
        &self,
        src: &'a dyn CanvasSource,
        id: ElementId,
    ) -> Option<&'a [Point]> {
        if is_draft_edge_id(id) {
            self.draft_edge(src, id).map(|d| d.points.as_slice())
        } else {
            src.route(id)
        }
    }

    pub(super) fn outline_anchor_toward(
        &self,
        src: &dyn CanvasSource,
        id: ElementId,
        toward: Point,
    ) -> Option<Point> {
        self.el(src, id)
            .map(|e| rect_perimeter_anchor(e.rect, toward))
    }
    /// Forget the last placed palette item, so that a double-click on empty canvas falls back to
    /// the palette's default item (the palette changed, for example with the diagram type).
    pub fn forget_last_item(&mut self) {
        self.last_item = None;
    }

    /// Frame all content on the next paint (⇧⌘1).
    pub fn request_fit_all(&mut self) {
        self.pending_fit = Some(PendingFit::All);
    }

    /// Frame the selection on the next paint (⇧⌘2).
    pub fn request_fit_selection(&mut self) {
        self.pending_fit = Some(PendingFit::Selection);
    }

    /// Smart zoom (two-finger double tap): at about 100 % frame all content, otherwise go to
    /// 100 % keeping the content under `screen_pos` (screen coordinates; the view centre when
    /// `None`) fixed. Takes effect on the next paint.
    pub fn request_smart_zoom(&mut self, screen_pos: Option<egui::Pos2>) {
        self.pending_fit = Some(PendingFit::Smart(
            screen_pos.map(|p| Point::new(f64::from(p.x), f64::from(p.y))),
        ));
    }

    /// Zoom in to the next step on the next paint (⌘+).
    pub fn request_zoom_in(&mut self) {
        self.pending_fit = Some(PendingFit::ZoomIn);
    }

    /// Zoom out to the previous step on the next paint (⌘−).
    pub fn request_zoom_out(&mut self) {
        self.pending_fit = Some(PendingFit::ZoomOut);
    }

    /// Reset to 100 % on the next paint (⌘0).
    pub fn request_zoom_100(&mut self) {
        self.pending_fit = Some(PendingFit::Zoom100);
    }

    /// Replace the selection (the host calls this after it created elements, or to sync the
    /// selection from the Code tab). Ids that do not exist are dropped on the next frame.
    pub fn set_selection(&mut self, ids: Vec<ElementId>) {
        self.selection = ids;
    }

    /// The element whose connection handles are shown (the one under the pointer), if any.
    pub fn hovered_element(&self) -> Option<ElementId> {
        self.hover
    }

    /// True while a connector is being dragged from a handle or drawn freely.
    pub fn is_connecting(&self) -> bool {
        matches!(
            self.drag,
            Drag::Connect { .. }
                | Drag::EdgeEnd { .. }
                | Drag::DrawConnector { .. }
                | Drag::DraftEnd { .. }
        )
    }

    /// True while the quick-add popover is open.
    pub fn quick_add_open(&self) -> bool {
        self.quick_add.is_some()
    }

    /// Centre the camera on `id` on the next paint, keeping the zoom.
    pub fn focus_element(&mut self, id: ElementId) {
        self.pending_focus = Some(id);
    }

    // --- lookups ---------------------------------------------------------------------------

    fn el<'a>(&self, src: &'a dyn CanvasSource, id: ElementId) -> Option<&'a CanvasElement> {
        let i = *self.pos.get(&id)?;
        src.elements().get(i).filter(|e| e.id == id)
    }

    fn rebuild(&mut self, src: &dyn CanvasSource) {
        let els = src.elements();
        // A host bug must not crash the canvas: non-finite rects are indexed as empty.
        let finite = |r: Rect| if r.is_finite() { r } else { Rect::ZERO };
        self.index = HitIndex::build_parts(els.iter().map(|e| {
            let parts = src.parts(e.id);
            let ok = parts.iter().all(|r| r.is_finite());
            (e.id, finite(e.rect), if ok { parts } else { &[][..] })
        }));
        self.pos = els.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        self.children.clear();
        self.edges_of.clear();
        for e in els {
            if let Some(p) = e.parent {
                self.children.entry(p).or_default().push(e.id);
            }
            if let Some((a, b)) = e.ends {
                self.edges_of.entry(a).or_default().push(e.id);
                if b != a {
                    self.edges_of.entry(b).or_default().push(e.id);
                }
            }
        }
        self.index_rev = Some(src.revision());
        let pos = &self.pos;
        let drafts = src.draft_edges();
        self.selection
            .retain(|id| pos.contains_key(id) || drafts.iter().any(|d| d.id == *id));
        if self.hover.is_some_and(|h| !pos.contains_key(&h)) {
            self.hover = None;
        }
        if self.editing_label.is_some_and(|e| !pos.contains_key(&e)) {
            self.editing_label = None;
        }
        if self
            .bend_editing
            .is_some_and(|b| !pos.contains_key(&b) && !drafts.iter().any(|d| d.id == b))
        {
            self.bend_editing = None;
        }
        if self
            .quick_add
            .as_ref()
            .is_some_and(|q| !pos.contains_key(&q.from))
        {
            self.quick_add = None;
        }
    }

    fn selection_bounds(&self, src: &dyn CanvasSource) -> Option<Rect> {
        self.selection
            .iter()
            .filter_map(|id| self.el(src, *id).map(|e| e.rect))
            .reduce(|a, b| a.union(b))
    }

    /// The union bounds and original rects when the selection can be resized as a group.
    pub(super) fn group_resize(
        &self,
        src: &dyn CanvasSource,
    ) -> Option<(Rect, Vec<(ElementId, Rect)>)> {
        group_selection(&self.selection, |id| self.el(src, id))
    }

    fn content_bounds(&self, src: &dyn CanvasSource) -> Option<Rect> {
        src.bounds().or_else(|| self.index.bounds())
    }

    /// `ids` plus the descendants of every container among them, without duplicates, in the
    /// order found. Bounded in depth, so a cyclic parent chain cannot loop.
    fn with_descendants(&self, ids: &[ElementId]) -> Vec<ElementId> {
        let mut seen: HashSet<ElementId> = HashSet::new();
        let mut out = Vec::new();
        let mut stack: Vec<(ElementId, usize)> = ids.iter().rev().map(|i| (*i, 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            out.push(id);
            if depth >= MAX_DEPTH {
                continue;
            }
            if let Some(kids) = self.children.get(&id) {
                stack.extend(kids.iter().rev().map(|k| (*k, depth + 1)));
            }
        }
        out
    }

    /// Selected elements the user may move: those that are not locked and whose behaviour lets
    /// the body be dragged (nodes and containers by default, an edge only when its kind says so).
    fn movable_selection(&self, src: &dyn CanvasSource) -> Vec<ElementId> {
        self.selection
            .iter()
            .copied()
            .filter(|id| {
                self.el(src, *id)
                    .is_some_and(|e| e.behaviour.drag != DragAxis::Locked && !e.locked)
            })
            .collect()
    }

    /// Whether a drag of `roots` may change x and y: every root must allow the axis.
    fn drag_axes(&self, src: &dyn CanvasSource, roots: &[ElementId]) -> (bool, bool) {
        roots
            .iter()
            .filter_map(|id| self.el(src, *id))
            .fold((true, true), |(x, y), e| {
                (
                    x && e.behaviour.drag.allows_x(),
                    y && e.behaviour.drag.allows_y(),
                )
            })
    }

    fn rects_of(&self, src: &dyn CanvasSource, ids: &[ElementId]) -> Vec<(ElementId, Rect)> {
        ids.iter()
            .filter_map(|id| self.el(src, *id).map(|e| (*id, e.rect)))
            .collect()
    }

    // --- hit testing -------------------------------------------------------------------------

    /// The element a click at `w` lands on: the topmost node, else an edge within 6 px of the
    /// pointer, else the topmost container.
    fn hit_at(&self, src: &dyn CanvasSource, w: Point) -> Option<ElementId> {
        let tol = EDGE_TOL_PX / self.camera.zoom;
        let cands = self
            .index
            .query_rect(Rect::new(w.x - tol, w.y - tol, w.x + tol, w.y + tol));
        let els: Vec<&CanvasElement> = cands
            .iter()
            .rev()
            .filter_map(|id| self.el(src, *id))
            .collect();
        if let Some(e) = els.iter().find(|e| {
            e.kind == ElementClass::Node
                && (rect_has(e.rect, w) || src.parts(e.id).iter().any(|r| rect_has(*r, w)))
        }) {
            return Some(e.id);
        }
        if let Some(d) = src
            .draft_edges()
            .iter()
            .rev()
            .find(|d| edge::dist_to_polyline(w, &d.points) <= tol)
        {
            return Some(d.id);
        }
        if let Some(e) = els.iter().find(|e| {
            e.kind == ElementClass::Edge
                && src
                    .route(e.id)
                    .is_some_and(|r| edge::dist_to_polyline(w, r) <= tol)
        }) {
            return Some(e.id);
        }
        els.iter()
            .find(|e| e.kind == ElementClass::Container && rect_has(e.rect, w))
            .map(|e| e.id)
    }

    /// Like [`CanvasView::connect_target`], plus a generous outer perimeter snap margin for
    /// freehand connector drawing and snap-attaching draft endpoints (CR-002).
    pub(super) fn connect_target_near(
        &self,
        src: &dyn CanvasSource,
        w: Point,
    ) -> Option<ElementId> {
        if let Some(t) = self.connect_target(src, w) {
            return Some(t);
        }
        let reach = SNAP_CONNECT_PX / self.camera.zoom;
        let cands = self.index.query_rect(Rect::new(
            w.x - reach,
            w.y - reach,
            w.x + reach,
            w.y + reach,
        ));
        let mut best: Option<(ElementId, f64)> = None;
        for id in cands.into_iter().rev() {
            let Some(e) = self.el(src, id) else { continue };
            if e.kind == ElementClass::Edge {
                continue;
            }
            let r = e.rect.abs();
            let d = if e.kind == ElementClass::Node {
                let cx = w.x.clamp(r.x0, r.x1);
                let cy = w.y.clamp(r.y0, r.y1);
                w.distance(Point::new(cx, cy))
            } else {
                let anchor = rect_perimeter_anchor(r, w);
                w.distance(anchor)
            };
            if d <= reach && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((e.id, d));
            }
        }
        best.map(|(id, _)| id)
    }

    /// The topmost node under `w`, or a container whose border band is under `w`: what a
    /// connector released at `w` attaches to.
    fn connect_target(&self, src: &dyn CanvasSource, w: Point) -> Option<ElementId> {
        let band = BORDER_BAND_PX / self.camera.zoom;
        let cands =
            self.index
                .query_rect(Rect::new(w.x - band, w.y - band, w.x + band, w.y + band));
        let els: Vec<&CanvasElement> = cands
            .iter()
            .rev()
            .filter_map(|id| self.el(src, *id))
            .collect();
        if let Some(e) = els.iter().find(|e| {
            e.kind == ElementClass::Node
                && (rect_has(e.rect, w) || src.parts(e.id).iter().any(|r| rect_has(*r, w)))
        }) {
            return Some(e.id);
        }
        els.iter()
            .find(|e| {
                e.kind == ElementClass::Container
                    && rect_has(e.rect.inflate(band, band), w)
                    && !rect_has(e.rect.inflate(-band, -band), w)
            })
            .map(|e| e.id)
    }

    /// The topmost container containing `w`, ignoring `exclude`.
    fn container_at(
        &self,
        src: &dyn CanvasSource,
        w: Point,
        exclude: &HashSet<ElementId>,
    ) -> Option<ElementId> {
        self.index
            .query_rect(Rect::new(w.x, w.y, w.x, w.y))
            .into_iter()
            .rev()
            .filter(|id| !exclude.contains(id))
            .filter_map(|id| self.el(src, id))
            .find(|e| e.kind == ElementClass::Container && rect_has(e.rect, w))
            .map(|e| e.id)
    }

    /// The element whose connection handles should be shown with the pointer at `w`.
    fn hover_target(&self, src: &dyn CanvasSource, w: Point) -> Option<ElementId> {
        let zoom = self.camera.zoom;
        if let Some(h) = self.hover.and_then(|h| self.el(src, h)) {
            if h.kind != ElementClass::Edge && handles::in_handle_zone(h.rect, w, zoom) {
                return Some(h.id);
            }
        }
        self.connect_target(src, w)
    }

    /// The connection handle of any node or container grabbed by a press at `w`.
    fn handle_at(&self, src: &dyn CanvasSource, w: Point) -> Option<(ElementId, Side)> {
        let zoom = self.camera.zoom;
        let reach = (handles::HANDLE_OFFSET_PX + handles::HANDLE_GRAB_PX) / zoom;
        self.index
            .query_rect(Rect::new(
                w.x - reach,
                w.y - reach,
                w.x + reach,
                w.y + reach,
            ))
            .into_iter()
            .rev()
            .filter_map(|id| self.el(src, id))
            .filter(|e| e.kind != ElementClass::Edge)
            .find_map(|e| handles::hit_connection_handle(e.rect, w, zoom).map(|s| (e.id, s)))
    }

    /// Which end of the selected edge `route` a press at `w` grabs.
    fn edge_end_at(&self, route: &[Point], w: Point) -> Option<EdgeEnd> {
        let reach = EDGE_END_PX / self.camera.zoom;
        let (first, last) = (route.first()?, route.last()?);
        let (df, dl) = (first.distance(w), last.distance(w));
        if df <= reach && df <= dl {
            Some(EdgeEnd::From)
        } else if dl <= reach {
            Some(EdgeEnd::To)
        } else {
            None
        }
    }

    // --- frame ---------------------------------------------------------------------------------

    /// The centre of the visible part of the canvas, in world coordinates.
    pub fn visible_centre(&self) -> Point {
        self.camera.visible_world(self.viewport, 0.0).center()
    }

    /// Draw the canvas into the remaining space of `ui` and handle input. Returns what the user
    /// asked for this frame; the host applies it to the document and bumps the source's
    /// revision. The canvas never mutates the document itself.
    pub fn show(&mut self, ui: &mut egui::Ui, src: &dyn CanvasSource) -> Vec<CanvasAction> {
        self.show_with_overlays(ui, src, &[])
    }

    /// Keep the minimap clear of controls painted by the host in screen coordinates.
    pub fn show_with_overlays(
        &mut self,
        ui: &mut egui::Ui,
        src: &dyn CanvasSource,
        overlays: &[egui::Rect],
    ) -> Vec<CanvasAction> {
        let t0 = std::time::Instant::now();
        let mut out = Vec::new();
        let avail = ui.available_rect_before_wrap();
        let (rect, resp) = ui.allocate_exact_size(avail.size(), Sense::click_and_drag());
        self.viewport = (rect.width(), rect.height());
        self.canvas_min = rect.min;
        if self.index_rev != Some(src.revision()) {
            self.rebuild(src);
        }
        self.apply_pending(src);

        let has_content = !src.elements().is_empty() || !src.draft_edges().is_empty();
        let mm_rect = if matches!(self.drag, Drag::Minimap) {
            self.minimap_drag_rect
                .or_else(|| self.minimap_rect(rect, src, overlays))
        } else {
            self.minimap_rect(rect, src, overlays)
        };
        let mm_rect = (self.show_minimap && has_content)
            .then_some(mm_rect)
            .flatten();
        let mm_resp = mm_rect.map(|mm_rect| {
            ui.interact(
                mm_rect,
                ui.make_persistent_id("alp-minimap"),
                Sense::click_and_drag(),
            )
        });

        self.navigate(ui, &resp, rect);
        self.keys(ui, &resp, src, &mut out);
        self.edit_overlay(ui, &resp, rect, src, &mut out);
        self.quick_add_overlay(ui, src, &mut out);
        self.pointer(ui, &resp, rect, src, &mut out);
        self.palette_drop(ui, &resp, rect, src, &mut out);
        if let (Some(r), Some(mm)) = (&mm_resp, mm_rect) {
            self.minimap_input(r, mm, src);
        }
        self.context_menu(&resp, rect, src, &mut out);
        self.update_drop_line(ui, &resp, rect, src);
        self.edge_draw_banner(ui, rect);
        self.stats.visible = self.paint(ui, rect, src, mm_rect);
        self.expose_a11y(ui, rect, src);
        self.stats.build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        out
    }

    fn apply_pending(&mut self, src: &dyn CanvasSource) {
        if let Some(id) = self.pending_focus.take() {
            if let Some(r) = self.el(src, id).map(|e| e.rect) {
                let c = r.center();
                let half = Vec2::new(
                    f64::from(self.viewport.0) / 2.0,
                    f64::from(self.viewport.1) / 2.0,
                ) / self.camera.zoom;
                self.camera.origin = Point::new(c.x - half.x, c.y - half.y);
            }
        }
        let Some(fit) = self.pending_fit.take() else {
            return;
        };
        let centre = (self.viewport.0 / 2.0, self.viewport.1 / 2.0);
        match fit {
            PendingFit::All => {
                if let Some(b) = self.content_bounds(src) {
                    self.camera.fit(b, self.viewport, 48.0);
                    // A tiny diagram should not open magnified: cap at 100 %, keeping it centred.
                    if self.camera.zoom > 1.0 {
                        self.camera.set_zoom_about(centre, 1.0);
                    }
                }
            }
            PendingFit::Selection => {
                if let Some(b) = self.selection_bounds(src) {
                    self.camera.fit(b, self.viewport, 48.0);
                }
            }
            PendingFit::Zoom100 => self.camera.set_zoom_about(centre, 1.0),
            PendingFit::Smart(at) => {
                if (self.camera.zoom - 1.0).abs() <= SMART_ZOOM_TOLERANCE {
                    if let Some(b) = self.content_bounds(src) {
                        self.camera.fit(b, self.viewport, 48.0);
                    }
                } else {
                    let at = at.map_or(centre, |p| {
                        let o = self.canvas_min;
                        (p.x as f32 - o.x, p.y as f32 - o.y)
                    });
                    self.camera.set_zoom_about(at, 1.0);
                }
            }
            PendingFit::ZoomIn => self.camera.step_zoom(centre, true),
            PendingFit::ZoomOut => self.camera.step_zoom(centre, false),
        }
    }

    // --- navigation (§8.2) ---------------------------------------------------------------

    fn navigate(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: egui::Rect) {
        let (scroll, zoom, hover) =
            ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
        if !resp.hovered() {
            return;
        }
        if let Some(h) = hover {
            if (zoom - 1.0).abs() > 1e-6 {
                self.camera
                    .zoom_about((h.x - rect.min.x, h.y - rect.min.y), f64::from(zoom));
                return;
            }
        }
        if scroll != EVec2::ZERO {
            self.camera.pan_by_screen(scroll.x, scroll.y);
        }
    }

    // --- keyboard ------------------------------------------------------------------------

    /// Text typed this frame that should start editing the selected element: printable, not a
    /// shortcut, not a space (Space pans). The text events are removed so the editor that opens
    /// does not insert them a second time.
    fn take_typed_text(ui: &egui::Ui) -> Option<String> {
        ui.input_mut(|i| {
            if i.modifiers.command || i.modifiers.ctrl {
                return None;
            }
            let typed = i.events.iter().find_map(|e| match e {
                Event::Text(t) => {
                    let c = t.chars().next()?;
                    (!c.is_control() && !c.is_whitespace()).then(|| t.clone())
                }
                _ => None,
            })?;
            i.events.retain(|e| !matches!(e, Event::Text(_)));
            Some(typed)
        })
    }

    fn keys(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        if self.editing_label.is_some() || self.quick_add.is_some() {
            return;
        }
        if !(resp.has_focus() || self.a11y.focus.is_some() || ui.memory(|m| m.focused().is_none()))
        {
            return;
        }
        let editable = src.editable();
        if editable {
            if let [only] = self.selection[..] {
                if let Some(t) = Self::take_typed_text(ui) {
                    self.start_edit_with(src, only, t);
                    return;
                }
            }
        }
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let consume = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        let centre = (self.viewport.0 / 2.0, self.viewport.1 / 2.0);

        if consume(cmd_shift, Key::Z) {
            if editable {
                out.push(CanvasAction::Redo);
            }
        } else if consume(cmd, Key::Z) && editable {
            out.push(CanvasAction::Undo);
        }
        if consume(cmd_shift, Key::Num1) {
            self.request_fit_all();
        }
        if consume(cmd_shift, Key::Num2) {
            self.request_fit_selection();
        }
        if consume(cmd, Key::Num0) {
            self.request_zoom_100();
        }
        if consume(cmd, Key::Equals) || consume(cmd, Key::Plus) {
            self.camera.step_zoom(centre, true);
        }
        if consume(cmd, Key::Minus) {
            self.camera.step_zoom(centre, false);
        }
        if consume(cmd_shift, Key::Quote) {
            self.snap_grid = !self.snap_grid;
        }
        if consume(cmd, Key::A) {
            self.selection = src.elements().iter().map(|e| e.id).collect();
        }
        if consume(cmd, Key::D) && editable {
            let ids = self.duplicable_selection(src);
            if !ids.is_empty() {
                out.push(CanvasAction::Duplicate {
                    ids,
                    offset: Vec2::new(20.0, 20.0),
                });
            }
        }
        if editable && src.can_surround() && consume(cmd | Modifiers::ALT, Key::L) {
            let ids = self.duplicable_selection(src);
            if !ids.is_empty() {
                out.push(CanvasAction::SurroundWith(ids));
            }
        }
        if consume(Modifiers::NONE, Key::Escape) {
            self.drag = Drag::None;
            self.guides.clear();
            self.tool = Tool::Select;
            self.armed = None;
            self.armed_edge = None;
            self.bend_editing = None;
            self.drop_hint = None;
            self.drop_line = None;
        }
        if consume(Modifiers::NONE, Key::Enter) && editable {
            if let [only] = self.selection[..] {
                if !is_draft_edge_id(only) {
                    self.start_edit(only);
                }
            }
        }
        if consume(Modifiers::NONE, Key::V) {
            self.tool = Tool::Select;
        }
        if consume(Modifiers::NONE, Key::H) {
            self.tool = Tool::Hand;
        }
        if consume(Modifiers::NONE, Key::S) {
            self.tool = Tool::Shape;
        }
        if (consume(Modifiers::NONE, Key::Delete) || consume(Modifiers::NONE, Key::Backspace))
            && editable
        {
            self.delete_selection(src, out);
        }
        for (key, dx, dy) in [
            (Key::ArrowLeft, -1.0, 0.0),
            (Key::ArrowRight, 1.0, 0.0),
            (Key::ArrowUp, 0.0, -1.0),
            (Key::ArrowDown, 0.0, 1.0),
        ] {
            for (mods, step) in [(Modifiers::SHIFT, 10.0), (Modifiers::NONE, 1.0)] {
                if !consume(mods, key) {
                    continue;
                }
                if self.selection.is_empty() {
                    let px = if step > 5.0 { 200.0 } else { 40.0 };
                    self.camera
                        .pan_by_screen(-(dx as f32) * px, -(dy as f32) * px);
                } else if editable {
                    let roots = self.movable_selection(src);
                    let (ax, ay) = self.drag_axes(src, &roots);
                    let d = Vec2::new(
                        if ax { dx * step } else { 0.0 },
                        if ay { dy * step } else { 0.0 },
                    );
                    let sets: Vec<_> = self
                        .rects_of(src, &self.with_descendants(&roots))
                        .into_iter()
                        .map(|(id, r)| (id, r + d))
                        .collect();
                    if !sets.is_empty() && d != Vec2::ZERO {
                        out.push(CanvasAction::SetRects(sets));
                    }
                }
                break;
            }
        }
    }

    fn duplicable_selection(&self, src: &dyn CanvasSource) -> Vec<ElementId> {
        self.selection
            .iter()
            .copied()
            .filter(|id| {
                self.el(src, *id)
                    .is_some_and(|e| e.kind != ElementClass::Edge)
            })
            .collect()
    }

    fn delete_selection(&mut self, src: &dyn CanvasSource, out: &mut Vec<CanvasAction>) {
        let ids: Vec<_> = self
            .selection
            .iter()
            .copied()
            .filter(|id| {
                is_draft_edge_id(*id) && self.draft_edge(src, *id).is_some()
                    || self.el(src, *id).is_some_and(|e| !e.locked)
            })
            .collect();
        if !ids.is_empty() {
            self.selection.retain(|s| !ids.contains(s));
            out.push(CanvasAction::Delete(ids));
        }
    }

    /// Open the label editor on `id` with its current text selected.
    fn start_edit(&mut self, id: ElementId) {
        self.editing_label = Some(id);
        self.edit_seen = None;
        self.edit_age = 0;
    }

    /// Open the label editor on `id` with `text` replacing the label (typing starts editing).
    fn start_edit_with(&mut self, src: &dyn CanvasSource, id: ElementId, text: String) {
        if self.el(src, id).is_none() {
            return;
        }
        self.editing_label = Some(id);
        self.edit_seen = Some(id);
        self.edit_buf = text;
        self.edit_select_all = false;
        self.edit_age = 0;
    }

    // --- pointer ---------------------------------------------------------------------------

    fn snapping(&self, mods: Modifiers) -> bool {
        self.snap_grid ^ mods.command
    }

    fn snap_point(&self, p: Point, mods: Modifiers) -> Point {
        if self.snapping(mods) {
            Point::new(snap_to_grid(p.x, GRID), snap_to_grid(p.y, GRID))
        } else {
            p
        }
    }

    /// The item a placement click or double-click creates: the armed item, else (when
    /// `fallback`) the last one used or the type's first basic item.
    fn item_to_place(&mut self, src: &dyn CanvasSource, fallback: bool) -> Option<String> {
        let item = match self.armed.take() {
            Some(a) => Some(a),
            None if fallback => self
                .last_item
                .clone()
                .or_else(|| quickadd::default_item(src.palette()).map(|i| i.id.clone())),
            None => None,
        };
        if let Some(i) = &item {
            self.last_item = Some(i.clone());
        }
        item
    }

    fn start_bend_drag(
        &self,
        id: ElementId,
        route: &[Point],
        is_draft: bool,
        w: Point,
    ) -> Option<Drag> {
        if route.len() < 2 {
            return None;
        }
        let end_tol = EDGE_END_PX / self.camera.zoom;
        let line_tol = EDGE_TOL_PX / self.camera.zoom;
        if let Some(idx) = edge::hit_interior_vertex(w, route, end_tol) {
            return Some(Drag::EdgeBend {
                id,
                route: route.to_vec(),
                index: idx,
                is_draft,
                orig: route.to_vec(),
            });
        }
        if let Some(seg) = edge::hit_segment_midpoint(w, route, end_tol) {
            let mut next = route.to_vec();
            let mid = next[seg].midpoint(next[seg + 1]);
            next.insert(seg + 1, mid);
            return Some(Drag::EdgeBend {
                id,
                route: next,
                index: seg + 1,
                is_draft,
                orig: route.to_vec(),
            });
        }
        if let Some((seg, proj, d)) = edge::nearest_segment(w, route) {
            if d <= line_tol {
                let mut next = route.to_vec();
                next.insert(seg + 1, proj);
                return Some(Drag::EdgeBend {
                    id,
                    route: next,
                    index: seg + 1,
                    is_draft,
                    orig: route.to_vec(),
                });
            }
        }
        None
    }

    fn begin_drag(
        &mut self,
        src: &dyn CanvasSource,
        w: Point,
        mods: Modifiers,
        editable: bool,
    ) -> Drag {
        let zoom = self.camera.zoom;
        if editable {
            if let [only] = self.selection[..] {
                if let Some((from, (_, group))) = src
                    .member_rows(only)
                    .into_iter()
                    .enumerate()
                    .find(|(_, (r, _))| rect_has(*r, w))
                {
                    return Drag::Row {
                        owner: only,
                        from,
                        group,
                        cur: w,
                    };
                }
                if let Some(d) = self.draft_edge(src, only) {
                    if let Some(end) = self.edge_end_at(&d.points, w) {
                        return Drag::DraftEnd {
                            id: d.id,
                            end,
                            from: d.from,
                            to: d.to,
                            route: d.points.clone(),
                            cur: w,
                        };
                    }
                    if self.bend_editing == Some(only) {
                        if let Some(bend) = self.start_bend_drag(d.id, &d.points, true, w) {
                            return bend;
                        }
                    }
                }
                let el = self.el(src, only);
                // An end or bend handle of the selected edge (bending requires double-click).
                if let Some((e, route)) = el
                    .filter(|e| e.kind == ElementClass::Edge)
                    .and_then(|e| src.route(e.id).map(|r| (e, r)))
                {
                    if let Some(end) = self.edge_end_at(route, w) {
                        let fixed = match end {
                            EdgeEnd::From => route.last(),
                            EdgeEnd::To => route.first(),
                        };
                        if let Some(fixed) = fixed {
                            return Drag::EdgeEnd {
                                edge: e.id,
                                end,
                                fixed: *fixed,
                                cur: w,
                            };
                        }
                    }
                    if self.bend_editing == Some(only)
                        && e.behaviour.drag == DragAxis::Locked
                        && !e.locked
                    {
                        if let Some(bend) = self.start_bend_drag(e.id, route, false, w) {
                            return bend;
                        }
                    }
                }
                // A resize handle of the selected node.
                if let Some((id, r, h)) = el.and_then(|e| {
                    hit_allowed_handle(e, w, HANDLE_PX / zoom).map(|h| (e.id, e.rect, h))
                }) {
                    return Drag::Resize {
                        id,
                        handle: h,
                        orig: r,
                        cur: r,
                    };
                }
            }
            // A handle of the union bounds of a multi-selection of plain nodes.
            if let Some((bounds, orig)) = self.group_resize(src) {
                if let Some(handle) = hit_handle(bounds, w, HANDLE_PX / zoom) {
                    return Drag::ResizeGroup {
                        handle,
                        orig_bounds: bounds,
                        cur_bounds: bounds,
                        orig,
                    };
                }
            }
            // Armed Edge-Draw mode (CR-002): drag anywhere to draw a freehand or snapped connector.
            // A press on the body of an already-selected shape moves it instead (QA-024).
            let on_selected = self.hit_at(src, w).is_some_and(|h| {
                self.selection.contains(&h)
                    && self
                        .el(src, h)
                        .is_some_and(|e| e.kind != ElementClass::Edge)
            });
            if let Some(edge) = self.armed_edge.clone().filter(|_| !on_selected) {
                if let Some((id, side)) = self.handle_at(src, w) {
                    if let Some(e) = self.el(src, id) {
                        return Drag::DrawConnector {
                            edge,
                            from: Some(id),
                            start_pt: handles::outline_anchor(e.rect, side),
                            cur: w,
                        };
                    }
                }
                let from = self.connect_target_near(src, w);
                // A branch must start on a node; elsewhere the press behaves as usual.
                if edge.dangling || from.is_some() {
                    let start_pt = from
                        .and_then(|id| self.outline_anchor_toward(src, id, w))
                        .unwrap_or_else(|| self.snap_point(w, mods));
                    return Drag::DrawConnector {
                        edge,
                        from,
                        start_pt,
                        cur: w,
                    };
                }
            }
            // A connection handle.
            if let Some((id, side)) = self.handle_at(src, w) {
                if let Some(e) = self.el(src, id) {
                    return Drag::Connect {
                        from: id,
                        from_pt: handles::outline_anchor(e.rect, side),
                        cur: w,
                    };
                }
            }
        }
        if let Some(hit) = self.hit_at(src, w) {
            if !self.selection.contains(&hit) {
                if mods.shift {
                    self.selection.push(hit);
                } else {
                    self.selection = vec![hit];
                }
            }
            if self.bend_editing != Some(hit) {
                self.bend_editing = None;
            }
            if !editable {
                return Drag::None;
            }
            if let Some(d) = self.draft_edge(src, hit) {
                if let Some(end) = self.edge_end_at(&d.points, w) {
                    return Drag::DraftEnd {
                        id: d.id,
                        end,
                        from: d.from,
                        to: d.to,
                        route: d.points.clone(),
                        cur: w,
                    };
                }
                if self.bend_editing == Some(hit) {
                    if let Some(bend) = self.start_bend_drag(d.id, &d.points, true, w) {
                        return bend;
                    }
                }
            }
            if self.bend_editing == Some(hit) {
                if let Some((e, route)) = self
                    .el(src, hit)
                    .filter(|e| {
                        e.kind == ElementClass::Edge
                            && e.behaviour.drag == DragAxis::Locked
                            && !e.locked
                    })
                    .and_then(|e| src.route(e.id).map(|r| (e, r)))
                {
                    if self.edge_end_at(route, w).is_none() {
                        if let Some(bend) = self.start_bend_drag(e.id, route, false, w) {
                            return bend;
                        }
                    }
                }
            }
            let roots = self.movable_selection(src);
            let duplicate = mods.alt;
            let all = if duplicate {
                roots.clone()
            } else {
                self.with_descendants(&roots)
            };
            let orig = self.rects_of(src, &all);
            return if orig.is_empty() {
                Drag::None
            } else {
                Drag::Move {
                    start: w,
                    roots,
                    moving: all.into_iter().collect(),
                    orig,
                    delta: Vec2::ZERO,
                    duplicate,
                    drop_target: None,
                }
            };
        }
        let base = if mods.shift {
            self.selection.clone()
        } else {
            Vec::new()
        };
        self.selection = base.clone();
        self.bend_editing = None;
        Drag::Marquee { start: w, base }
    }

    fn marquee_hits(&self, src: &dyn CanvasSource, r: Rect, enclosed: bool) -> Vec<ElementId> {
        let ids = if enclosed {
            self.index.query_contained(r)
        } else {
            self.index.query_rect(r)
        };
        ids.into_iter()
            .filter(|id| {
                let Some(e) = self.el(src, *id) else {
                    return false;
                };
                match e.kind {
                    ElementClass::Node => true,
                    ElementClass::Container => rect_encloses(r, e.rect),
                    ElementClass::Edge => {
                        enclosed
                            || src
                                .route(e.id)
                                .is_none_or(|route| edge::polyline_intersects_rect(route, r))
                    }
                }
            })
            .collect()
    }

    fn update_drag(
        &mut self,
        drag: &mut Drag,
        src: &dyn CanvasSource,
        resp: &egui::Response,
        mods: Modifiers,
        cur: Option<Point>,
    ) {
        let zoom = self.camera.zoom;
        match drag {
            Drag::Pan => {
                let d = resp.drag_delta();
                self.camera.pan_by_screen(d.x, d.y);
            }
            Drag::Marquee { start, base } => {
                if let Some(c) = cur {
                    let r = Rect::from_points(*start, c);
                    let hits = self.marquee_hits(src, r, mods.alt);
                    let mut sel = base.clone();
                    sel.extend(hits.into_iter().filter(|h| !base.contains(h)));
                    self.selection = sel;
                }
            }
            Drag::Move {
                start,
                roots,
                orig,
                moving,
                delta,
                duplicate,
                drop_target,
            } => {
                if let Some(c) = cur {
                    let (ax, ay) = self.drag_axes(src, roots);
                    let mut raw = c - *start;
                    if !ax {
                        raw.x = 0.0;
                    }
                    if !ay {
                        raw.y = 0.0;
                    }
                    let union = orig
                        .iter()
                        .map(|(_, r)| *r)
                        .reduce(|a, b| a.union(b))
                        .unwrap_or(Rect::ZERO);
                    let moved = union + raw;
                    let thr = GUIDE_PX / zoom;
                    let others: Vec<Rect> = self
                        .index
                        .query_rect(moved.inflate(thr, thr))
                        .into_iter()
                        .filter(|id| !moving.contains(id))
                        .filter_map(|id| self.el(src, id))
                        .filter(|e| e.kind != ElementClass::Edge)
                        .map(|e| e.rect)
                        .collect();
                    let grid = self.snapping(mods).then_some(GRID);
                    let mut snap = snap_move(moved, &others, grid, thr);
                    if !ax {
                        snap.delta.x = 0.0;
                        snap.guides.retain(|g| g.axis != Axis::Vertical);
                    }
                    if !ay {
                        snap.delta.y = 0.0;
                        snap.guides.retain(|g| g.axis != Axis::Horizontal);
                    }
                    *delta = raw + snap.delta;
                    self.guides = snap.guides;
                    *drop_target = if *duplicate {
                        None
                    } else {
                        self.container_at(src, c, moving)
                    };
                }
            }
            Drag::Resize {
                handle,
                orig,
                cur: cur_rect,
                ..
            } => {
                if let Some(mut p) = cur {
                    if self.snapping(mods) {
                        p = Point::new(snap_to_grid(p.x, GRID), snap_to_grid(p.y, GRID));
                    }
                    *cur_rect = resize_rect(*orig, *handle, p, mods.shift, mods.alt, MIN_SIZE);
                }
            }
            Drag::ResizeGroup {
                handle,
                orig_bounds,
                cur_bounds,
                ..
            } => {
                if let Some(mut p) = cur {
                    if self.snapping(mods) {
                        p = Point::new(snap_to_grid(p.x, GRID), snap_to_grid(p.y, GRID));
                    }
                    *cur_bounds =
                        resize_rect(*orig_bounds, *handle, p, mods.shift, mods.alt, MIN_SIZE);
                }
            }
            Drag::Connect { cur: c, .. }
            | Drag::Row { cur: c, .. }
            | Drag::EdgeEnd { cur: c, .. }
            | Drag::DrawConnector { cur: c, .. }
            | Drag::DraftEnd { cur: c, .. } => {
                if let Some(p) = cur {
                    *c = p;
                }
            }
            Drag::EdgeBend { route, index, .. } => {
                if let Some(p) = cur {
                    if let Some(slot) = route.get_mut(*index) {
                        *slot = self.snap_point(p, mods);
                    }
                }
            }
            Drag::None | Drag::Minimap => {}
        }
    }

    fn finish_drag(
        &mut self,
        drag: Drag,
        ui: &egui::Ui,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        let mods = ui.input(|i| i.modifiers);
        match drag {
            Drag::Row {
                owner,
                from,
                group,
                cur,
            } => {
                if let Some((to, _)) = row_gap(&src.member_rows(owner), group, cur) {
                    if to != from && to != from + 1 {
                        out.push(CanvasAction::MoveRow { owner, from, to });
                    }
                }
            }
            Drag::Move {
                roots,
                orig,
                delta,
                duplicate,
                drop_target,
                ..
            } if delta != Vec2::ZERO => {
                if duplicate {
                    out.push(CanvasAction::Duplicate {
                        ids: roots,
                        offset: delta,
                    });
                    return;
                }
                let moving: HashSet<ElementId> = orig.iter().map(|(id, _)| *id).collect();
                out.push(CanvasAction::SetRects(
                    orig.iter().map(|(id, r)| (*id, *r + delta)).collect(),
                ));
                let adopt: Vec<ElementId> = roots
                    .into_iter()
                    .filter(|id| {
                        self.el(src, *id).is_some_and(|e| {
                            e.parent != drop_target
                                && !e.parent.is_some_and(|p| moving.contains(&p))
                        })
                    })
                    .collect();
                if !adopt.is_empty() {
                    out.push(CanvasAction::Reparent {
                        ids: adopt,
                        parent: drop_target,
                    });
                }
            }
            Drag::Resize { id, orig, cur, .. } if cur != orig => {
                out.push(CanvasAction::SetRects(vec![(id, cur)]));
            }
            Drag::ResizeGroup {
                orig_bounds,
                cur_bounds,
                orig,
                ..
            } if cur_bounds != orig_bounds => {
                out.push(CanvasAction::SetRects(scale_all(
                    orig_bounds,
                    cur_bounds,
                    &orig,
                    MIN_SIZE,
                )));
            }
            Drag::Connect { from, cur, .. } => {
                if let Some(to) = self.connect_target(src, cur) {
                    out.push(CanvasAction::Connect { from, to, at: cur });
                } else if src.editable() {
                    let p = ui
                        .input(|i| i.pointer.latest_pos())
                        .unwrap_or(rect.center());
                    self.quick_add = Some(QuickAdd {
                        from,
                        at: cur,
                        pos: p,
                        query: String::new(),
                        fresh: true,
                    });
                }
            }
            Drag::EdgeEnd { edge, end, cur, .. } => {
                let current = self
                    .el(src, edge)
                    .and_then(|e| e.ends)
                    .map(|(a, b)| match end {
                        EdgeEnd::From => a,
                        EdgeEnd::To => b,
                    });
                if let Some(to) = self.connect_target(src, cur) {
                    if Some(to) != current {
                        out.push(CanvasAction::Reconnect { edge, end, to });
                    }
                }
            }
            Drag::EdgeBend {
                id,
                route,
                is_draft,
                orig,
                ..
            } if route != orig => {
                if is_draft {
                    if let Some(d) = self.draft_edge(src, id) {
                        out.push(CanvasAction::UpdateDraftEdge {
                            id,
                            from: d.from,
                            to: d.to,
                            points: route,
                        });
                    }
                } else {
                    out.push(CanvasAction::SetEdgeRoute { edge: id, route });
                }
            }
            Drag::DrawConnector {
                edge,
                from,
                start_pt,
                cur,
            } => {
                let to = self.connect_target_near(src, cur);
                if !edge.dangling {
                    match (from, to) {
                        (Some(f), Some(t)) if f != t => {
                            out.push(CanvasAction::Connect {
                                from: f,
                                to: t,
                                at: cur,
                            });
                        }
                        (Some(f), None) if src.editable() => {
                            let p = ui
                                .input(|i| i.pointer.latest_pos())
                                .unwrap_or(rect.center());
                            self.quick_add = Some(QuickAdd {
                                from: f,
                                at: cur,
                                pos: p,
                                query: String::new(),
                                fresh: true,
                            });
                        }
                        _ => {}
                    }
                    return;
                }
                let end_pt = to
                    .and_then(|t| self.outline_anchor_toward(src, t, start_pt))
                    .unwrap_or_else(|| self.snap_point(cur, mods));
                let start_pt = from
                    .and_then(|f| self.outline_anchor_toward(src, f, end_pt))
                    .unwrap_or(start_pt);
                let min_len = start_pt.distance(end_pt) * self.camera.zoom >= 6.0;
                if !min_len && !(from.is_some() && to.is_some() && from != to) {
                    return;
                }
                if let (Some(f), Some(t)) = (from, to) {
                    if f != t {
                        out.push(CanvasAction::Connect {
                            from: f,
                            to: t,
                            at: end_pt,
                        });
                        return;
                    }
                }
                out.push(CanvasAction::AddDraftEdge {
                    from,
                    to,
                    points: vec![start_pt, end_pt],
                    style_item: edge.item,
                    label: edge.label,
                    props: edge.props,
                });
            }
            Drag::DraftEnd {
                id,
                end,
                mut from,
                mut to,
                mut route,
                cur,
            } => {
                let target = self.connect_target_near(src, cur);
                let neighbor = match end {
                    EdgeEnd::From => route.get(1).copied().unwrap_or(cur),
                    EdgeEnd::To => route
                        .len()
                        .checked_sub(2)
                        .and_then(|i| route.get(i))
                        .copied()
                        .unwrap_or(cur),
                };
                let pt = target
                    .and_then(|t| self.outline_anchor_toward(src, t, neighbor))
                    .unwrap_or_else(|| self.snap_point(cur, mods));
                match end {
                    EdgeEnd::From => {
                        from = target;
                        if let Some(first) = route.first_mut() {
                            *first = pt;
                        }
                    }
                    EdgeEnd::To => {
                        to = target;
                        if let Some(last) = route.last_mut() {
                            *last = pt;
                        }
                    }
                }
                if let (Some(f), Some(t)) = (from, to) {
                    if f != t {
                        out.push(CanvasAction::PromoteDraftEdge {
                            id,
                            from: f,
                            to: t,
                            at: cur,
                            route: (route.len() > 2).then_some(route),
                        });
                        return;
                    }
                }
                out.push(CanvasAction::UpdateDraftEdge {
                    id,
                    from,
                    to,
                    points: route,
                });
            }
            _ => {}
        }
    }

    fn pointer(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        out: &mut Vec<CanvasAction>,
    ) {
        let (mods, space, press, cur, primary, secondary) = ui.input(|i| {
            (
                i.modifiers,
                i.key_down(Key::Space),
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Secondary),
            )
        });
        let cam0 = self.camera;
        let world = move |p: Pos2| cam0.screen_to_world(p.x - rect.min.x, p.y - rect.min.y);
        let zoom = self.camera.zoom;
        let editable = src.editable();

        if matches!(self.drag, Drag::Minimap) {
            if resp.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                self.drag = Drag::None;
            }
            return;
        }

        // Hover (drives the connection handles).
        let hovering_ok = editable
            && self.tool == Tool::Select
            && matches!(self.drag, Drag::None)
            && self.editing_label.is_none()
            && self.quick_add.is_none();
        self.hover = if hovering_ok && resp.hovered() {
            resp.hover_pos()
                .and_then(|h| self.hover_target(src, world(h)))
        } else if matches!(self.drag, Drag::Connect { .. }) {
            self.hover
        } else {
            None
        };

        // Start of a gesture.
        if resp.drag_started() {
            let middle = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
            if middle || space {
                self.drag = Drag::Pan;
            } else if self.tool == Tool::Hand {
                // Hand: a press on an element selects and moves it, blank canvas pans (QA-024).
                self.drag = Drag::Pan;
                if let (Some(p), true) = (press, editable) {
                    if self.hit_at(src, world(p)).is_some() {
                        let armed = self.armed_edge.take();
                        let d = self.begin_drag(src, world(p), mods, editable);
                        self.armed_edge = armed;
                        if !matches!(
                            d,
                            Drag::None
                                | Drag::Marquee { .. }
                                | Drag::Connect { .. }
                                | Drag::DrawConnector { .. }
                        ) {
                            self.drag = d;
                        }
                    }
                }
            } else if secondary && !primary {
                self.drag = Drag::None;
            } else if let (Some(p), Tool::Select) = (press, self.tool) {
                self.drag = self.begin_drag(src, world(p), mods, editable);
            }
        }

        // Update during the gesture.
        if resp.dragged() || resp.drag_stopped() {
            let mut drag = std::mem::replace(&mut self.drag, Drag::None);
            self.update_drag(&mut drag, src, resp, mods, cur.map(world));
            self.drag = drag;
        }

        // End of the gesture: commit as exactly one action.
        if resp.drag_stopped() {
            let drag = std::mem::replace(&mut self.drag, Drag::None);
            self.guides.clear();
            self.finish_drag(drag, ui, rect, src, out);
        }

        // Clicks.
        let now = ui.input(|i| i.time);
        // A click made with the keyboard (Return on the focused canvas) has no pointer position
        // and must neither take focus away from the label editor nor select anything.
        let pointer_pos = resp.interact_pointer_pos();
        if pointer_pos.is_some() && (resp.clicked() || resp.double_clicked()) {
            resp.request_focus();
        }
        if resp.double_clicked() {
            if let Some(p) = pointer_pos.filter(|_| editable) {
                let w = world(p);
                // When bend-edit mode is already active on an arrow, double-clicking an interior
                // bend vertex removes that bend point (CR-001).
                if let [only] = self.selection[..] {
                    if self.bend_editing == Some(only) {
                        if let Some(route) = self.route_of(src, only) {
                            if let Some(idx) =
                                edge::hit_interior_vertex(w, route, EDGE_END_PX / self.camera.zoom)
                            {
                                let mut next = route.to_vec();
                                next.remove(idx);
                                if let Some(d) = self.draft_edge(src, only) {
                                    out.push(CanvasAction::UpdateDraftEdge {
                                        id: d.id,
                                        from: d.from,
                                        to: d.to,
                                        points: next,
                                    });
                                } else {
                                    out.push(CanvasAction::SetEdgeRoute {
                                        edge: only,
                                        route: next,
                                    });
                                }
                                return;
                            }
                        }
                    }
                }
                if src.slot_button(w).is_some() {
                    return;
                }
                match self.hit_at(src, w) {
                    Some(id)
                        if is_draft_edge_id(id)
                            || self.el(src, id).is_some_and(|e| {
                                e.kind == ElementClass::Edge
                                    && e.behaviour.drag == DragAxis::Locked
                                    && !e.locked
                            }) =>
                    {
                        self.selection = vec![id];
                        self.bend_editing = Some(id);
                    }
                    Some(id) => {
                        self.selection = vec![id];
                        self.bend_editing = None;
                        self.start_edit(id);
                    }
                    None if now - self.last_placed > 0.6 => {
                        self.bend_editing = None;
                        if let Some(item) = self.item_to_place(src, true) {
                            out.push(CanvasAction::AddFromPalette {
                                item,
                                at: self.snap_point(w, mods),
                                parent: None,
                            });
                        }
                    }
                    None => {
                        self.bend_editing = None;
                    }
                }
            }
        } else if resp.clicked() {
            if let Some(p) = pointer_pos {
                let w = world(p);
                let placing = editable
                    && (self.armed.is_some() || self.tool == Tool::Shape)
                    && self.tool != Tool::Hand;
                if placing {
                    self.bend_editing = None;
                    if let Some(item) = self.item_to_place(src, true) {
                        let parent = self.container_at(src, w, &HashSet::new());
                        out.push(CanvasAction::AddFromPalette {
                            item,
                            at: self.snap_point(w, mods),
                            parent,
                        });
                        self.last_placed = now;
                    }
                } else if let Some(item) = src
                    .slot_button(w)
                    .filter(|_| editable && self.tool == Tool::Select)
                {
                    // A button the kind draws (Kanban's "+ Add task"): it adds, it selects nothing.
                    self.bend_editing = None;
                    out.push(CanvasAction::AddFromPalette {
                        item: item.to_owned(),
                        at: w,
                        parent: None,
                    });
                    self.last_placed = now;
                } else if self.tool == Tool::Select || self.tool == Tool::Hand {
                    match self.hit_at(src, w) {
                        None if self.tool == Tool::Hand => {}
                        Some(h) if mods.shift => {
                            self.bend_editing = None;
                            if let Some(i) = self.selection.iter().position(|x| *x == h) {
                                self.selection.remove(i);
                            } else {
                                self.selection.push(h);
                            }
                        }
                        Some(h) => {
                            if self.bend_editing != Some(h) {
                                self.bend_editing = None;
                            }
                            self.selection = vec![h];
                        }
                        None if !mods.shift => {
                            self.selection.clear();
                            self.bend_editing = None;
                        }
                        None => {}
                    }
                }
            }
        }

        let over_handle = resp.hover_pos().is_some_and(|h| {
            editable && matches!(self.drag, Drag::None) && self.handle_at(src, world(h)).is_some()
        });
        let cursor = match &self.drag {
            Drag::Pan => egui::CursorIcon::Grabbing,
            Drag::Move { .. } => egui::CursorIcon::Move,
            _ if space || self.tool == Tool::Hand => egui::CursorIcon::Grab,
            Drag::Connect { .. }
            | Drag::EdgeEnd { .. }
            | Drag::DrawConnector { .. }
            | Drag::DraftEnd { .. } => egui::CursorIcon::Crosshair,
            Drag::EdgeBend { .. } | Drag::Row { .. } => egui::CursorIcon::Grabbing,
            _ if over_handle => egui::CursorIcon::Crosshair,
            _ if editable
                && (self.armed.is_some()
                    || self.armed_edge.is_some()
                    || self.tool == Tool::Shape) =>
            {
                egui::CursorIcon::Crosshair
            }
            _ => match (resp.hover_pos(), self.selection.len()) {
                (Some(h), n) if editable && n >= 2 => self
                    .group_resize(src)
                    .and_then(|(b, _)| hit_handle(b, world(h), HANDLE_PX / zoom))
                    .map_or(egui::CursorIcon::Default, |h| match h {
                        Handle::N | Handle::S => egui::CursorIcon::ResizeVertical,
                        Handle::E | Handle::W => egui::CursorIcon::ResizeHorizontal,
                        Handle::NW | Handle::SE => egui::CursorIcon::ResizeNwSe,
                        Handle::NE | Handle::SW => egui::CursorIcon::ResizeNeSw,
                    }),
                (Some(h), 1) if editable => self
                    .el(src, self.selection[0])
                    .and_then(|e| hit_allowed_handle(e, world(h), HANDLE_PX / zoom))
                    .map_or(egui::CursorIcon::Default, |h| match h {
                        Handle::N | Handle::S => egui::CursorIcon::ResizeVertical,
                        Handle::E | Handle::W => egui::CursorIcon::ResizeHorizontal,
                        Handle::NW | Handle::SE => egui::CursorIcon::ResizeNwSe,
                        Handle::NE | Handle::SW => egui::CursorIcon::ResizeNeSw,
                    }),
                _ => egui::CursorIcon::Default,
            },
        };
        if resp.hovered() {
            ui.ctx().set_cursor_icon(cursor);
        }
    }

    // --- minimap ---------------------------------------------------------------------------

    fn minimap_rect(
        &self,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        overlays: &[egui::Rect],
    ) -> Option<egui::Rect> {
        let obstacles = src
            .elements()
            .iter()
            .filter(|e| e.kind == ElementClass::Node)
            .flat_map(|e| {
                let (x0, y0) = self.camera.world_to_screen(e.rect.origin());
                let (x1, y1) = self
                    .camera
                    .world_to_screen(Point::new(e.rect.x1, e.rect.y1));
                let shape = egui::Rect::from_two_pos(
                    rect.min + egui::vec2(x0, y0),
                    rect.min + egui::vec2(x1, y1),
                );
                // Point-like nodes can paint their label below the hit box. Reserve that text
                // area too; otherwise a minimap can avoid the dot but still cover its name.
                let label = if e.label.is_empty() || e.rect.width() > 40.0 {
                    None
                } else {
                    let text = src.measurer().measure(&e.label, 14.0, false);
                    let zoom = self.camera.zoom as f32;
                    (text.width * self.camera.zoom > f64::from(shape.width())).then(|| {
                        egui::Rect::from_center_size(
                            egui::pos2(
                                shape.center().x,
                                shape.bottom() + 5.0 * zoom + text.height as f32 * zoom / 2.0,
                            ),
                            egui::vec2(text.width as f32 * zoom, text.height as f32 * zoom),
                        )
                    })
                };
                std::iter::once(shape).chain(label)
            });
        choose_minimap_rect(
            rect,
            obstacles.chain(overlays.iter().copied().filter(|r| r.is_positive())),
        )
    }

    fn minimap_map(&self, src: &dyn CanvasSource, mm: egui::Rect) -> crate::minimap::MinimapMap {
        let vis = self.camera.visible_world(self.viewport, 0.0);
        crate::minimap::MinimapMap::new(
            self.content_bounds(src),
            vis,
            (mm.width(), mm.height()),
            6.0,
        )
    }

    fn minimap_input(&mut self, r: &egui::Response, mm: egui::Rect, src: &dyn CanvasSource) {
        if !(r.dragged() || r.clicked() || r.drag_started()) {
            return;
        }
        if r.drag_started() {
            self.drag = Drag::Minimap;
            self.minimap_drag_rect = Some(mm);
        }
        if let Some(p) = r.interact_pointer_pos() {
            let map = self.minimap_map(src, mm);
            let w = map.mini_to_world(p.x - mm.min.x, p.y - mm.min.y);
            let half = Vec2::new(f64::from(self.viewport.0), f64::from(self.viewport.1))
                / (2.0 * self.camera.zoom);
            self.camera.origin = Point::new(w.x - half.x, w.y - half.y);
        }
    }
}

#[cfg(test)]
mod minimap_placement_tests {
    use super::*;

    #[test]
    fn minimap_avoids_labels_and_stays_inside_small_viewports() {
        let viewport = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 500.0));
        let label = egui::Rect::from_min_size(egui::pos2(450.0, 420.0), egui::vec2(120.0, 20.0));
        let placement = choose_minimap_rect(viewport, std::iter::once(label)).unwrap();
        assert!(!placement.intersects(label));
        assert!(viewport.contains_rect(placement));
        let small = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 70.0));
        assert!(small.contains_rect(choose_minimap_rect(small, std::iter::empty()).unwrap()));
    }

    #[test]
    fn minimap_avoids_axis_labels_when_all_corners_are_occupied() {
        let viewport = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 600.0));
        let labels = [
            egui::Rect::from_min_max(egui::pos2(20.0, 20.0), egui::pos2(150.0, 40.0)),
            egui::Rect::from_min_max(egui::pos2(450.0, 20.0), egui::pos2(580.0, 40.0)),
            egui::Rect::from_min_max(egui::pos2(20.0, 560.0), egui::pos2(150.0, 580.0)),
            egui::Rect::from_min_max(egui::pos2(450.0, 560.0), egui::pos2(580.0, 580.0)),
        ];
        let placement = choose_minimap_rect(viewport, labels.into_iter()).unwrap();
        assert!(labels.iter().all(|label| !placement.intersects(*label)));
    }

    #[test]
    fn minimap_is_hidden_when_all_candidates_cover_content() {
        let viewport = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(300.0, 200.0));
        assert!(choose_minimap_rect(viewport, std::iter::once(viewport)).is_none());
    }
}

/// Where a row dropped at `at` lands among the rows of `group`: the gap index (before the row at
/// that index) and the line to draw there. `None` when the group has no rows.
pub(crate) fn row_gap(
    rows: &[(Rect, u32)],
    group: u32,
    at: Point,
) -> Option<(usize, (Point, Point))> {
    let mine: Vec<(usize, Rect)> = rows
        .iter()
        .enumerate()
        .filter(|(_, (_, g))| *g == group)
        .map(|(i, (r, _))| (i, *r))
        .collect();
    let (last_i, last) = *mine.last()?;
    let (to, y, r) = match mine.iter().find(|(_, r)| at.y < r.center().y) {
        Some((i, r)) => (*i, r.y0, *r),
        None => (last_i + 1, last.y1, last),
    };
    Some((to, (Point::new(r.x0, y), Point::new(r.x1, y))))
}

#[cfg(test)]
mod row_gap_tests {
    use super::row_gap;
    use kurbo::{Point, Rect};

    #[test]
    fn a_row_lands_in_the_gap_nearest_its_own_group() {
        let rows = [
            (Rect::new(0.0, 0.0, 100.0, 20.0), 0),
            (Rect::new(0.0, 20.0, 100.0, 40.0), 0),
            (Rect::new(0.0, 50.0, 100.0, 70.0), 1),
        ];
        let at = |y| row_gap(&rows, 0, Point::new(10.0, y)).map(|g| (g.0, g.1 .0.y));
        assert_eq!(at(5.0), Some((0, 0.0)));
        assert_eq!(at(25.0), Some((1, 20.0)));
        // Below the group: after its last row, never into the other group.
        assert_eq!(at(90.0), Some((2, 40.0)));
        assert!(row_gap(&rows, 7, Point::ZERO).is_none());
    }
}

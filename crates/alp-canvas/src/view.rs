//! The interactive canvas widget: navigation, selection, move/resize, snapping and the minimap.
//!
//! All geometry decisions live in the pure modules (`camera`, `hit`, `snap`, `resize`,
//! `minimap`); this file only maps egui input onto them and paints the result.

use crate::camera::Camera;
use crate::hit::HitIndex;
use crate::minimap::MinimapMap;
use crate::paint;
use crate::resize::{hit_handle, resize_rect, Handle};
use crate::snap::{snap_move, Axis, Guide};
use alp_core::{Command, Doc, ElementId, Shape, UndoStack};
use alp_render::Lod;
use egui::{Key, Modifiers, PointerButton, Pos2, Sense, Vec2 as EVec2};
use kurbo::{Point, Rect, Size, Vec2};
use std::collections::HashMap;

const GRID: f64 = 20.0;
const GUIDE_PX: f64 = 6.0;
const HANDLE_PX: f64 = 6.0;
const MIN_SIZE: Size = Size::new(24.0, 16.0);
const NUDGE_KEY: u64 = 0x4E55_4447;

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

/// Colours the canvas draws with. The app fills these from its theme; the default derives them
/// from the egui visuals so the widget works without one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasColors {
    /// Canvas background.
    pub bg: egui::Color32,
    /// Dot-grid dots.
    pub grid_dot: egui::Color32,
    /// Selection outline, handles' border and marquee.
    pub selection: egui::Color32,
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
            selection: v.selection.stroke.color,
            handle_fill: v.extreme_bg_color,
            guide: v.warn_fg_color,
            minimap_bg: v.window_fill.gamma_multiply(0.92),
            minimap_item: v.widgets.inactive.fg_stroke.color.gamma_multiply(0.6),
            minimap_border: v.window_stroke.color,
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
        ids: Vec<ElementId>,
        orig: Vec<(ElementId, Rect)>,
        delta: Vec2,
        duplicate: bool,
    },
    Resize {
        id: ElementId,
        handle: Handle,
        orig: Rect,
        cur: Rect,
    },
    Minimap,
}

#[derive(Clone, Copy)]
enum PendingFit {
    All,
    Selection,
    Zoom100,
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
    index: HitIndex<ElementId>,
    index_rev: Option<u64>,
    drag: Drag,
    guides: Vec<Guide>,
    viewport: (f32, f32),
    pending_fit: Option<PendingFit>,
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
            index: HitIndex::build(std::iter::empty()),
            index_rev: None,
            drag: Drag::None,
            guides: Vec::new(),
            viewport: (800.0, 600.0),
            pending_fit: Some(PendingFit::All),
        }
    }
}

impl CanvasView {
    /// Frame all content on the next paint (⇧⌘1).
    pub fn request_fit_all(&mut self) {
        self.pending_fit = Some(PendingFit::All);
    }

    /// Frame the selection on the next paint (⇧⌘2).
    pub fn request_fit_selection(&mut self) {
        self.pending_fit = Some(PendingFit::Selection);
    }

    /// Reset to 100 % on the next paint (⌘0).
    pub fn request_zoom_100(&mut self) {
        self.pending_fit = Some(PendingFit::Zoom100);
    }

    fn rects(&self, doc: &Doc, ids: &[ElementId]) -> Vec<(ElementId, Rect)> {
        ids.iter()
            .filter_map(|id| doc.get(*id).map(|s| (*id, s.rect)))
            .collect()
    }

    fn selection_bounds(&self, doc: &Doc) -> Option<Rect> {
        self.rects(doc, &self.selection)
            .into_iter()
            .map(|(_, r)| r)
            .reduce(|a, b| a.union(b))
    }

    fn prune_selection(&mut self, doc: &Doc) {
        self.selection.retain(|id| doc.get(*id).is_some());
    }

    /// Draw the canvas into the remaining space of `ui` and handle input.
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Doc, undo: &mut UndoStack) {
        let t0 = std::time::Instant::now();
        let avail = ui.available_rect_before_wrap();
        let (rect, resp) = ui.allocate_exact_size(avail.size(), Sense::click_and_drag());
        self.viewport = (rect.width(), rect.height());
        if self.index_rev != Some(doc.rev()) {
            self.index = HitIndex::build(doc.shapes().map(|s| (s.id, s.rect)));
            self.index_rev = Some(doc.rev());
            self.prune_selection(doc);
        }
        self.apply_pending_fit(doc);

        let mm_rect = self.minimap_rect(rect);
        let mm_resp = (self.show_minimap && !doc.is_empty()).then(|| {
            ui.interact(
                mm_rect,
                ui.make_persistent_id("alp-minimap"),
                Sense::click_and_drag(),
            )
        });

        self.navigate(ui, &resp, rect);
        self.keys(ui, &resp, doc, undo);
        self.pointer(ui, &resp, rect, doc, undo);
        if let Some(r) = &mm_resp {
            self.minimap_input(r, mm_rect, doc);
        }
        self.stats.visible = self.paint(ui, rect, doc, mm_rect);
        self.stats.build_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    fn apply_pending_fit(&mut self, doc: &Doc) {
        let Some(fit) = self.pending_fit.take() else {
            return;
        };
        let centre = (self.viewport.0 / 2.0, self.viewport.1 / 2.0);
        match fit {
            PendingFit::All => {
                if let Some(b) = doc.bounds() {
                    self.camera.fit(b, self.viewport, 48.0);
                }
            }
            PendingFit::Selection => {
                if let Some(b) = self.selection_bounds(doc) {
                    self.camera.fit(b, self.viewport, 48.0);
                }
            }
            PendingFit::Zoom100 => self.camera.set_zoom_about(centre, 1.0),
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

    fn keys(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        doc: &mut Doc,
        undo: &mut UndoStack,
    ) {
        if !(resp.has_focus() || ui.memory(|m| m.focused().is_none())) {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let consume = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        let centre = (self.viewport.0 / 2.0, self.viewport.1 / 2.0);

        if consume(cmd_shift, Key::Z) {
            undo.redo(doc);
        } else if consume(cmd, Key::Z) {
            undo.undo(doc);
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
            self.selection = doc.shapes().map(|s| s.id).collect();
        }
        if consume(cmd, Key::D) {
            self.duplicate_selection(doc, undo, Vec2::new(20.0, 20.0));
        }
        if consume(Modifiers::NONE, Key::Escape) {
            self.drag = Drag::None;
            self.guides.clear();
            self.tool = Tool::Select;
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
        if consume(Modifiers::NONE, Key::Delete) || consume(Modifiers::NONE, Key::Backspace) {
            let ids: Vec<_> = self
                .selection
                .iter()
                .copied()
                .filter(|id| doc.get(*id).is_some_and(|s| !s.locked))
                .collect();
            if !ids.is_empty() {
                let _ = undo.exec(doc, Command::Remove(ids), None);
                self.selection.clear();
            }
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
                } else {
                    let d = Vec2::new(dx * step, dy * step);
                    let sets: Vec<_> = self
                        .rects(doc, &self.selection)
                        .into_iter()
                        .filter(|(id, _)| doc.get(*id).is_some_and(|s| !s.locked))
                        .map(|(id, r)| (id, r + d))
                        .collect();
                    if !sets.is_empty() {
                        let _ = undo.exec(doc, Command::SetRects(sets), Some(NUDGE_KEY));
                    }
                }
                break;
            }
        }
    }

    fn duplicate_selection(&mut self, doc: &mut Doc, undo: &mut UndoStack, offset: Vec2) {
        let originals: Vec<Shape> = self
            .selection
            .iter()
            .filter_map(|id| doc.get(*id).cloned())
            .collect();
        if originals.is_empty() {
            return;
        }
        let clones: Vec<Shape> = originals
            .into_iter()
            .map(|mut s| {
                s.id = doc.alloc_id();
                s.rect = s.rect + offset;
                s
            })
            .collect();
        let ids = clones.iter().map(|s| s.id).collect();
        if undo.exec(doc, Command::Add(clones), None).is_ok() {
            self.selection = ids;
        }
    }

    // --- pointer ---------------------------------------------------------------------------

    fn snapping(&self, mods: Modifiers) -> bool {
        self.snap_grid ^ mods.command
    }

    fn pointer(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        rect: egui::Rect,
        doc: &mut Doc,
        undo: &mut UndoStack,
    ) {
        let (mods, space, press, cur) = ui.input(|i| {
            (
                i.modifiers,
                i.key_down(Key::Space),
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
            )
        });
        let cam0 = self.camera;
        let world = move |p: Pos2| cam0.screen_to_world(p.x - rect.min.x, p.y - rect.min.y);
        let zoom = self.camera.zoom;

        if matches!(self.drag, Drag::Minimap) {
            if resp.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                self.drag = Drag::None;
            }
            return;
        }

        // Start of a gesture.
        if resp.drag_started() {
            let middle = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
            if middle || space || self.tool == Tool::Hand {
                self.drag = Drag::Pan;
            } else if let (Some(p), Tool::Select) = (press, self.tool) {
                let w = world(p);
                let handle = (self.selection.len() == 1)
                    .then(|| self.selection[0])
                    .and_then(|id| doc.get(id).map(|s| (id, s.rect)))
                    .and_then(|(id, r)| hit_handle(r, w, HANDLE_PX / zoom).map(|h| (id, r, h)));
                if let Some((id, orig, handle)) = handle {
                    self.drag = Drag::Resize {
                        id,
                        handle,
                        orig,
                        cur: orig,
                    };
                } else if let Some(hit) = self.index.hit_point(w, 0.0) {
                    if !self.selection.contains(&hit) {
                        if mods.shift {
                            self.selection.push(hit);
                        } else {
                            self.selection = vec![hit];
                        }
                    }
                    let ids: Vec<_> = self
                        .selection
                        .iter()
                        .copied()
                        .filter(|id| doc.get(*id).is_some_and(|s| !s.locked))
                        .collect();
                    let orig = self.rects(doc, &ids);
                    self.drag = if orig.is_empty() {
                        Drag::None
                    } else {
                        Drag::Move {
                            start: w,
                            ids,
                            orig,
                            delta: Vec2::ZERO,
                            duplicate: mods.alt,
                        }
                    };
                } else {
                    let base = if mods.shift {
                        self.selection.clone()
                    } else {
                        Vec::new()
                    };
                    self.selection = base.clone();
                    self.drag = Drag::Marquee { start: w, base };
                }
            }
        }

        // Update during the gesture.
        if resp.dragged() {
            match &mut self.drag {
                Drag::Pan => {
                    let d = resp.drag_delta();
                    self.camera.pan_by_screen(d.x, d.y);
                }
                Drag::Marquee { start, base } => {
                    if let Some(c) = cur {
                        let r = Rect::from_points(*start, world(c));
                        let hits = if mods.alt {
                            self.index.query_contained(r)
                        } else {
                            self.index.query_rect(r)
                        };
                        let mut sel = base.clone();
                        sel.extend(hits.into_iter().filter(|h| !base.contains(h)));
                        self.selection = sel;
                    }
                }
                Drag::Move {
                    start,
                    ids,
                    orig,
                    delta,
                    ..
                } => {
                    if let Some(c) = cur {
                        let raw = world(c) - *start;
                        let union = orig
                            .iter()
                            .map(|(_, r)| *r)
                            .reduce(|a, b| a.union(b))
                            .unwrap_or(Rect::ZERO);
                        let moving = union + raw;
                        let thr = GUIDE_PX / zoom;
                        let others: Vec<Rect> = self
                            .index
                            .query_rect(moving.inflate(thr, thr))
                            .into_iter()
                            .filter(|id| !ids.contains(id))
                            .filter_map(|id| doc.get(id).map(|s| s.rect))
                            .collect();
                        let grid = (self.snap_grid ^ mods.command).then_some(GRID);
                        let snap = snap_move(moving, &others, grid, thr);
                        *delta = raw + snap.delta;
                        self.guides = snap.guides;
                    }
                }
                Drag::Resize {
                    handle,
                    orig,
                    cur: cur_rect,
                    ..
                } => {
                    if let Some(c) = cur {
                        let mut p = world(c);
                        if self.snap_grid ^ mods.command {
                            p = Point::new(
                                crate::snap::snap_to_grid(p.x, GRID),
                                crate::snap::snap_to_grid(p.y, GRID),
                            );
                        }
                        *cur_rect = resize_rect(*orig, *handle, p, mods.shift, mods.alt, MIN_SIZE);
                    }
                }
                Drag::None | Drag::Minimap => {}
            }
        }

        // End of the gesture: commit as exactly one undo step.
        if resp.drag_stopped() {
            let drag = std::mem::replace(&mut self.drag, Drag::None);
            self.guides.clear();
            match drag {
                Drag::Move {
                    orig,
                    delta,
                    duplicate,
                    ..
                } if delta != Vec2::ZERO => {
                    if duplicate {
                        let sources: Vec<(Shape, Rect)> = orig
                            .iter()
                            .filter_map(|(id, r)| doc.get(*id).cloned().map(|s| (s, *r)))
                            .collect();
                        let clones: Vec<Shape> = sources
                            .into_iter()
                            .map(|(mut s, r)| {
                                s.id = doc.alloc_id();
                                s.rect = r + delta;
                                s
                            })
                            .collect();
                        let ids = clones.iter().map(|s| s.id).collect();
                        if undo.exec(doc, Command::Add(clones), None).is_ok() {
                            self.selection = ids;
                        }
                    } else {
                        let sets = orig.iter().map(|(id, r)| (*id, *r + delta)).collect();
                        let _ = undo.exec(doc, Command::SetRects(sets), None);
                    }
                }
                Drag::Resize { id, orig, cur, .. } if cur != orig => {
                    let _ = undo.exec(doc, Command::SetRects(vec![(id, cur)]), None);
                }
                _ => {}
            }
        }

        // Clicks.
        if resp.clicked() {
            resp.request_focus();
            if let Some(p) = resp.interact_pointer_pos() {
                let w = world(p);
                match self.tool {
                    Tool::Select => match self.index.hit_point(w, 0.0) {
                        Some(h) if mods.shift => {
                            if let Some(i) = self.selection.iter().position(|x| *x == h) {
                                self.selection.remove(i);
                            } else {
                                self.selection.push(h);
                            }
                        }
                        Some(h) => self.selection = vec![h],
                        None if !mods.shift => self.selection.clear(),
                        None => {}
                    },
                    Tool::Shape => {
                        let (x, y) = if self.snapping(mods) {
                            (
                                crate::snap::snap_to_grid(w.x - 80.0, GRID),
                                crate::snap::snap_to_grid(w.y - 40.0, GRID),
                            )
                        } else {
                            (w.x - 80.0, w.y - 40.0)
                        };
                        let id = doc.alloc_id();
                        let shape = Shape {
                            id,
                            kind: alp_core::ShapeKind::RoundRect,
                            rect: Rect::new(x, y, x + 160.0, y + 80.0),
                            label: format!("N{}", id.0),
                            locked: false,
                        };
                        if undo.exec(doc, Command::Add(vec![shape]), None).is_ok() {
                            self.selection = vec![id];
                        }
                    }
                    Tool::Hand => {}
                }
            }
        }

        let cursor = match &self.drag {
            Drag::Pan => egui::CursorIcon::Grabbing,
            _ if space || self.tool == Tool::Hand => egui::CursorIcon::Grab,
            Drag::Move { .. } => egui::CursorIcon::Move,
            _ => match (resp.hover_pos(), self.selection.len()) {
                (Some(h), 1) => doc
                    .get(self.selection[0])
                    .and_then(|s| hit_handle(s.rect, world(h), HANDLE_PX / zoom))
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

    fn minimap_rect(&self, rect: egui::Rect) -> egui::Rect {
        let size = egui::vec2(180.0, 120.0);
        egui::Rect::from_min_size(rect.right_bottom() - size - egui::vec2(12.0, 12.0), size)
    }

    fn minimap_map(&self, doc: &Doc, mm: egui::Rect) -> MinimapMap {
        let vis = self.camera.visible_world(self.viewport, 0.0);
        MinimapMap::new(doc.bounds(), vis, (mm.width(), mm.height()), 6.0)
    }

    fn minimap_input(&mut self, r: &egui::Response, mm: egui::Rect, doc: &Doc) {
        if !(r.dragged() || r.clicked() || r.drag_started()) {
            return;
        }
        if r.drag_started() {
            self.drag = Drag::Minimap;
        }
        if let Some(p) = r.interact_pointer_pos() {
            let map = self.minimap_map(doc, mm);
            let w = map.mini_to_world(p.x - mm.min.x, p.y - mm.min.y);
            let half = Vec2::new(f64::from(self.viewport.0), f64::from(self.viewport.1))
                / (2.0 * self.camera.zoom);
            self.camera.origin = Point::new(w.x - half.x, w.y - half.y);
        }
    }

    // --- painting --------------------------------------------------------------------------

    fn preview(&self) -> HashMap<ElementId, Rect> {
        match &self.drag {
            Drag::Move {
                orig,
                delta,
                duplicate: false,
                ..
            } => orig.iter().map(|(id, r)| (*id, *r + *delta)).collect(),
            Drag::Resize { id, cur, .. } => HashMap::from([(*id, *cur)]),
            _ => HashMap::new(),
        }
    }

    fn paint(&self, ui: &egui::Ui, rect: egui::Rect, doc: &Doc, mm_rect: egui::Rect) -> usize {
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        let col = self
            .colors
            .unwrap_or_else(|| CanvasColors::from_visuals(visuals));
        painter.rect_filled(rect, 0.0, col.bg);
        let cam = &self.camera;
        let origin = rect.min;
        let to_screen = |p: Point| {
            let (x, y) = cam.world_to_screen(p);
            Pos2::new(origin.x + x, origin.y + y)
        };

        self.paint_grid(&painter, rect, col.grid_dot);

        // Visible elements only, with a 10 % margin (§8.1).
        let vis = cam.visible_world(self.viewport, 0.10);
        let ids = self.index.query_rect(vis);
        let preview = self.preview();
        let scene = alp_core::demo::build_scene(doc, &ids, &preview, Lod::for_zoom(cam.zoom));
        let mut shapes = Vec::new();
        paint::scene_shapes(&scene, cam, origin, ui.ctx(), &mut shapes);
        painter.extend(shapes);

        // Overlay: selection, handles, guides, marquee (never exported).
        let sel_color = col.selection;
        let rect_of = |id: &ElementId| {
            preview
                .get(id)
                .copied()
                .or_else(|| doc.get(*id).map(|s| s.rect))
        };
        for id in &self.selection {
            if let Some(r) = rect_of(id) {
                let sr = egui::Rect::from_two_pos(
                    to_screen(Point::new(r.x0, r.y0)),
                    to_screen(Point::new(r.x1, r.y1)),
                );
                painter.rect_stroke(
                    sr,
                    0.0,
                    egui::Stroke::new(1.5, sel_color),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if let Drag::Move {
            orig,
            delta,
            duplicate: true,
            ..
        } = &self.drag
        {
            for (_, r) in orig {
                let r = *r + *delta;
                let sr = egui::Rect::from_two_pos(
                    to_screen(Point::new(r.x0, r.y0)),
                    to_screen(Point::new(r.x1, r.y1)),
                );
                painter.rect_stroke(
                    sr,
                    0.0,
                    egui::Stroke::new(1.0, sel_color),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if let [only] = self.selection.as_slice() {
            if let Some(r) = rect_of(only) {
                for h in Handle::ALL {
                    let c = to_screen(h.position(r));
                    let hr = egui::Rect::from_center_size(c, egui::vec2(8.0, 8.0));
                    painter.rect_filled(hr, 1.0, col.handle_fill);
                    painter.rect_stroke(
                        hr,
                        1.0,
                        egui::Stroke::new(1.5, sel_color),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        for g in &self.guides {
            let (a, b) = match g.axis {
                Axis::Vertical => (Point::new(g.pos, g.from), Point::new(g.pos, g.to)),
                Axis::Horizontal => (Point::new(g.from, g.pos), Point::new(g.to, g.pos)),
            };
            painter.line_segment(
                [to_screen(a), to_screen(b)],
                egui::Stroke::new(1.0, col.guide),
            );
        }
        if let Drag::Marquee { start, .. } = &self.drag {
            if let Some(c) = ui.input(|i| i.pointer.interact_pos()) {
                let a = to_screen(*start);
                let m = egui::Rect::from_two_pos(a, c);
                painter.rect_filled(m, 0.0, sel_color.gamma_multiply(0.12));
                painter.rect_stroke(
                    m,
                    0.0,
                    egui::Stroke::new(1.0, sel_color),
                    egui::StrokeKind::Inside,
                );
            }
        }

        if self.show_minimap && !doc.is_empty() {
            self.paint_minimap(&painter, doc, mm_rect, &col);
        }
        ids.len()
    }

    fn paint_grid(&self, painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
        let mut step = GRID;
        while step * self.camera.zoom < 12.0 {
            step *= 5.0;
        }
        if step * self.camera.zoom > 4000.0 {
            return;
        }
        let vis = self.camera.visible_world(self.viewport, 0.0);
        let (x0, x1) = (
            (vis.x0 / step).floor() as i64,
            (vis.x1 / step).ceil() as i64,
        );
        let (y0, y1) = (
            (vis.y0 / step).floor() as i64,
            (vis.y1 / step).ceil() as i64,
        );
        if (x1 - x0) * (y1 - y0) > 40_000 {
            return;
        }
        let c = color.gamma_multiply(0.35);
        let mut mesh = egui::Mesh::default();
        for iy in y0..=y1 {
            for ix in x0..=x1 {
                let (sx, sy) = self
                    .camera
                    .world_to_screen(Point::new(ix as f64 * step, iy as f64 * step));
                let p = Pos2::new(rect.min.x + sx, rect.min.y + sy);
                mesh.add_colored_rect(egui::Rect::from_center_size(p, egui::vec2(1.6, 1.6)), c);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    fn paint_minimap(
        &self,
        painter: &egui::Painter,
        doc: &Doc,
        mm: egui::Rect,
        col: &CanvasColors,
    ) {
        painter.rect_filled(mm, 4.0, col.minimap_bg);
        painter.rect_stroke(
            mm,
            4.0,
            egui::Stroke::new(1.0, col.minimap_border),
            egui::StrokeKind::Inside,
        );
        let map = self.minimap_map(doc, mm);
        let mut mesh = egui::Mesh::default();
        let c = col.minimap_item;
        let stride = (doc.len() / 20_000).max(1);
        for s in doc.shapes().step_by(stride) {
            let a = map.world_to_mini(Point::new(s.rect.x0, s.rect.y0));
            let b = map.world_to_mini(Point::new(s.rect.x1, s.rect.y1));
            let r = egui::Rect::from_two_pos(
                mm.min + egui::vec2(a.0, a.1),
                mm.min + egui::vec2(b.0, b.1),
            );
            mesh.add_colored_rect(r.expand2(egui::vec2(0.4, 0.4)), c);
        }
        painter.with_clip_rect(mm).add(egui::Shape::mesh(mesh));
        let (x, y, w, h) = map.viewport_rect_mini();
        let vr = egui::Rect::from_min_size(mm.min + egui::vec2(x, y), egui::vec2(w, h));
        painter.with_clip_rect(mm).rect_stroke(
            vr,
            0.0,
            egui::Stroke::new(1.5, col.selection),
            egui::StrokeKind::Inside,
        );
    }
}

/// Export the whole document as SVG, from the same scene the canvas draws (§8.11).
pub fn export_svg(doc: &Doc) -> Option<String> {
    let bounds = doc.bounds()?.inflate(48.0, 48.0);
    let ids: Vec<_> = doc.shapes().map(|s| s.id).collect();
    let scene = alp_core::demo::build_scene(doc, &ids, &HashMap::new(), Lod::Full);
    Some(alp_render::svg::to_svg(&scene, bounds))
}

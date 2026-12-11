//! Painting: grid, scene, selection and connection overlays, minimap, and SVG export.

use super::{handle_sides, to_egui, CanvasColors, CanvasView, Drag, DropHint};
use crate::handles::{self, Side};
use crate::resize::Handle;
use crate::snap::Axis;
use crate::source::{CanvasSource, ElementClass};
use crate::{edge, paint};
use alp_core::ElementId;
use alp_render::Lod;
use egui::{Pos2, Stroke};
use kurbo::{Point, Rect};
use std::collections::{HashMap, HashSet};

const STEM_PX: f32 = 1.5;

impl CanvasView {
    /// Rects that override the stored geometry while a move or resize is in progress.
    pub(super) fn preview(&self) -> HashMap<ElementId, Rect> {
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

    fn screen_rect(r: Rect, cam: &crate::camera::Camera, origin: Pos2) -> egui::Rect {
        egui::Rect::from_two_pos(
            to_egui(Point::new(r.x0, r.y0), cam, origin),
            to_egui(Point::new(r.x1, r.y1), cam, origin),
        )
    }

    pub(super) fn paint(
        &self,
        ui: &egui::Ui,
        rect: egui::Rect,
        src: &dyn CanvasSource,
        mm_rect: egui::Rect,
    ) -> usize {
        let painter = ui.painter_at(rect);
        let col = self
            .colors
            .unwrap_or_else(|| CanvasColors::from_visuals(ui.visuals()));
        painter.rect_filled(rect, 0.0, col.bg);
        let cam = &self.camera;
        let origin = rect.min;
        let editable = src.editable();
        let sc = |p: Point| to_egui(p, cam, origin);

        self.paint_grid(&painter, rect, col.grid_dot);
        if src.elements().is_empty() {
            paint_empty_state(&painter, rect, &col, ui.ctx());
        }

        // Visible elements only, with a 10 % margin (§8.1).
        let vis = cam.visible_world(self.viewport, 0.10);
        let mut ids = self.index.query_rect(vis);
        let preview = self.preview();
        if !preview.is_empty() {
            // Edges attached to a moving element are redrawn by the source.
            let mut have: HashSet<ElementId> = ids.iter().copied().collect();
            for id in preview.keys() {
                for e in self.edges_of.get(id).into_iter().flatten() {
                    if have.insert(*e) {
                        ids.push(*e);
                    }
                }
            }
            ids.sort_by_key(|id| self.pos.get(id).copied().unwrap_or(usize::MAX));
        }
        let scene = src.scene(&ids, &preview, Lod::for_zoom(cam.zoom));
        let mut shapes = Vec::new();
        paint::paint_scene(&scene, cam, origin, ui.ctx(), &mut shapes);
        painter.extend(shapes);

        // Overlay: selection, handles, guides, marquee (never exported).
        let sel = col.accent;
        let wash = col.selection_fill;
        let rect_of = |id: &ElementId| {
            preview
                .get(id)
                .copied()
                .or_else(|| self.el(src, *id).map(|e| e.rect))
        };
        let route_pts = |id: ElementId| -> Option<Vec<Pos2>> {
            src.route(id)
                .filter(|r| r.len() >= 2)
                .map(|r| r.iter().map(|p| sc(*p)).collect())
        };

        // Drop targets: a container that would adopt the dragged elements, or whatever a palette
        // item hovers over.
        let hint = match &self.drag {
            Drag::Move {
                drop_target: Some(c),
                ..
            } => Some(DropHint::Container(*c)),
            _ => self.drop_hint,
        };
        match hint {
            Some(DropHint::Container(c)) => {
                if let Some(r) = rect_of(&c) {
                    let sr = Self::screen_rect(r, cam, origin);
                    painter.rect_filled(sr, 0.0, wash);
                    painter.rect_stroke(sr, 0.0, Stroke::new(2.0, sel), egui::StrokeKind::Inside);
                }
            }
            Some(DropHint::Edge(e)) => {
                if let Some(pts) = route_pts(e) {
                    painter.add(egui::Shape::line(
                        pts,
                        Stroke::new(4.0, sel.gamma_multiply(0.6)),
                    ));
                }
            }
            None => {}
        }

        for id in &self.selection {
            let Some(e) = self.el(src, *id) else { continue };
            if e.kind == ElementClass::Edge {
                if let Some(pts) = route_pts(*id) {
                    painter.add(egui::Shape::line(pts, Stroke::new(2.5, sel)));
                }
            } else if let Some(r) = rect_of(id) {
                painter.rect_stroke(
                    Self::screen_rect(r, cam, origin).expand(2.0),
                    3.0,
                    Stroke::new(1.5, sel),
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
                painter.rect_stroke(
                    Self::screen_rect(*r + *delta, cam, origin),
                    0.0,
                    Stroke::new(1.0, sel),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if editable {
            if let [only] = self.selection.as_slice() {
                let el = self.el(src, *only);
                if el.is_some_and(|e| e.kind == ElementClass::Edge) {
                    if let Some(r) = src.route(*only).filter(|r| r.len() >= 2) {
                        for p in [r[0], r[r.len() - 1]] {
                            painter.circle(sc(p), 4.5, col.handle_fill, Stroke::new(1.5, sel));
                        }
                    }
                }
                // Resize handles: only the sides the element's behaviour allows.
                if let (Some(e), Some(r)) = (el, rect_of(only)) {
                    for h in Handle::ALL {
                        if !e.behaviour.resize.contains(handle_sides(h)) {
                            continue;
                        }
                        let c = sc(h.position(r));
                        let hr = egui::Rect::from_center_size(c, egui::vec2(8.0, 8.0));
                        painter.rect_filled(hr, 2.0, col.handle_fill);
                        painter.rect_stroke(
                            hr,
                            2.0,
                            Stroke::new(1.5, sel),
                            egui::StrokeKind::Inside,
                        );
                        painter.rect_stroke(
                            hr,
                            2.0,
                            Stroke::new(1.0, egui::Color32::from_black_alpha(48)),
                            egui::StrokeKind::Outside,
                        );
                    }
                }
            }
        }

        // Connection handles on the hovered element (§8.5).
        if let Some(r) = self
            .hover
            .filter(|_| editable && matches!(self.drag, Drag::None))
            .and_then(|h| rect_of(&h))
        {
            for side in Side::ALL {
                let a = sc(handles::outline_anchor(r, side));
                let c = sc(handles::connection_handle(r, side, cam.zoom));
                painter.line_segment([a, c], Stroke::new(STEM_PX, sel.gamma_multiply(0.6)));
                painter.circle(
                    c,
                    (handles::HANDLE_DIAMETER_PX / 2.0) as f32,
                    col.handle_fill,
                    Stroke::new(1.5, sel),
                );
            }
        }

        // Rubber band of a connector or a dragged edge end.
        let band = match &self.drag {
            Drag::Connect { from_pt, cur, .. } => Some((*from_pt, *cur)),
            Drag::EdgeEnd { fixed, cur, .. } => Some((*fixed, *cur)),
            _ => None,
        };
        if let Some((a, b)) = band {
            let (pa, pb) = (sc(a), sc(b));
            painter.line_segment([pa, pb], Stroke::new(2.0, sel));
            painter.circle_filled(pb, 3.5, sel);
            if let Some(t) = self.connect_target(src, b).and_then(|t| rect_of(&t)) {
                painter.rect_stroke(
                    Self::screen_rect(t, cam, origin),
                    0.0,
                    Stroke::new(2.5, sel),
                    egui::StrokeKind::Outside,
                );
            }
        }

        // Where a dragged or new element would land in a structured kind.
        if let Some((a, b)) = self.drop_line {
            painter.line_segment([sc(a), sc(b)], Stroke::new(3.0, sel));
            painter.circle_filled(sc(a), 3.5, sel);
            painter.circle_filled(sc(b), 3.5, sel);
        }

        for g in &self.guides {
            let (a, b) = match g.axis {
                Axis::Vertical => (Point::new(g.pos, g.from), Point::new(g.pos, g.to)),
                Axis::Horizontal => (Point::new(g.from, g.pos), Point::new(g.to, g.pos)),
            };
            painter.line_segment([sc(a), sc(b)], Stroke::new(1.0, col.guide));
        }
        if let Drag::Marquee { start, .. } = &self.drag {
            if let Some(c) = ui.input(|i| i.pointer.interact_pos()) {
                let m = egui::Rect::from_two_pos(sc(*start), c);
                painter.rect_filled(m, 0.0, wash);
                painter.rect_stroke(m, 0.0, Stroke::new(1.0, sel), egui::StrokeKind::Inside);
            }
        }

        if self.show_minimap && !src.elements().is_empty() {
            self.paint_minimap(&painter, src, mm_rect, &col);
        }
        ids.len()
    }

    fn paint_grid(&self, painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
        let zoom = self.camera.zoom;
        let mut step = super::GRID;
        while step * zoom < 12.0 {
            step *= 5.0;
        }
        if step * zoom > 4000.0 {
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
        // Dots fade in as the screen step grows from 12 to 24 px; every fifth is a touch larger.
        let fade = (((step * zoom - 12.0) / 12.0).clamp(0.0, 1.0)) as f32;
        let fade = if step == super::GRID { fade } else { 1.0 };
        let c = color.gamma_multiply(fade.max(0.35));
        let majors = step == super::GRID && zoom >= 1.0;
        let mut mesh = egui::Mesh::default();
        for iy in y0..=y1 {
            for ix in x0..=x1 {
                let (sx, sy) = self
                    .camera
                    .world_to_screen(Point::new(ix as f64 * step, iy as f64 * step));
                let p = Pos2::new(rect.min.x + sx, rect.min.y + sy);
                let d = if majors && ix % 5 == 0 && iy % 5 == 0 {
                    2.8
                } else {
                    2.0
                };
                mesh.add_colored_rect(egui::Rect::from_center_size(p, egui::vec2(d, d)), c);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    fn paint_minimap(
        &self,
        painter: &egui::Painter,
        src: &dyn CanvasSource,
        mm: egui::Rect,
        col: &CanvasColors,
    ) {
        painter.add(
            egui::Shadow {
                offset: [0, 2],
                blur: 8,
                spread: 0,
                color: egui::Color32::from_black_alpha(36),
            }
            .as_shape(mm, 8.0),
        );
        painter.rect_filled(mm, 8.0, col.minimap_bg);
        painter.rect_stroke(
            mm,
            8.0,
            Stroke::new(1.0, col.minimap_border),
            egui::StrokeKind::Inside,
        );
        let map = self.minimap_map(src, mm);
        let mut mesh = egui::Mesh::default();
        let c = col.minimap_item;
        let els = src.elements();
        let stride = (els.len() / 20_000).max(1);
        for e in els.iter().step_by(stride) {
            if e.kind == ElementClass::Edge {
                continue;
            }
            let a = map.world_to_mini(Point::new(e.rect.x0, e.rect.y0));
            let b = map.world_to_mini(Point::new(e.rect.x1, e.rect.y1));
            let r = egui::Rect::from_two_pos(
                mm.min + egui::vec2(a.0, a.1),
                mm.min + egui::vec2(b.0, b.1),
            );
            mesh.add_colored_rect(r.expand2(egui::vec2(0.4, 0.4)), c);
        }
        let inner = mm.shrink(3.0);
        painter.with_clip_rect(inner).add(egui::Shape::mesh(mesh));
        let (x, y, w, h) = map.viewport_rect_mini();
        let vr = egui::Rect::from_min_size(mm.min + egui::vec2(x, y), egui::vec2(w, h));
        let clipped = painter.with_clip_rect(mm);
        clipped.rect_filled(vr, 0.0, col.accent.gamma_multiply(0.08));
        clipped.rect_stroke(
            vr,
            0.0,
            Stroke::new(1.5, col.accent),
            egui::StrokeKind::Inside,
        );
    }
}

const EMPTY_HINT: &str =
    "Drag a shape from the palette, or double-click to add one. \u{2318}2 shows the Mermaid code.";
/// Width of the empty-canvas lotus, in points.
const MOTIF_SIZE: f32 = 140.0;

/// Outline of a pointed petal (two circular arcs) with its base at the origin and its tip
/// `len` above it, `half_width` wide at the belly.
fn petal(len: f32, half_width: f32) -> Vec<egui::Vec2> {
    let rho = (len * len / 4.0 + half_width * half_width) / (2.0 * half_width);
    let theta0 = (len / (2.0 * rho)).asin();
    let steps = 14;
    let mut pts = Vec::with_capacity(steps * 2 + 2);
    for side in [-1.0f32, 1.0] {
        let cx = -side * (rho - half_width);
        for i in 0..=steps {
            let t = if side < 0.0 {
                -theta0 + 2.0 * theta0 * i as f32 / steps as f32
            } else {
                theta0 - 2.0 * theta0 * i as f32 / steps as f32
            };
            pts.push(egui::vec2(
                cx + side * rho * t.cos(),
                -len / 2.0 + rho * t.sin(),
            ));
        }
    }
    pts
}

/// Empty-canvas state (§7.8): a faint eight-petal lotus and a hint. Painted only; it has no
/// accessibility node and is never part of an export (F.11).
fn paint_empty_state(
    painter: &egui::Painter,
    rect: egui::Rect,
    col: &CanvasColors,
    ctx: &egui::Context,
) {
    let c = rect.center() - egui::vec2(0.0, 20.0);
    let outer = MOTIF_SIZE / 2.0;
    let stroke = Stroke::new(1.5, col.motif);
    for (len, width, phase) in [
        (outer, outer * 0.30, 0.0f32),
        (outer * 0.55, outer * 0.17, 0.5),
    ] {
        let base = petal(len, width);
        for k in 0..8 {
            let ang = (k as f32 + phase) * std::f32::consts::TAU / 8.0;
            let (sin, cos) = ang.sin_cos();
            let pts: Vec<Pos2> = base
                .iter()
                .map(|v| c + egui::vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos))
                .collect();
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
    }
    painter.circle_stroke(c, outer * 0.12, stroke);
    let galley = ctx.fonts_mut(|f| {
        f.layout(
            EMPTY_HINT.to_owned(),
            egui::FontId::proportional(13.0),
            col.hint_text,
            360.0,
        )
    });
    let pos = Pos2::new(c.x - galley.size().x / 2.0, c.y + outer + 20.0);
    painter.galley(pos, galley, col.hint_text);
}

/// Export the whole diagram as SVG, from the same scene the canvas draws (§8.11). `None` for an
/// empty diagram.
pub fn export_scene_svg(src: &dyn CanvasSource) -> Option<String> {
    let bounds = src.bounds().or_else(|| {
        src.elements()
            .iter()
            .map(|e| e.rect)
            .reduce(|a, b| a.union(b))
    })?;
    let bounds = bounds.inflate(48.0, 48.0);
    let ids: Vec<_> = src.elements().iter().map(|e| e.id).collect();
    let scene = src.scene(&ids, &HashMap::new(), Lod::Full);
    Some(alp_render::svg::to_svg(&scene, bounds))
}

/// The midpoint of an edge route, where its label sits.
pub(super) fn label_anchor(route: Option<&[Point]>, rect: Rect) -> Point {
    route
        .and_then(edge::polyline_midpoint)
        .unwrap_or_else(|| rect.center())
}

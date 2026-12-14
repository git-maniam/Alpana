//! Painting: grid, scene, selection and connection overlays, minimap, and SVG export.

use super::{handle_sides, to_egui, CanvasColors, CanvasView, Drag, DropHint};
use crate::handles::{self, Side};
use crate::resize::{scale_all, Handle};
use crate::snap::{Axis, GuideKind};
use crate::source::{CanvasSource, EdgeEnd, ElementClass};
use crate::{edge, paint};
use alp_core::{is_draft_edge_id, ElementId, PropKey, PropValue};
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
            Drag::ResizeGroup {
                orig_bounds,
                cur_bounds,
                orig,
                ..
            } => scale_all(*orig_bounds, *cur_bounds, orig, super::MIN_SIZE)
                .into_iter()
                .collect(),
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
        mm_rect: Option<egui::Rect>,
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

        self.paint_grid(&painter, rect, &col);
        if src.elements().is_empty() && src.draft_edges().is_empty() {
            paint_empty_state(&painter, rect, &col, ui.ctx());
        } else {
            trace_reset(ui.ctx());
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
        let lod = match (src.adaptive_labels(), Lod::for_zoom(cam.zoom)) {
            (true, Lod::Plain) => Lod::Bars,
            (_, lod) => lod,
        };
        let mut scene = src.scene(&ids, &preview, lod);
        if src.adaptive_labels() {
            adapt_labels(&mut scene, cam, origin, ui.ctx());
        }
        let mut shapes = Vec::new();
        paint::paint_scene(&scene, cam, origin, ui.ctx(), &mut shapes);
        painter.extend(shapes);

        // Paint temporary draft connectors (CR-002) with their style, arrowhead, and unattached rings.
        let active_bend_id = match &self.drag {
            Drag::EdgeBend { id, .. } => Some(*id),
            _ => None,
        };
        let active_draft_end = match &self.drag {
            Drag::DraftEnd { id, .. } => Some(*id),
            _ => None,
        };
        for d in src.draft_edges() {
            if active_bend_id == Some(d.id) || active_draft_end == Some(d.id) {
                continue;
            }
            let pts: Vec<Pos2> = d.points.iter().map(|p| sc(*p)).collect();
            let base_col = col.guide;
            paint_styled_polyline(&painter, &pts, &d.props, base_col, cam.zoom as f32);
            if let (Some(&p0), None) = (pts.first(), d.from) {
                painter.circle(p0, 5.0, col.handle_fill, Stroke::new(1.8, col.guide));
            }
            if let (Some(&pn), None) = (pts.last(), d.to) {
                painter.circle(pn, 5.0, col.handle_fill, Stroke::new(1.8, col.guide));
            }
        }

        // Overlay: selection, handles, guides, marquee (never exported).
        let sel = col.accent;
        let wash = sel.gamma_multiply(0.08);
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
                    painter.rect_filled(sr, 4.0, wash);
                    painter.rect_stroke(sr, 4.0, Stroke::new(1.5, sel), egui::StrokeKind::Inside);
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
            if is_draft_edge_id(*id) {
                if let Some(d) = self.draft_edge(src, *id) {
                    if active_bend_id != Some(d.id) && active_draft_end != Some(d.id) {
                        let pts: Vec<Pos2> = d.points.iter().map(|p| sc(*p)).collect();
                        painter.add(egui::Shape::line(pts, Stroke::new(2.5, sel)));
                    }
                }
                continue;
            }
            let Some(e) = self.el(src, *id) else { continue };
            if e.kind == ElementClass::Edge {
                if active_bend_id != Some(*id) {
                    if let Some(pts) = route_pts(*id) {
                        painter.add(egui::Shape::line(pts, Stroke::new(2.5, sel)));
                    }
                }
            } else if let Some(r) = rect_of(id) {
                painter.rect_stroke(
                    Self::screen_rect(r, cam, origin).expand(3.0),
                    4.0,
                    Stroke::new(1.5, sel),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if let Drag::EdgeBend { route, index, .. } = &self.drag {
            let pts: Vec<Pos2> = route.iter().map(|p| sc(*p)).collect();
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.5, sel)));
            if let Some(&v) = pts.get(*index) {
                painter.circle(v, 5.0, sel, Stroke::new(1.5, col.handle_fill));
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
                if active_bend_id != Some(*only) && active_draft_end != Some(*only) {
                    if let Some(d) = self.draft_edge(src, *only) {
                        if self.bend_editing == Some(*only) {
                            paint_edge_bend_handles(&painter, &d.points, &sc, col.handle_fill, sel);
                        } else if let (Some(&p0), Some(&pn)) = (d.points.first(), d.points.last()) {
                            painter.circle(sc(p0), 4.5, col.handle_fill, Stroke::new(1.5, sel));
                            painter.circle(sc(pn), 4.5, col.handle_fill, Stroke::new(1.5, sel));
                        }
                    } else if let Some((e, r)) = self
                        .el(src, *only)
                        .filter(|e| e.kind == ElementClass::Edge)
                        .and_then(|e| src.route(*only).map(|r| (e, r)))
                        .filter(|(_, r)| r.len() >= 2)
                    {
                        if self.bend_editing == Some(*only)
                            && e.behaviour.drag == crate::source::DragAxis::Locked
                            && !e.locked
                        {
                            paint_edge_bend_handles(&painter, r, &sc, col.handle_fill, sel);
                        } else {
                            for p in [r[0], r[r.len() - 1]] {
                                painter.circle(sc(p), 4.5, col.handle_fill, Stroke::new(1.5, sel));
                            }
                        }
                    }
                }
                let el = self.el(src, *only);
                // Resize handles: only the sides the element's behaviour allows.
                if let (Some(e), Some(r)) = (el, rect_of(only)) {
                    for h in Handle::ALL {
                        if !e.behaviour.resize.contains(handle_sides(h)) {
                            continue;
                        }
                        let c = sc(h.position(r));
                        let hr = egui::Rect::from_center_size(c, egui::vec2(8.0, 8.0));
                        painter.rect_filled(hr, 1.5, col.handle_fill);
                        painter.rect_stroke(
                            hr,
                            1.5,
                            Stroke::new(1.5, sel),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
        }
        // Eight handles on the union bounds of a multi-selection of plain nodes.
        if editable {
            let bounds = match &self.drag {
                Drag::ResizeGroup { cur_bounds, .. } => Some(*cur_bounds),
                _ => self.group_resize(src).map(|(b, _)| b),
            };
            if let Some(b) = bounds {
                painter.rect_stroke(
                    Self::screen_rect(b, cam, origin).expand(3.0),
                    4.0,
                    Stroke::new(1.0, sel),
                    egui::StrokeKind::Outside,
                );
                for h in Handle::ALL {
                    let hr = egui::Rect::from_center_size(sc(h.position(b)), egui::vec2(8.0, 8.0));
                    painter.rect_filled(hr, 1.5, col.handle_fill);
                    painter.rect_stroke(hr, 1.5, Stroke::new(1.5, sel), egui::StrokeKind::Inside);
                }
            }
        }

        // Connection handles on the hovered element (§8.5).
        let hovered = self
            .hover
            .filter(|_| editable && matches!(self.drag, Drag::None));
        if hovered.is_none() {
            bloom_reset(ui.ctx());
        }
        if let Some((h, r)) = hovered.and_then(|h| rect_of(&h).map(|r| (h, r))) {
            // The handles bloom (scale 0.6 to 1, fading in) over 0.12 s when the hover starts.
            let bloom = bloom_progress(ui.ctx(), h);
            let scale = 0.6 + 0.4 * bloom;
            let fade = |c: egui::Color32| c.gamma_multiply(bloom);
            for side in Side::ALL {
                let a = sc(handles::outline_anchor(r, side));
                let full = sc(handles::connection_handle(r, side, cam.zoom));
                let c = a + (full - a) * scale;
                painter.line_segment([a, c], Stroke::new(STEM_PX, fade(sel.gamma_multiply(0.6))));
                painter.circle(
                    c,
                    (handles::HANDLE_DIAMETER_PX / 2.0) as f32 * scale,
                    fade(col.handle_fill),
                    Stroke::new(1.5, fade(sel)),
                );
            }
        }

        // Rubber band of a connector, armed edge draw, or dragged edge end.
        match &self.drag {
            Drag::Connect { from_pt, cur, .. }
            | Drag::EdgeEnd {
                fixed: from_pt,
                cur,
                ..
            } => {
                let (pa, pb) = (sc(*from_pt), sc(*cur));
                painter.line_segment([pa, pb], Stroke::new(2.0, sel));
                painter.circle_filled(pb, 3.5, sel);
                if let Some(t) = self.connect_target(src, *cur).and_then(|t| rect_of(&t)) {
                    painter.rect_stroke(
                        Self::screen_rect(t, cam, origin),
                        0.0,
                        Stroke::new(2.5, sel),
                        egui::StrokeKind::Outside,
                    );
                }
            }
            Drag::DrawConnector {
                edge,
                from,
                start_pt,
                cur,
            } => {
                let to = self.connect_target_near(src, *cur);
                let end_w = to
                    .and_then(|t| self.outline_anchor_toward(src, t, *start_pt))
                    .unwrap_or(*cur);
                let start_w = from
                    .and_then(|f| self.outline_anchor_toward(src, f, end_w))
                    .unwrap_or(*start_pt);
                let pts = [sc(start_w), sc(end_w)];
                paint_styled_polyline(&painter, &pts, &edge.props, sel, cam.zoom as f32);
                painter.circle_filled(pts[0], 3.5, sel);
                painter.circle_filled(pts[1], 3.5, sel);
                for target in from.iter().copied().chain(to) {
                    if let Some(t) = rect_of(&target) {
                        painter.rect_stroke(
                            Self::screen_rect(t, cam, origin).expand(2.0),
                            3.0,
                            Stroke::new(2.5, sel),
                            egui::StrokeKind::Outside,
                        );
                    }
                }
            }
            Drag::DraftEnd {
                id,
                end,
                route,
                cur,
                ..
            } => {
                let target = self.connect_target_near(src, *cur);
                let mut preview_pts = route.clone();
                let neighbor = match end {
                    EdgeEnd::From => preview_pts.get(1).copied().unwrap_or(*cur),
                    EdgeEnd::To => preview_pts
                        .len()
                        .checked_sub(2)
                        .and_then(|i| preview_pts.get(i))
                        .copied()
                        .unwrap_or(*cur),
                };
                let snapped_end = target
                    .and_then(|t| self.outline_anchor_toward(src, t, neighbor))
                    .unwrap_or(*cur);
                match end {
                    EdgeEnd::From => {
                        if let Some(first) = preview_pts.first_mut() {
                            *first = snapped_end;
                        }
                    }
                    EdgeEnd::To => {
                        if let Some(last) = preview_pts.last_mut() {
                            *last = snapped_end;
                        }
                    }
                }
                let spts: Vec<Pos2> = preview_pts.iter().map(|p| sc(*p)).collect();
                let props = self
                    .draft_edge(src, *id)
                    .map(|d| d.props.as_slice())
                    .unwrap_or(&[]);
                paint_styled_polyline(&painter, &spts, props, sel, cam.zoom as f32);
                painter.circle_filled(sc(snapped_end), 4.0, sel);
                if let Some(t) = target.and_then(|id| rect_of(&id)) {
                    painter.rect_stroke(
                        Self::screen_rect(t, cam, origin).expand(2.0),
                        3.0,
                        Stroke::new(2.5, sel),
                        egui::StrokeKind::Outside,
                    );
                }
            }
            _ => {
                // Subtle snap target outline while hovering in Edge Drawing mode (CR-002).
                if editable && self.armed_edge.is_some() && matches!(self.drag, Drag::None) {
                    if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                        let w = self
                            .camera
                            .screen_to_world(p.x - rect.min.x, p.y - rect.min.y);
                        if let Some(t) =
                            self.connect_target_near(src, w).and_then(|id| rect_of(&id))
                        {
                            painter.rect_stroke(
                                Self::screen_rect(t, cam, origin).expand(2.0),
                                3.0,
                                Stroke::new(2.0, sel.gamma_multiply(0.75)),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }
                }
            }
        }

        // Where a dragged or new element would land in a structured kind.
        if let Some((a, b)) = self.drop_line {
            painter.line_segment([sc(a), sc(b)], Stroke::new(3.0, sel));
            painter.circle_filled(sc(a), 3.5, sel);
            painter.circle_filled(sc(b), 3.5, sel);
        }

        for g in &self.guides {
            let stroke = Stroke::new(1.0, col.guide);
            if g.kind == GuideKind::Gap {
                // Equal-spacing marker: a segment across the gap with an end tick on each side.
                let (a, b) = match g.axis {
                    Axis::Vertical => (Point::new(g.from, g.pos), Point::new(g.to, g.pos)),
                    Axis::Horizontal => (Point::new(g.pos, g.from), Point::new(g.pos, g.to)),
                };
                let (pa, pb) = (sc(a), sc(b));
                let tick = match g.axis {
                    Axis::Vertical => egui::vec2(0.0, 4.0),
                    Axis::Horizontal => egui::vec2(4.0, 0.0),
                };
                painter.line_segment([pa, pb], stroke);
                painter.line_segment([pa - tick, pa + tick], stroke);
                painter.line_segment([pb - tick, pb + tick], stroke);
                continue;
            }
            let (a, b) = match g.axis {
                Axis::Vertical => (Point::new(g.pos, g.from), Point::new(g.pos, g.to)),
                Axis::Horizontal => (Point::new(g.from, g.pos), Point::new(g.to, g.pos)),
            };
            painter.line_segment([sc(a), sc(b)], stroke);
        }
        if let Drag::Marquee { start, .. } = &self.drag {
            if let Some(c) = ui.input(|i| i.pointer.interact_pos()) {
                let m = egui::Rect::from_two_pos(sc(*start), c);
                painter.rect_filled(m, 0.0, wash);
                painter.rect_stroke(m, 0.0, Stroke::new(1.0, sel), egui::StrokeKind::Inside);
            }
        }

        if let Some(mm_rect) = mm_rect {
            self.paint_minimap(&painter, src, mm_rect, &col);
        }
        ids.len()
    }

    fn paint_grid(&self, painter: &egui::Painter, rect: egui::Rect, col: &CanvasColors) {
        let color = col.grid_dot;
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
        // Dots fade in as the screen step grows from 12 to 24 px; every fifth is a touch larger and
        // carries one of the eight pigments, like the coloured pulli of a floor kolam.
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
                if majors && ix % 5 == 0 && iy % 5 == 0 {
                    add_dot(&mut mesh, p, 1.5, c);
                } else {
                    add_dot(&mut mesh, p, 1.0, c);
                }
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
        // Frosted Glass Minimap: translucent fill, specular top rim, 12 pt radius, subtle shadow.
        let r = 12.0;
        let is_dark = col.minimap_bg.r() < 128;
        let shadow = egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: egui::Color32::from_black_alpha(if is_dark { 75 } else { 22 }),
        };
        painter.add(shadow.as_shape(mm, egui::CornerRadius::same(12)));
        painter.rect_filled(mm, r, col.minimap_bg);
        let rim = if is_dark {
            egui::Color32::from_white_alpha(38)
        } else {
            egui::Color32::from_white_alpha(190)
        };
        painter.line_segment(
            [
                Pos2::new(mm.left() + 8.0, mm.top() + 0.5),
                Pos2::new(mm.right() - 8.0, mm.top() + 0.5),
            ],
            Stroke::new(1.0, rim),
        );
        painter.rect_stroke(
            mm,
            r,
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
        clipped.rect_filled(vr, 2.0, col.accent.gamma_multiply(0.06));
        clipped.rect_stroke(
            vr,
            2.0,
            Stroke::new(1.5, col.accent),
            egui::StrokeKind::Inside,
        );
    }
}

/// Enlarge architecture labels to a legible screen size when zoomed out. Keep the first label
/// where enlarged labels would overlap, leaving the exported scene and geometry unchanged.
fn adapt_labels(
    scene: &mut alp_render::Scene,
    cam: &crate::camera::Camera,
    origin: Pos2,
    ctx: &egui::Context,
) {
    const MIN_LABEL_PX: f32 = 8.0;
    if cam.zoom <= 0.0 {
        return;
    }
    let mut occupied = Vec::<egui::Rect>::new();
    scene.prims.retain_mut(|prim| {
        let alp_render::Prim::Text {
            center,
            text,
            size,
            bold,
            ..
        } = prim
        else {
            return true;
        };
        let px = (*size * cam.zoom) as f32;
        if px >= MIN_LABEL_PX {
            return true;
        }
        let (x, y) = cam.world_to_screen(*center);
        let font = crate::diagram_font_weight(ctx, MIN_LABEL_PX, *bold);
        let galley =
            ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.clone(), font, egui::Color32::WHITE));
        let pos = Pos2::new(origin.x + x, origin.y + y);
        let bounds = egui::Align2::CENTER_CENTER
            .anchor_size(pos, galley.size())
            .expand(1.0);
        if occupied.iter().any(|other| other.intersects(bounds)) {
            return false;
        }
        occupied.push(bounds);
        *size = f64::from(MIN_LABEL_PX) / cam.zoom;
        true
    });
}

/// A round dot as an 8-segment triangle fan (centre plus eight rim vertices).
fn add_dot(mesh: &mut egui::Mesh, centre: Pos2, radius: f32, color: egui::Color32) {
    const SEGMENTS: u32 = 8;
    let base = mesh.vertices.len() as u32;
    mesh.vertices.reserve(SEGMENTS as usize + 1);
    mesh.indices.reserve(SEGMENTS as usize * 3);
    mesh.colored_vertex(centre, color);
    for i in 0..SEGMENTS {
        let a = i as f32 * std::f32::consts::TAU / SEGMENTS as f32;
        let (sin, cos) = a.sin_cos();
        mesh.colored_vertex(centre + egui::vec2(cos, sin) * radius, color);
    }
    for i in 0..SEGMENTS {
        mesh.add_triangle(base, base + 1 + i, base + 1 + (i + 1) % SEGMENTS);
    }
}

const EMPTY_HINT: [(&str, f32); 2] = [
    (
        "Drag a shape from the palette, or double-click to add one.",
        13.0,
    ),
    ("\u{2318}2 shows the Mermaid code.", 11.0),
];
/// Hue indices of the canvas colour palette ([`CanvasColors::hues`], in the app theme's order).
const HUE_VERMILION: usize = 0;
const HUE_TURMERIC: usize = 1;
const HUE_LOTUS: usize = 4;
const HUE_MARIGOLD: usize = 6;
/// Width of the empty-canvas lotus, in points.
const MOTIF_SIZE: f32 = 140.0;
/// How far above the canvas centre the lotus sits, in points.
const MOTIF_LIFT: f32 = 24.0;
/// Length of the empty-state trace, in seconds (dots 0-150 ms, outer petals 150-600, inner petals
/// 600-800, centre ring 800-900).
const TRACE_SECS: f64 = 0.9;
/// Repaint interval while an animation runs (a delayed request, so test harnesses that wait for
/// immediate repaints still settle).
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);
/// Duration of the connection-handle bloom, in seconds.
const BLOOM_SECS: f64 = 0.12;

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

/// Progress of the connection-handle bloom for the hovered element `id`: 0 when the hover starts,
/// 1 after 0.12 s (always 1 under reduce-motion). Asks for repaints only while it runs.
fn bloom_progress(ctx: &egui::Context, id: ElementId) -> f32 {
    if crate::reduce_motion() {
        return 1.0;
    }
    let key = egui::Id::unique("alp-handle-bloom");
    let now = ctx.input(|i| i.time);
    let start = ctx.data_mut(
        |d| match d.get_temp::<Option<(ElementId, f64)>>(key).flatten() {
            Some((e, t)) if e == id => t,
            _ => {
                d.insert_temp(key, Some((id, now)));
                now
            }
        },
    );
    let t = ((now - start) / BLOOM_SECS).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint_after(FRAME);
    }
    // Ease out.
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Forgets the bloom so the next hover blooms again.
fn bloom_reset(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove_temp::<Option<(ElementId, f64)>>(egui::Id::unique("alp-handle-bloom"))
    });
}

/// Seconds since the empty-state trace began, or `None` when it is static (reduce-motion, or
/// the debug-only `ALPANA_NO_TRACE` variable, which lets screenshots show the finished lotus).
fn trace_elapsed(ctx: &egui::Context) -> Option<f64> {
    #[cfg(debug_assertions)]
    if std::env::var_os("ALPANA_NO_TRACE").is_some() {
        return None;
    }
    if crate::reduce_motion() {
        return None;
    }
    let key = egui::Id::unique("alp-lotus-trace");
    let now = ctx.input(|i| i.time);
    let start = ctx.data_mut(|d| match d.get_temp::<f64>(key) {
        Some(t) => t,
        None => {
            d.insert_temp(key, now);
            now
        }
    });
    Some(now - start)
}

/// Forgets the trace start, so an emptied document traces again.
fn trace_reset(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<f64>(egui::Id::unique("alp-lotus-trace")));
}

/// Fraction `(t - from) / (to - from)` of a stage, clamped, with smooth easing.
fn stage(t: f64, from: f64, to: f64) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

/// Paints the first `p` (0 to 1) of the closed outline `pts` as a line; the whole outline,
/// closed, at `p = 1`.
fn trace_outline(painter: &egui::Painter, pts: Vec<Pos2>, p: f32, stroke: Stroke) {
    if p >= 1.0 {
        painter.add(egui::Shape::closed_line(pts, stroke));
        return;
    }
    if p <= 0.0 || pts.len() < 2 {
        return;
    }
    let segs = pts.len();
    let at = p * segs as f32;
    let whole = at.floor() as usize;
    let mut out: Vec<Pos2> = (0..=whole).map(|i| pts[i % segs]).collect();
    let (a, b) = (pts[whole % segs], pts[(whole + 1) % segs]);
    out.push(a + (b - a) * at.fract());
    painter.add(egui::Shape::line(out, stroke));
}

/// Empty-canvas state (§7.8): a lotus drawn once as a kolam (eight pulli dots, outer and inner
/// petals, a centre ring and a bindu) and a two-line hint. Painted only; it has no accessibility
/// node and is never part of an export (F.11).
fn paint_empty_state(
    painter: &egui::Painter,
    rect: egui::Rect,
    col: &CanvasColors,
    ctx: &egui::Context,
) {
    let c = rect.center() - egui::vec2(0.0, MOTIF_LIFT);
    let outer = MOTIF_SIZE / 2.0;
    // Colour system v2: the lotus is drawn in pigments (lotus-pink outer petals, marigold inner
    // petals, turmeric centre, a dot of every hue, a vermilion bindu), soft enough to stay a
    // background drawing behind the hint.
    let pigment = |i: usize, a: f32| col.hues[i].gamma_multiply(a);
    let outer_stroke = Stroke::new(1.6, pigment(HUE_LOTUS, 0.70));
    let inner_stroke = Stroke::new(1.5, pigment(HUE_MARIGOLD, 0.70));
    let ring_stroke = Stroke::new(1.5, pigment(HUE_TURMERIC, 0.80));
    let elapsed = trace_elapsed(ctx);
    let t = elapsed.unwrap_or(TRACE_SECS);
    if t < TRACE_SECS {
        ctx.request_repaint_after(FRAME);
    }

    // Pulli dots: eight on a ring between the outer petal tips, fading in one after another.
    let ring = outer * 0.86;
    for k in 0..8 {
        let ang = (k as f32 + 0.5) * std::f32::consts::TAU / 8.0;
        let p = c + egui::vec2(ang.sin(), -ang.cos()) * ring;
        let from = 0.150 * k as f64 / 8.0 * 0.5;
        let alpha = stage(t, from, from + 0.075);
        if alpha > 0.0 {
            let mut mesh = egui::Mesh::default();
            add_dot(&mut mesh, p, 1.75, pigment(k, 0.85 * alpha));
            painter.add(egui::Shape::mesh(mesh));
        }
    }

    // Petals: outer ring 150-600 ms, inner ring 600-800 ms, each petal starting a little after
    // the one before.
    for (len, width, phase, from, to, stroke) in [
        (outer, outer * 0.30, 0.0f32, 0.150, 0.600, outer_stroke),
        (outer * 0.55, outer * 0.17, 0.5, 0.600, 0.800, inner_stroke),
    ] {
        let base = petal(len, width);
        let each = (to - from) * 0.5;
        for k in 0..8 {
            let start = from + (to - from - each) * k as f64 / 7.0;
            let p = stage(t, start, start + each);
            let ang = (k as f32 + phase) * std::f32::consts::TAU / 8.0;
            let (sin, cos) = ang.sin_cos();
            let pts: Vec<Pos2> = base
                .iter()
                .map(|v| c + egui::vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos))
                .collect();
            trace_outline(painter, pts, p, stroke);
        }
    }

    // Centre ring 800-900 ms, then the bindu.
    let ring_p = stage(t, 0.800, 0.900);
    let circle: Vec<Pos2> = (0..24)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 24.0;
            c + egui::vec2(a.sin(), -a.cos()) * (outer * 0.12)
        })
        .collect();
    trace_outline(painter, circle, ring_p, ring_stroke);
    if ring_p > 0.0 {
        let mut mesh = egui::Mesh::default();
        add_dot(&mut mesh, c, 2.5, pigment(HUE_VERMILION, 0.9 * ring_p));
        painter.add(egui::Shape::mesh(mesh));
    }

    // Hint: two painted lines under the lotus.
    let mut y = c.y + outer + 24.0;
    for (text, size) in EMPTY_HINT {
        let galley = ctx.fonts_mut(|f| {
            f.layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(size),
                col.hint_text,
            )
        });
        let h = galley.size().y;
        painter.galley(
            Pos2::new(c.x - galley.size().x / 2.0, y),
            galley,
            col.hint_text,
        );
        y += h + 4.0;
    }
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

/// Draw endpoint circles, interior bend vertices, and segment midpoint handles on a selected
/// connector (CR-001).
fn paint_edge_bend_handles(
    painter: &egui::Painter,
    route: &[Point],
    sc: &impl Fn(Point) -> Pos2,
    fill: egui::Color32,
    accent: egui::Color32,
) {
    if route.len() < 2 {
        return;
    }
    for p in [route[0], route[route.len() - 1]] {
        painter.circle(sc(p), 4.5, fill, Stroke::new(1.5, accent));
    }
    for v in &route[1..route.len() - 1] {
        painter.circle(sc(*v), 4.5, accent, Stroke::new(1.5, fill));
    }
    for seg in route.windows(2) {
        let mid = sc(seg[0].midpoint(seg[1]));
        painter.circle(
            mid,
            3.0,
            fill.gamma_multiply(0.9),
            Stroke::new(1.2, accent.gamma_multiply(0.75)),
        );
    }
}

/// Draw a connector preview or temporary draft connector matching its palette edge properties
/// (solid/thick/dotted line + end/start arrowhead).
fn paint_styled_polyline(
    painter: &egui::Painter,
    pts: &[Pos2],
    props: &[(PropKey, PropValue)],
    color: egui::Color32,
    zoom: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let prop_str = |key: &str| {
        props
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_str())
    };
    let line = prop_str("line").unwrap_or("solid");
    let end_marker = prop_str("end_marker")
        .or_else(|| prop_str("end_arrow"))
        .or_else(|| prop_str("arrow"))
        .unwrap_or("arrow");
    let start_marker = prop_str("start_marker")
        .or_else(|| prop_str("start_arrow"))
        .unwrap_or("none");
    let width = match line {
        "thick" => (3.5 * zoom).clamp(2.5, 6.0),
        "invisible" => 1.2,
        _ => (2.0 * zoom).clamp(1.5, 4.0),
    };
    let stroke_color = if line == "invisible" {
        color.gamma_multiply(0.45)
    } else {
        color
    };
    if matches!(line, "dotted" | "dashed" | "invisible") {
        let (dash, gap) = if line == "dotted" {
            (4.0, 4.0)
        } else {
            (8.0, 5.0)
        };
        for seg in pts.windows(2) {
            painter.add(egui::Shape::dashed_line(
                seg,
                Stroke::new(width, stroke_color),
                dash,
                gap,
            ));
        }
    } else {
        painter.add(egui::Shape::line(
            pts.to_vec(),
            Stroke::new(width, stroke_color),
        ));
    }
    if !matches!(end_marker, "none" | "open") {
        let a = pts[pts.len() - 2];
        let b = pts[pts.len() - 1];
        paint_arrowhead(painter, a, b, stroke_color, end_marker);
    }
    if !matches!(start_marker, "none" | "open") {
        paint_arrowhead(painter, pts[1], pts[0], stroke_color, start_marker);
    }
}

fn paint_arrowhead(
    painter: &egui::Painter,
    from: Pos2,
    tip: Pos2,
    color: egui::Color32,
    kind: &str,
) {
    let dir = tip - from;
    let len = dir.length();
    if len < 1.0 {
        return;
    }
    let u = dir / len;
    let perp = egui::vec2(-u.y, u.x);
    match kind {
        "circle" => {
            painter.circle_filled(tip - u * 4.0, 4.0, color);
        }
        "cross" => {
            let c = tip - u * 5.0;
            let d1 = u * 4.0 + perp * 4.0;
            let d2 = u * 4.0 - perp * 4.0;
            painter.line_segment([c - d1, c + d1], Stroke::new(1.8, color));
            painter.line_segment([c - d2, c + d2], Stroke::new(1.8, color));
        }
        _ => {
            let back = tip - u * 9.0;
            painter.add(egui::Shape::convex_polygon(
                vec![tip, back + perp * 4.5, back - perp * 4.5],
                color,
                Stroke::NONE,
            ));
        }
    }
}

#[cfg(test)]
mod adaptive_label_tests {
    use super::*;
    use alp_render::{Color, Prim, Scene};

    fn label(x: f64, text: &str) -> Prim {
        Prim::Text {
            center: Point::new(x, 0.0),
            text: text.into(),
            size: 14.0,
            color: Color(0, 0, 0, 255),
            bold: false,
        }
    }

    #[test]
    fn zoomed_out_labels_are_legible_and_overlaps_are_omitted() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let cam = crate::camera::Camera {
            origin: Point::ZERO,
            zoom: 0.27,
        };
        let mut scene = Scene {
            prims: vec![
                label(0.0, "Users"),
                label(2.0, "Overlap"),
                label(500.0, "Database"),
            ],
        };
        adapt_labels(&mut scene, &cam, Pos2::ZERO, &ctx);
        assert_eq!(scene.prims.len(), 2);
        assert!(scene.prims.iter().all(
            |p| matches!(p, Prim::Text { size, .. } if (*size * cam.zoom - 8.0).abs() < 1e-9)
        ));
        let mut normal = Scene {
            prims: vec![label(0.0, "Users"), label(2.0, "Overlap")],
        };
        adapt_labels(
            &mut normal,
            &crate::camera::Camera::default(),
            Pos2::ZERO,
            &ctx,
        );
        assert_eq!(normal.prims.len(), 2);
    }
}

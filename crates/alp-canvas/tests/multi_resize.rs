//! Multi-selection (group) resize and smart zoom, as egui_kittest tests of `CanvasView`.

use alp_canvas::camera::Camera;
use alp_canvas::{CanvasAction, CanvasElement, CanvasSource, CanvasView, DemoSource, ElementClass};
use alp_core::layout::{ElementBehaviour, ResizeEdges};
use alp_core::{ElementId, Palette};
use alp_render::text::{ApproxMeasurer, TextMeasurer};
use alp_render::{Lod, Scene};
use egui::{Event, Key, Modifiers, Pos2};
use egui_kittest::Harness;
use kurbo::{Point, Rect};
use std::collections::HashMap;

// --- harness over the demo document (real undo stack) --------------------------------------

struct St {
    view: CanvasView,
    src: DemoSource,
    origin: Pos2,
    log: Vec<CanvasAction>,
}

/// 3x3 grid of 160x80 shapes with 40 pt gaps; world (-100,-100) at the canvas top-left, zoom 1.
fn setup() -> Harness<'static, St> {
    let st = St {
        view: CanvasView::default(),
        src: DemoSource::grid(9),
        origin: Pos2::ZERO,
        log: Vec::new(),
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_ui_state(
            |ui, st: &mut St| {
                st.origin = ui.available_rect_before_wrap().min;
                for a in st.view.show(ui, &st.src) {
                    st.log.push(a.clone());
                    let created = st.src.apply(a, None);
                    if !created.is_empty() {
                        st.view.set_selection(created);
                    }
                    ui.ctx().request_repaint();
                }
            },
            st,
        );
    h.run();
    {
        let st = h.state_mut();
        st.view.camera = Camera {
            origin: Point::new(-100.0, -100.0),
            zoom: 1.0,
        };
        st.view.snap_grid = false;
    }
    h.run();
    h
}

fn screen(h: &Harness<'_, St>, x: f64, y: f64) -> Pos2 {
    let (sx, sy) = h.state().view.camera.world_to_screen(Point::new(x, y));
    h.state().origin + egui::vec2(sx, sy)
}

fn rect_of(h: &Harness<'_, St>, i: usize) -> Rect {
    h.state().src.doc().shapes().nth(i).unwrap().rect
}

fn id(h: &Harness<'_, St>, i: usize) -> ElementId {
    h.state().src.doc().shapes().nth(i).unwrap().id
}

fn button(h: &Harness<'_, St>, pos: Pos2, pressed: bool, mods: Modifiers) {
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: mods,
    });
}

fn click(h: &mut Harness<'_, St>, world: (f64, f64), mods: Modifiers) {
    let pos = screen(h, world.0, world.1);
    h.event(Event::ModifiersChanged(mods));
    h.hover_at(pos);
    button(h, pos, true, mods);
    button(h, pos, false, mods);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run();
}

fn drag(h: &mut Harness<'_, St>, from: (f64, f64), to: (f64, f64), mods: Modifiers) {
    let (from, to) = (screen(h, from.0, from.1), screen(h, to.0, to.1));
    h.event(Event::ModifiersChanged(mods));
    h.hover_at(from);
    button(h, from, true, mods);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
    }
    button(h, to, false, mods);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run();
}

/// Select shapes 0 and 1 (A at 0..160, B at 200..360, both 0..80): union 0,0 to 360,80.
fn select_two(h: &mut Harness<'_, St>) {
    click(h, (80.0, 40.0), Modifiers::NONE);
    click(h, (280.0, 40.0), Modifiers::SHIFT);
    assert_eq!(h.state().view.selection.len(), 2);
    h.state_mut().log.clear();
}

fn set_rects(log: &[CanvasAction]) -> Vec<Vec<(ElementId, Rect)>> {
    log.iter()
        .filter_map(|a| match a {
            CanvasAction::SetRects(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn se_handle_of_two_nodes_emits_one_set_rects_and_one_undo_step() {
    let mut h = setup();
    select_two(&mut h);
    let (a0, b0) = (rect_of(&h, 0), rect_of(&h, 1));
    // Union is (0,0)-(360,80); drag its SE corner to double the width, 1.5x the height.
    drag(&mut h, (360.0, 80.0), (720.0, 120.0), Modifiers::NONE);
    let log = std::mem::take(&mut h.state_mut().log);
    let sets = set_rects(&log);
    assert_eq!(sets.len(), 1, "one SetRects: {log:?}");
    assert_eq!(sets[0].len(), 2);
    assert_eq!(rect_of(&h, 0), Rect::new(0.0, 0.0, 320.0, 120.0));
    assert_eq!(rect_of(&h, 1), Rect::new(400.0, 0.0, 720.0, 120.0));
    assert_eq!(h.state().src.undo_stack().len(), 1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!((rect_of(&h, 0), rect_of(&h, 1)), (a0, b0));
}

#[test]
fn shift_keeps_the_aspect_of_the_group_bounds() {
    let mut h = setup();
    select_two(&mut h);
    // Union 360x80; shift-drag SE by a mostly horizontal move: uniform 2x scale.
    drag(&mut h, (360.0, 80.0), (720.0, 100.0), Modifiers::SHIFT);
    assert_eq!(rect_of(&h, 0), Rect::new(0.0, 0.0, 320.0, 160.0));
    assert_eq!(rect_of(&h, 1), Rect::new(400.0, 0.0, 720.0, 160.0));
}

#[test]
fn dragging_a_member_body_still_moves_the_whole_selection() {
    let mut h = setup();
    select_two(&mut h);
    // Drag a member body: both move (existing behaviour), no resize.
    drag(&mut h, (80.0, 40.0), (80.0, 140.0), Modifiers::NONE);
    let sets = set_rects(&std::mem::take(&mut h.state_mut().log));
    assert_eq!(sets.len(), 1);
    assert_eq!(rect_of(&h, 0), Rect::new(0.0, 100.0, 160.0, 180.0));
}

#[test]
fn a_single_selection_still_resizes_alone() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    drag(&mut h, (160.0, 80.0), (200.0, 120.0), Modifiers::NONE);
    assert_eq!(rect_of(&h, 0), Rect::new(0.0, 0.0, 200.0, 120.0));
    assert_eq!(id(&h, 0), h.state().view.selection[0]);
}

// --- a selection that must not show group handles ------------------------------------------

const A: ElementId = ElementId(1);
const B: ElementId = ElementId(2);
const K: ElementId = ElementId(3);
const E: ElementId = ElementId(4);

/// Two nodes, a container and an edge between the nodes.
struct Mini {
    els: Vec<CanvasElement>,
    route: Vec<Point>,
    palette: Palette,
}

fn el(id: ElementId, rect: Rect, kind: ElementClass) -> CanvasElement {
    CanvasElement {
        id,
        rect,
        kind,
        locked: false,
        parent: None,
        label: String::new(),
        ends: None,
        behaviour: ElementBehaviour::NODE,
    }
}

impl Mini {
    fn new() -> Self {
        let mut edge = el(E, Rect::new(160.0, 40.0, 300.0, 40.0), ElementClass::Edge);
        edge.ends = Some((A, B));
        edge.behaviour = ElementBehaviour::EDGE;
        Self {
            els: vec![
                el(
                    K,
                    Rect::new(0.0, 300.0, 200.0, 400.0),
                    ElementClass::Container,
                ),
                el(A, Rect::new(0.0, 0.0, 160.0, 80.0), ElementClass::Node),
                el(B, Rect::new(300.0, 0.0, 460.0, 80.0), ElementClass::Node),
                edge,
            ],
            route: vec![Point::new(160.0, 40.0), Point::new(300.0, 40.0)],
            palette: Palette::default(),
        }
    }
}

impl CanvasSource for Mini {
    fn revision(&self) -> u64 {
        1
    }
    fn elements(&self) -> &[CanvasElement] {
        &self.els
    }
    fn route(&self, edge: ElementId) -> Option<&[Point]> {
        (edge == E).then_some(self.route.as_slice())
    }
    fn scene(&self, _: &[ElementId], _: &HashMap<ElementId, Rect>, _: Lod) -> Scene {
        Scene::new()
    }
    fn palette(&self) -> &Palette {
        &self.palette
    }
    fn editable(&self) -> bool {
        true
    }
    fn measurer(&self) -> &dyn TextMeasurer {
        &ApproxMeasurer
    }
    fn bounds(&self) -> Option<Rect> {
        self.els.iter().map(|e| e.rect).reduce(|a, b| a.union(b))
    }
}

struct M {
    view: CanvasView,
    src: Mini,
    origin: Pos2,
    size: egui::Vec2,
    log: Vec<CanvasAction>,
}

fn mini(selection: Vec<ElementId>, edit: impl FnOnce(&mut Mini)) -> Harness<'static, M> {
    let mut src = Mini::new();
    edit(&mut src);
    let st = M {
        view: CanvasView::default(),
        src,
        origin: Pos2::ZERO,
        size: egui::Vec2::ZERO,
        log: Vec::new(),
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_ui_state(
            |ui, st: &mut M| {
                st.origin = ui.available_rect_before_wrap().min;
                st.size = ui.available_rect_before_wrap().size();
                let a = st.view.show(ui, &st.src);
                st.log.extend(a);
            },
            st,
        );
    h.run();
    let st = h.state_mut();
    st.view.camera = Camera {
        origin: Point::new(-100.0, -100.0),
        zoom: 1.0,
    };
    st.view.snap_grid = false;
    st.view.show_minimap = false;
    st.view.set_selection(selection);
    h.run();
    h
}

/// Drag from the SE corner of the union of A and B (460,80) by (+100,+60); true if it resized.
fn group_resize_happens(h: &mut Harness<'_, M>) -> bool {
    let at = |h: &Harness<'_, M>, x: f64, y: f64| {
        let (sx, sy) = h.state().view.camera.world_to_screen(Point::new(x, y));
        h.state().origin + egui::vec2(sx, sy)
    };
    let (from, to) = (at(h, 460.0, 80.0), at(h, 560.0, 140.0));
    h.hover_at(from);
    button_m(h, from, true);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
    }
    button_m(h, to, false);
    h.run();
    // A move keeps every width; only a resize changes one.
    h.state().log.iter().any(|a| match a {
        CanvasAction::SetRects(r) => r.iter().any(|(id, r)| {
            let w = h
                .state()
                .src
                .els
                .iter()
                .find(|e| e.id == *id)
                .unwrap()
                .rect
                .width();
            (r.width() - w).abs() > 1e-6
        }),
        _ => false,
    })
}

fn button_m(h: &Harness<'_, M>, pos: Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

#[test]
fn two_plain_nodes_show_group_handles() {
    let mut h = mini(vec![A, B], |_| {});
    assert!(group_resize_happens(&mut h));
    let sets: Vec<_> = h
        .state()
        .log
        .iter()
        .filter(|a| matches!(a, CanvasAction::SetRects(_)))
        .collect();
    assert_eq!(sets.len(), 1);
}

#[test]
fn a_selection_with_an_edge_has_no_group_handles() {
    let mut h = mini(vec![A, B, E], |_| {});
    assert!(!group_resize_happens(&mut h));
}

#[test]
fn a_selection_with_a_container_has_no_group_handles() {
    let mut h = mini(vec![A, B, K], |_| {});
    assert!(!group_resize_happens(&mut h));
}

#[test]
fn a_locked_or_partly_resizable_member_disables_group_handles() {
    let mut h = mini(vec![A, B], |s| s.els[1].locked = true);
    assert!(!group_resize_happens(&mut h));
    let mut h = mini(vec![A, B], |s| {
        s.els[2].behaviour.resize = ResizeEdges::E | ResizeEdges::W;
    });
    assert!(!group_resize_happens(&mut h));
}

// --- smart zoom ----------------------------------------------------------------------------

fn frame(h: &mut Harness<'_, M>) {
    h.run();
}

#[test]
fn smart_zoom_toggles_between_fit_and_100_and_keeps_the_pointer_anchor() {
    let mut h = mini(vec![], |_| {});
    // Zoom 1: fits all (content is 460x400 in a ~1000x700 view, fit is capped only for Fit All,
    // so the smart fit magnifies).
    h.state_mut().view.request_smart_zoom(None);
    frame(&mut h);
    let fitted = h.state().view.camera.zoom;
    assert!((fitted - 1.0).abs() > 0.05, "fit changed zoom: {fitted}");
    // Now not at 100 %: goes to 100 % with the world point under the pointer unchanged.
    let origin = h.state().origin;
    let p = origin + egui::vec2(300.0, 200.0);
    let cam = h.state().view.camera;
    let before = cam.screen_to_world(300.0, 200.0);
    h.state_mut().view.request_smart_zoom(Some(p));
    frame(&mut h);
    let cam = h.state().view.camera;
    assert!((cam.zoom - 1.0).abs() < 1e-9);
    let after = cam.screen_to_world(300.0, 200.0);
    assert!(before.distance(after) < 1e-6, "{before:?} vs {after:?}");
    // And back again.
    h.state_mut().view.request_smart_zoom(Some(p));
    frame(&mut h);
    assert!((h.state().view.camera.zoom - fitted).abs() < 1e-9);
}

#[test]
fn smart_zoom_without_a_point_anchors_the_view_centre() {
    let mut h = mini(vec![], |_| {});
    h.state_mut().view.request_smart_zoom(None);
    frame(&mut h);
    let cam = h.state().view.camera;
    assert!((cam.zoom - 1.0).abs() > 0.05);
    let vp = (h.state().size.x, h.state().size.y);
    let ctr = h.state().view.camera.visible_world(vp, 0.0).center();
    h.state_mut().view.request_smart_zoom(None);
    frame(&mut h);
    let cam = h.state().view.camera;
    assert!((cam.zoom - 1.0).abs() < 1e-9);
    let ctr2 = cam.visible_world(vp, 0.0).center();
    assert!(ctr.distance(ctr2) < 1e-3, "{ctr:?} vs {ctr2:?}");
}

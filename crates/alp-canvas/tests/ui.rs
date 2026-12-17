//! egui_kittest interaction tests for `CanvasView` (spec §8.2–§8.4).

use alp_canvas::camera::Camera;
use alp_canvas::{CanvasAction, CanvasView, DemoSource, Tool};
use alp_core::ElementId;
use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, TouchPhase};
use egui_kittest::Harness;
use kurbo::{Point, Rect};

/// Undo key the test host uses to coalesce arrow-key nudges into one step.
const NUDGE_KEY: u64 = 0x4E55_4447;

/// A minimal host: applies every action the canvas emits to the demo document, as the app does.
struct St {
    view: CanvasView,
    src: DemoSource,
    origin: Pos2,
    /// Every action emitted so far.
    log: Vec<CanvasAction>,
    /// Apply the next `SetRects` with the nudge undo key.
    nudge: bool,
}

/// 3×3 grid of 160×80 shapes with 40 pt gaps; camera at zoom 1 with world (-100,-100) at the
/// top-left, so a world point `p` is at screen `p + (100, 100)` relative to the canvas.
fn setup() -> Harness<'static, St> {
    let st = St {
        view: CanvasView::default(),
        src: DemoSource::grid(9),
        origin: Pos2::ZERO,
        log: Vec::new(),
        nudge: false,
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_ui_state(
            |ui, st: &mut St| {
                st.origin = ui.available_rect_before_wrap().min;
                let actions = st.view.show(ui, &st.src);
                for a in actions {
                    st.log.push(a.clone());
                    let key =
                        (st.nudge && matches!(a, CanvasAction::SetRects(_))).then_some(NUDGE_KEY);
                    let created = st.src.apply(a, key);
                    if !created.is_empty() {
                        st.view.set_selection(created);
                    }
                    ui.ctx().request_repaint();
                }
            },
            st,
        );
    h.run(); // first frame applies the pending fit-all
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
    let st = h.state();
    let (sx, sy) = st.view.camera.world_to_screen(Point::new(x, y));
    st.origin + egui::vec2(sx, sy)
}

fn id(h: &Harness<'_, St>, i: usize) -> ElementId {
    h.state().src.doc().shapes().nth(i).unwrap().id
}

fn rect_of(h: &Harness<'_, St>, i: usize) -> Rect {
    h.state().src.doc().shapes().nth(i).unwrap().rect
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

/// Press at `from`, move through a few points to `to`, release.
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

fn key(h: &mut Harness<'_, St>, mods: Modifiers, k: Key) {
    h.key_press_modifiers(mods, k);
    h.run();
}

#[test]
fn click_selects_shape_under_pointer_and_empty_clears() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![id(&h, 0)]);
    click(&mut h, (280.0, 40.0), Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![id(&h, 1)]);
    click(&mut h, (180.0, 100.0), Modifiers::NONE); // gap between shapes
    assert!(h.state().view.selection.is_empty());
}

#[test]
fn shift_click_toggles() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    click(&mut h, (280.0, 40.0), Modifiers::SHIFT);
    assert_eq!(h.state().view.selection, vec![id(&h, 0), id(&h, 1)]);
    click(&mut h, (80.0, 40.0), Modifiers::SHIFT);
    assert_eq!(h.state().view.selection, vec![id(&h, 1)]);
}

#[test]
fn drag_moves_shape_as_exactly_one_undo_step() {
    let mut h = setup();
    let before = rect_of(&h, 0);
    let rev0 = h.state().src.doc().rev();
    drag(&mut h, (80.0, 40.0), (130.0, 70.0), Modifiers::NONE);
    assert_eq!(rect_of(&h, 0), before + kurbo::Vec2::new(50.0, 30.0));
    assert_eq!(
        h.state().src.undo_stack().len(),
        1,
        "one drag = one undo step"
    );
    assert_eq!(
        h.state().src.doc().rev(),
        rev0 + 1,
        "document mutated once, on release"
    );

    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(rect_of(&h, 0), before);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(rect_of(&h, 0), before + kurbo::Vec2::new(50.0, 30.0));
}

#[test]
fn drag_does_not_touch_document_until_release() {
    let mut h = setup();
    let rev0 = h.state().src.doc().rev();
    let (from, to) = (screen(&h, 80.0, 40.0), screen(&h, 130.0, 70.0));
    h.hover_at(from);
    button(&h, from, true, Modifiers::NONE);
    h.hover_at(from + egui::vec2(20.0, 10.0));
    h.hover_at(to);
    h.run();
    assert_eq!(
        h.state().src.doc().rev(),
        rev0,
        "live preview must not mutate the model"
    );
    button(&h, to, false, Modifiers::NONE);
    h.run();
    assert_eq!(h.state().src.doc().rev(), rev0 + 1);
}

#[test]
fn marquee_selects_intersecting_shapes() {
    let mut h = setup();
    drag(&mut h, (-50.0, -50.0), (190.0, 100.0), Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![id(&h, 0)]);
    drag(&mut h, (-50.0, -50.0), (250.0, 100.0), Modifiers::NONE);
    let mut sel = h.state().view.selection.clone();
    sel.sort();
    assert_eq!(sel, vec![id(&h, 0), id(&h, 1)]);
    assert_eq!(
        h.state().src.undo_stack().len(),
        0,
        "selection is not an undoable edit"
    );
}

#[test]
fn marquee_with_alt_needs_full_enclosure() {
    let mut h = setup();
    drag(&mut h, (-50.0, -50.0), (190.0, 100.0), Modifiers::ALT);
    assert_eq!(h.state().view.selection, vec![id(&h, 0)]);
    drag(&mut h, (-50.0, -50.0), (100.0, 60.0), Modifiers::ALT);
    assert!(
        h.state().view.selection.is_empty(),
        "shape only partly enclosed"
    );
}

#[test]
fn resize_via_se_handle_is_one_undo_step() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    let before = rect_of(&h, 0);
    drag(&mut h, (160.0, 80.0), (200.0, 120.0), Modifiers::NONE);
    assert_eq!(rect_of(&h, 0), Rect::new(0.0, 0.0, 200.0, 120.0));
    assert_eq!(h.state().src.undo_stack().len(), 1);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(rect_of(&h, 0), before);
}

#[test]
fn delete_removes_and_undo_restores_z_order() {
    let mut h = setup();
    click(&mut h, (280.0, 40.0), Modifiers::NONE);
    let victim = id(&h, 1);
    key(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(h.state().src.doc().len(), 8);
    assert!(h.state().src.doc().get(victim).is_none());
    assert!(h.state().view.selection.is_empty());
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().src.doc().len(), 9);
    assert_eq!(h.state().src.doc().index_of(victim), Some(1));
}

#[test]
fn escape_returns_to_select_tool() {
    let mut h = setup();
    h.state_mut().view.tool = Tool::Shape;
    h.run();
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().view.tool, Tool::Select);
}

#[test]
fn tool_keys_switch_tools() {
    let mut h = setup();
    key(&mut h, Modifiers::NONE, Key::H);
    assert_eq!(h.state().view.tool, Tool::Hand);
    key(&mut h, Modifiers::NONE, Key::S);
    assert_eq!(h.state().view.tool, Tool::Shape);
    key(&mut h, Modifiers::NONE, Key::V);
    assert_eq!(h.state().view.tool, Tool::Select);
}

#[test]
fn shape_tool_click_places_a_shape() {
    let mut h = setup();
    h.state_mut().view.tool = Tool::Shape;
    h.run();
    click(&mut h, (800.0, 40.0), Modifiers::NONE);
    assert_eq!(h.state().src.doc().len(), 10);
    assert_eq!(h.state().view.selection.len(), 1);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().src.doc().len(), 9);
}

#[test]
fn pinch_zoom_keeps_point_under_cursor_fixed() {
    let mut h = setup();
    let p = screen(&h, 300.0, 200.0);
    h.hover_at(p);
    h.run();
    let st = h.state();
    let rel = p - st.origin;
    let w0 = st.view.camera.screen_to_world(rel.x, rel.y);
    h.event(Event::Zoom(1.5));
    h.run();
    let cam = h.state().view.camera;
    assert!((cam.zoom - 1.5).abs() < 1e-6, "zoom was {}", cam.zoom);
    let w1 = cam.screen_to_world(rel.x, rel.y);
    assert!(
        (w0.x - w1.x).abs() < 1e-3 && (w0.y - w1.y).abs() < 1e-3,
        "{w0:?} vs {w1:?}"
    );
}

#[test]
fn scroll_pans_content_with_the_gesture() {
    let mut h = setup();
    let o0 = h.state().view.camera.origin;
    h.hover_at(screen(&h, 300.0, 200.0));
    h.run();
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 50.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Trackpad,
        modifiers: Modifiers::NONE,
    });
    h.run();
    let o1 = h.state().view.camera.origin;
    assert!(
        o1.y < o0.y - 1.0,
        "content should follow a downward scroll: {o0:?} -> {o1:?}"
    );
    assert_eq!(o1.x, o0.x);
    assert_eq!(h.state().src.undo_stack().len(), 0);
}

#[test]
fn space_drag_pans_without_changing_the_document() {
    let mut h = setup();
    let rev0 = h.state().src.doc().rev();
    let o0 = h.state().view.camera.origin;
    h.key_down(Key::Space);
    h.run();
    drag(&mut h, (80.0, 40.0), (180.0, 90.0), Modifiers::NONE);
    h.key_up(Key::Space);
    h.run();
    let st = h.state();
    assert_eq!(st.src.doc().rev(), rev0);
    assert!(st.view.selection.is_empty(), "panning must not select/move");
    assert!(
        (st.view.camera.origin.x - (o0.x - 100.0)).abs() < 1.0,
        "{:?}",
        st.view.camera.origin
    );
    assert!((st.view.camera.origin.y - (o0.y - 50.0)).abs() < 1.0);
}

#[test]
fn hand_tool_drag_pans() {
    let mut h = setup();
    h.state_mut().view.tool = Tool::Hand;
    h.run();
    let rev0 = h.state().src.doc().rev();
    let o0 = h.state().view.camera.origin;
    drag(&mut h, (600.0, 500.0), (580.0, 550.0), Modifiers::NONE);
    let st = h.state();
    assert_eq!(st.src.doc().rev(), rev0);
    assert!((st.view.camera.origin.x - (o0.x + 20.0)).abs() < 1.0);
    assert!((st.view.camera.origin.y - (o0.y - 50.0)).abs() < 1.0);
}

#[test]
fn hand_tool_drag_on_a_shape_selects_and_moves_it() {
    let mut h = setup();
    h.state_mut().view.tool = Tool::Hand;
    h.run();
    let r0 = rect_of(&h, 0);
    let o0 = h.state().view.camera.origin;
    drag(&mut h, (80.0, 40.0), (130.0, 70.0), Modifiers::NONE);
    assert_eq!(rect_of(&h, 0), r0 + kurbo::Vec2::new(50.0, 30.0));
    assert_eq!(h.state().view.selection, vec![id(&h, 0)]);
    assert_eq!(h.state().view.camera.origin, o0, "the canvas did not pan");
}

#[test]
fn hand_tool_moves_a_shape_while_an_edge_is_armed() {
    let mut h = setup();
    h.state_mut().view.arm_edge(Some(alp_canvas::ArmedEdge {
        item: "thick".into(),
        label: "Thick arrow".into(),
        props: Vec::new(),
        dangling: true,
    }));
    h.state_mut().view.tool = Tool::Hand;
    h.run();
    let r0 = rect_of(&h, 0);
    drag(&mut h, (80.0, 40.0), (130.0, 70.0), Modifiers::NONE);
    assert_eq!(rect_of(&h, 0), r0 + kurbo::Vec2::new(50.0, 30.0));
    assert!(h.state().view.armed_edge.is_some(), "still armed");
}

#[test]
fn armed_edge_select_draws_from_blank_and_moves_a_selected_shape() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    h.state_mut().view.arm_edge(Some(alp_canvas::ArmedEdge {
        item: "thick".into(),
        label: "Thick arrow".into(),
        props: Vec::new(),
        dangling: true,
    }));
    h.run();
    let r0 = rect_of(&h, 0);
    drag(&mut h, (80.0, 40.0), (110.0, 60.0), Modifiers::NONE);
    assert_eq!(rect_of(&h, 0), r0 + kurbo::Vec2::new(30.0, 20.0));
    h.state_mut().log.clear();
    drag(&mut h, (600.0, 500.0), (700.0, 560.0), Modifiers::NONE);
    assert!(
        h.state()
            .log
            .iter()
            .any(|a| matches!(a, CanvasAction::AddDraftEdge { .. })),
        "{:?}",
        h.state().log
    );
}

#[test]
fn arrow_keys_pan_when_nothing_is_selected_and_nudge_otherwise() {
    let mut h = setup();
    let o0 = h.state().view.camera.origin;
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert!(
        (h.state().view.camera.origin.x - (o0.x + 40.0)).abs() < 1e-6,
        "view moves right by 40"
    );
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    let r0 = rect_of(&h, 0);
    h.state_mut().nudge = true;
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(rect_of(&h, 0), r0 + kurbo::Vec2::new(1.0, 0.0));
    key(&mut h, Modifiers::SHIFT, Key::ArrowDown);
    assert_eq!(rect_of(&h, 0), r0 + kurbo::Vec2::new(1.0, 10.0));
    assert_eq!(
        h.state().src.undo_stack().len(),
        1,
        "consecutive nudges coalesce"
    );
}

#[test]
fn grid_snap_rounds_moves_to_20pt_and_cmd_inverts() {
    let mut h = setup();
    h.state_mut().view.snap_grid = true;
    h.run();
    drag(&mut h, (80.0, 40.0), (93.0, 52.0), Modifiers::NONE);
    let r = rect_of(&h, 0);
    assert!(
        r.x0 % 20.0 == 0.0 && r.y0 % 20.0 == 0.0,
        "snapped to grid: {r:?}"
    );

    // ⌘ temporarily inverts snapping: the move is exact.
    let before = rect_of(&h, 1);
    drag(&mut h, (280.0, 40.0), (293.0, 52.0), Modifiers::COMMAND);
    assert_eq!(rect_of(&h, 1), before + kurbo::Vec2::new(13.0, 12.0));
}

#[test]
fn zoom_shortcuts() {
    let mut h = setup();
    key(&mut h, Modifiers::COMMAND, Key::Equals);
    assert!(h.state().view.camera.zoom > 1.0);
    key(&mut h, Modifiers::COMMAND, Key::Num0);
    assert!((h.state().view.camera.zoom - 1.0).abs() < 1e-9);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Num1);
    let st = h.state();
    let vis = st.view.camera.visible_world((1000.0, 700.0), 0.0);
    let b = st.src.doc().bounds().unwrap();
    assert!(
        vis.contains(Point::new(b.x0, b.y0)) && vis.contains(Point::new(b.x1, b.y1)),
        "content framed: {vis:?} vs {b:?}"
    );
}

#[test]
fn duplicate_with_cmd_d_selects_the_copy_and_undoes() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0), Modifiers::NONE);
    key(&mut h, Modifiers::COMMAND, Key::D);
    assert_eq!(h.state().src.doc().len(), 10);
    assert_eq!(h.state().view.selection, vec![id(&h, 9)]);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().src.doc().len(), 9);
}

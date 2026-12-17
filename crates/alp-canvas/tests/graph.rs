//! egui_kittest tests of the connected-diagram behaviour of `CanvasView` (spec §7.4, §8.4, §8.5,
//! §8.8, §8.10) against a small graph source: three nodes, one container with a child, one edge.
//!
//! The canvas never mutates the document, so these tests check the actions it emits.

use alp_canvas::camera::Camera;
use alp_canvas::handles::{connection_handle, Side};
use alp_canvas::{
    CanvasAction, CanvasElement, CanvasSource, CanvasView, EdgeEnd, ElementClass,
    PaletteDragPayload, Tool,
};
use alp_core::layout::{DragAxis, ElementBehaviour, ResizeEdges};
use alp_core::{ElementId, ElementKind, Palette, PaletteAction, PaletteItem, PaletteSection};
use alp_render::text::{ApproxMeasurer, TextMeasurer};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use egui::{Event, Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use kurbo::{BezPath, Point, Rect, Shape as _, Vec2};
use std::collections::HashMap;

const A: ElementId = ElementId(1);
const B: ElementId = ElementId(2);
const C: ElementId = ElementId(3);
const K: ElementId = ElementId(10);
const D: ElementId = ElementId(11);
const E1: ElementId = ElementId(20);

struct GraphSource {
    els: Vec<CanvasElement>,
    routes: HashMap<ElementId, Vec<Point>>,
    palette: Palette,
    editable: bool,
    rev: u64,
    /// Extra pieces of an element (a wrapped field).
    parts: HashMap<ElementId, Vec<Rect>>,
    /// Buttons that are no element: a click inside a rectangle presses the item.
    buttons: Vec<(Rect, &'static str)>,
    /// Every `drop_indicator` query, in order.
    indicator_calls: std::cell::RefCell<Vec<(Option<ElementId>, Point)>>,
}

fn item(id: &str, name: &str, aliases: &[&str]) -> PaletteItem {
    PaletteItem {
        id: id.into(),
        name: name.into(),
        aliases: aliases.iter().map(|a| (*a).into()).collect(),
        syntax_hint: String::new(),
        icon_shape: String::new(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: vec![],
        },
    }
}

fn node(id: ElementId, rect: Rect, label: &str, parent: Option<ElementId>) -> CanvasElement {
    CanvasElement {
        id,
        rect,
        kind: ElementClass::Node,
        locked: false,
        parent,
        label: label.into(),
        ends: None,
        behaviour: ElementBehaviour::NODE,
    }
}

impl GraphSource {
    fn new() -> Self {
        let mut els = vec![
            CanvasElement {
                kind: ElementClass::Container,
                ..node(K, Rect::new(600.0, 0.0, 900.0, 200.0), "Group", None)
            },
            node(A, Rect::new(0.0, 0.0, 160.0, 80.0), "A", None),
            node(B, Rect::new(300.0, 0.0, 460.0, 80.0), "B", None),
            node(C, Rect::new(0.0, 200.0, 160.0, 280.0), "C", None),
            node(D, Rect::new(650.0, 60.0, 750.0, 120.0), "D", Some(K)),
        ];
        let route = vec![Point::new(160.0, 40.0), Point::new(300.0, 40.0)];
        els.push(CanvasElement {
            kind: ElementClass::Edge,
            ends: Some((A, B)),
            behaviour: ElementBehaviour::EDGE,
            ..node(E1, Rect::new(160.0, 40.0, 300.0, 40.0), "link", None)
        });
        let mut palette = Palette::default();
        palette.sections.push(PaletteSection {
            title: "Basic".into(),
            items: vec![
                item("process", "Process", &[]),
                item("decision", "Decision", &["rhombus"]),
                item("terminator", "Terminator", &[]),
                item("database", "Database", &["cylinder"]),
                item("subroutine", "Subroutine", &[]),
                item("document", "Document", &[]),
                item("manual", "Manual input", &[]),
            ],
        });
        palette.sections.push(PaletteSection {
            title: "Edges".into(),
            items: vec![PaletteItem {
                action: PaletteAction::EdgeStyle { props: vec![] },
                ..item("thick", "Thick", &[])
            }],
        });
        Self {
            els,
            routes: HashMap::from([(E1, route)]),
            palette,
            editable: true,
            rev: 1,
            parts: HashMap::new(),
            buttons: Vec::new(),
            indicator_calls: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl CanvasSource for GraphSource {
    fn revision(&self) -> u64 {
        self.rev
    }
    fn elements(&self) -> &[CanvasElement] {
        &self.els
    }
    fn route(&self, edge: ElementId) -> Option<&[Point]> {
        self.routes.get(&edge).map(Vec::as_slice)
    }
    fn scene(&self, ids: &[ElementId], preview: &HashMap<ElementId, Rect>, _lod: Lod) -> Scene {
        let mut s = Scene::new();
        for id in ids {
            let Some(e) = self.els.iter().find(|e| e.id == *id) else {
                continue;
            };
            let r = preview.get(id).copied().unwrap_or(e.rect);
            let path = if e.kind == ElementClass::Edge {
                let mut p = BezPath::new();
                for (i, pt) in self.routes[id].iter().enumerate() {
                    if i == 0 {
                        p.move_to(*pt);
                    } else {
                        p.line_to(*pt);
                    }
                }
                p
            } else {
                r.to_path(0.1)
            };
            s.push(Prim::Path {
                path,
                fill: (e.kind != ElementClass::Edge).then_some(Color(230, 230, 250, 255)),
                stroke: Some(Stroke {
                    color: Color(0, 0, 0, 255),
                    width: 1.0,
                    dash: None,
                }),
            });
        }
        s
    }
    fn palette(&self) -> &Palette {
        &self.palette
    }
    fn editable(&self) -> bool {
        self.editable
    }
    fn measurer(&self) -> &dyn TextMeasurer {
        &ApproxMeasurer
    }
    fn bounds(&self) -> Option<Rect> {
        self.els.iter().map(|e| e.rect).reduce(|a, b| a.union(b))
    }
    fn parts(&self, id: ElementId) -> &[Rect] {
        self.parts.get(&id).map_or(&[][..], Vec::as_slice)
    }
    fn slot_button(&self, at: Point) -> Option<&'static str> {
        self.buttons
            .iter()
            .find(|(r, _)| r.contains(at))
            .map(|b| b.1)
    }
    fn drop_indicator(&self, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
        self.indicator_calls.borrow_mut().push((moving, at));
        Some((Point::new(at.x, 0.0), Point::new(at.x, 100.0)))
    }
}

struct St {
    view: CanvasView,
    src: GraphSource,
    origin: Pos2,
    log: Vec<CanvasAction>,
}

/// Camera at zoom 1 with world (-100,-100) at the top-left of the canvas.
fn setup() -> Harness<'static, St> {
    let st = St {
        view: CanvasView::default(),
        src: GraphSource::new(),
        origin: Pos2::ZERO,
        log: Vec::new(),
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, st: &mut St| {
                st.origin = ui.available_rect_before_wrap().min;
                let actions = st.view.show(ui, &st.src);
                st.log.extend(actions);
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
        st.view.show_minimap = false;
    }
    h.run();
    h
}

fn screen(h: &Harness<'_, St>, x: f64, y: f64) -> Pos2 {
    let st = h.state();
    let (sx, sy) = st.view.camera.world_to_screen(Point::new(x, y));
    st.origin + egui::vec2(sx, sy)
}

fn button(h: &Harness<'_, St>, pos: Pos2, pressed: bool, mods: Modifiers) {
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: mods,
    });
}

fn click(h: &mut Harness<'_, St>, world: (f64, f64)) {
    let pos = screen(h, world.0, world.1);
    h.hover_at(pos);
    button(h, pos, true, Modifiers::NONE);
    button(h, pos, false, Modifiers::NONE);
    h.run();
}

fn double_click(h: &mut Harness<'_, St>, world: (f64, f64)) {
    let pos = screen(h, world.0, world.1);
    h.hover_at(pos);
    for _ in 0..2 {
        button(h, pos, true, Modifiers::NONE);
        button(h, pos, false, Modifiers::NONE);
    }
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

fn key(h: &mut Harness<'_, St>, mods: Modifiers, k: Key) {
    h.key_press_modifiers(mods, k);
    h.run();
}

fn type_text(h: &mut Harness<'_, St>, text: &str) {
    h.event(Event::Text(text.into()));
    h.run();
}

fn take_log(h: &mut Harness<'_, St>) -> Vec<CanvasAction> {
    std::mem::take(&mut h.state_mut().log)
}

fn handle(rect: Rect, side: Side) -> (f64, f64) {
    let p = connection_handle(rect, side, 1.0);
    (p.x, p.y)
}

const A_RECT: Rect = Rect::new(0.0, 0.0, 160.0, 80.0);

// --- connection handles and connectors -----------------------------------------------------

#[test]
fn hovering_a_node_shows_connection_handles_and_leaving_hides_them() {
    let mut h = setup();
    h.hover_at(screen(&h, 80.0, 40.0));
    h.run();
    assert_eq!(h.state().view.hovered_element(), Some(A));
    // The pointer can cross the gap to a handle without the handles vanishing.
    h.hover_at(screen(&h, 165.0, 40.0));
    h.run();
    assert_eq!(h.state().view.hovered_element(), Some(A));
    h.hover_at(screen(&h, 172.0, 40.0));
    h.run();
    assert_eq!(h.state().view.hovered_element(), Some(A));
    h.hover_at(screen(&h, 230.0, 150.0));
    h.run();
    assert_eq!(h.state().view.hovered_element(), None);
}

#[test]
fn dragging_a_handle_onto_another_element_connects_them() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (80.0, 240.0),
        Modifiers::NONE,
    );
    assert!(
        matches!(
            take_log(&mut h)[..],
            [CanvasAction::Connect { from: A, to: C, .. }]
        ),
        "one Connect A to C"
    );
    assert!(!h.state().view.is_connecting());
}

#[test]
fn the_rubber_band_is_live_until_release_and_emits_nothing() {
    let mut h = setup();
    let (from, to) = (screen(&h, 80.0, 92.0), screen(&h, 80.0, 240.0));
    h.hover_at(from);
    button(&h, from, true, Modifiers::NONE);
    h.hover_at(from + egui::vec2(0.0, 30.0));
    h.hover_at(to);
    h.run();
    assert!(h.state().view.is_connecting());
    assert!(h.state().log.is_empty());
    button(&h, to, false, Modifiers::NONE);
    h.run();
    assert_eq!(h.state().log.len(), 1);
}

#[test]
fn releasing_on_the_source_makes_a_self_loop() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::E),
        (80.0, 40.0),
        Modifiers::NONE,
    );
    assert!(
        matches!(
            take_log(&mut h)[..],
            [CanvasAction::Connect { from: A, to: A, .. }]
        ),
        "one self-loop Connect"
    );
}

#[test]
fn the_quick_add_search_field_has_an_accessible_name() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (330.0, 330.0),
        Modifiers::NONE,
    );
    h.run();
    assert!(h.state().view.quick_add_open());
    let field = h.get_by_role(egui::accesskit::Role::TextInput);
    assert_eq!(
        field.accesskit_node().label().as_deref(),
        Some("Search shapes")
    );
}

#[test]
fn releasing_on_empty_canvas_opens_the_quick_add_popover_with_six_items() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (330.0, 330.0),
        Modifiers::NONE,
    );
    h.run();
    assert!(h.state().view.quick_add_open());
    assert!(take_log(&mut h).is_empty(), "no dangling edge yet");
    for name in [
        "Process",
        "Decision",
        "Terminator",
        "Database",
        "Subroutine",
        "Document",
    ] {
        assert!(h.query_by_label(name).is_some(), "{name} offered");
    }
    assert!(
        h.query_by_label("Manual input").is_none(),
        "only six are offered"
    );
    assert!(
        h.query_by_label("Thick").is_none(),
        "edge styles are not shapes"
    );

    h.get_by_label("Decision").click();
    h.run();
    let log = take_log(&mut h);
    assert_eq!(
        log,
        vec![CanvasAction::ConnectToNew {
            from: A,
            item: "decision".into(),
            at: Point::new(330.0, 330.0),
        }]
    );
    assert!(!h.state().view.quick_add_open());
}

#[test]
fn the_popover_search_finds_any_item_and_enter_picks_the_first() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (330.0, 330.0),
        Modifiers::NONE,
    );
    h.run();
    type_text(&mut h, "cyl");
    h.run();
    assert!(h.query_by_label("Database").is_some());
    assert!(h.query_by_label("Process").is_none(), "filtered out");
    key(&mut h, Modifiers::NONE, Key::Enter);
    h.run();
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::ConnectToNew {
            from: A,
            item: "database".into(),
            at: Point::new(330.0, 330.0),
        }]
    );
}

#[test]
fn escape_cancels_the_popover_without_any_action() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (330.0, 330.0),
        Modifiers::NONE,
    );
    h.run();
    assert!(h.state().view.quick_add_open());
    key(&mut h, Modifiers::NONE, Key::Escape);
    h.run();
    assert!(!h.state().view.quick_add_open());
    assert!(take_log(&mut h).is_empty());
}

// --- edges -----------------------------------------------------------------------------------

#[test]
fn clicking_within_six_pixels_of_an_edge_selects_it() {
    let mut h = setup();
    click(&mut h, (230.0, 45.0));
    assert_eq!(h.state().view.selection, vec![E1]);
    click(&mut h, (230.0, 300.0));
    assert!(h.state().view.selection.is_empty());
    click(&mut h, (230.0, 34.0));
    assert_eq!(h.state().view.selection, vec![E1], "6 px away still hits");
}

#[test]
fn clicking_further_than_six_pixels_from_an_edge_misses() {
    let mut h = setup();
    click(&mut h, (230.0, 49.0));
    assert!(h.state().view.selection.is_empty());
}

#[test]
fn dragging_an_edge_end_onto_another_element_reconnects_it() {
    let mut h = setup();
    click(&mut h, (230.0, 40.0));
    assert_eq!(h.state().view.selection, vec![E1]);
    drag(&mut h, (300.0, 40.0), (80.0, 240.0), Modifiers::NONE);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::Reconnect {
            edge: E1,
            end: EdgeEnd::To,
            to: C
        }]
    );
    // The source end too.
    drag(&mut h, (160.0, 40.0), (380.0, 40.0), Modifiers::NONE);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::Reconnect {
            edge: E1,
            end: EdgeEnd::From,
            to: B
        }]
    );
}

#[test]
fn releasing_an_edge_end_on_empty_canvas_or_its_own_node_does_nothing() {
    let mut h = setup();
    click(&mut h, (230.0, 40.0));
    drag(&mut h, (300.0, 40.0), (330.0, 400.0), Modifiers::NONE);
    assert!(take_log(&mut h).is_empty());
    drag(&mut h, (300.0, 40.0), (380.0, 40.0), Modifiers::NONE); // B, where it already ends
    assert!(take_log(&mut h).is_empty());
    assert!(!h.state().view.quick_add_open());
}

#[test]
fn marquee_selects_an_edge_only_when_it_touches_it() {
    let mut h = setup();
    drag(&mut h, (200.0, 10.0), (260.0, 70.0), Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![E1]);
    drag(&mut h, (200.0, 100.0), (260.0, 150.0), Modifiers::NONE);
    assert!(
        h.state().view.selection.is_empty(),
        "bbox-only overlap is not a hit"
    );
}

// --- in-place label editing --------------------------------------------------------------

#[test]
fn double_click_edits_in_place_and_return_commits() {
    let mut h = setup();
    double_click(&mut h, (80.0, 40.0));
    h.run();
    assert_eq!(h.state().view.editing_label, Some(A));
    type_text(&mut h, "Receive order");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::EditLabel {
            id: A,
            text: "Receive order".into()
        }]
    );
    assert_eq!(h.state().view.editing_label, None);
}

#[test]
fn shift_return_inserts_a_line_break_and_escape_cancels() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0));
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().view.editing_label, Some(A));
    type_text(&mut h, "one");
    key(&mut h, Modifiers::SHIFT, Key::Enter);
    type_text(&mut h, "two");
    assert_eq!(
        h.state().view.editing_label,
        Some(A),
        "shift-return does not commit"
    );
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::EditLabel {
            id: A,
            text: "one\ntwo".into()
        }]
    );

    key(&mut h, Modifiers::NONE, Key::Enter);
    type_text(&mut h, "discarded");
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().view.editing_label, None);
    assert!(take_log(&mut h).is_empty());
}

#[test]
fn typing_with_one_element_selected_replaces_its_label() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0));
    type_text(&mut h, "x");
    assert_eq!(h.state().view.editing_label, Some(A));
    type_text(&mut h, "yz");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::EditLabel {
            id: A,
            text: "xyz".into()
        }]
    );
    // A typed letter that is also a tool key edits instead of switching tools.
    assert_eq!(h.state().view.tool, Tool::Select);
}

#[test]
fn committing_an_unchanged_label_emits_nothing() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0));
    key(&mut h, Modifiers::NONE, Key::Enter);
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert!(take_log(&mut h).is_empty());
    assert_eq!(h.state().view.editing_label, None);
}

#[test]
fn double_clicking_an_edge_activates_bend_selector_and_enter_edits_label() {
    let mut h = setup();
    // Plain drag on an edge without double-clicking must NOT bend it into rubber.
    drag(&mut h, (230.0, 40.0), (230.0, 120.0), Modifiers::NONE);
    h.run();
    assert!(take_log(&mut h).is_empty());

    // Double-clicking an edge activates its bend selector instead of moving or opening text edit.
    double_click(&mut h, (230.0, 40.0));
    h.run();
    assert_eq!(h.state().view.bend_editing, Some(E1));
    assert_eq!(h.state().view.editing_label, None);

    // Pressing Enter while the edge is selected still edits its label.
    key(&mut h, Modifiers::NONE, Key::Enter);
    h.run();
    assert_eq!(h.state().view.editing_label, Some(E1));
    type_text(&mut h, "yes");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::EditLabel {
            id: E1,
            text: "yes".into()
        }]
    );
}

#[test]
fn the_host_can_open_the_editor_by_setting_the_field() {
    let mut h = setup();
    h.state_mut().view.editing_label = Some(B);
    h.run();
    type_text(&mut h, "Shipped");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::EditLabel {
            id: B,
            text: "Shipped".into()
        }]
    );
}

// --- placing from the palette ------------------------------------------------------------------

#[test]
fn double_clicking_empty_canvas_adds_the_armed_or_first_basic_item() {
    let mut h = setup();
    double_click(&mut h, (300.0, 400.0));
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::AddFromPalette {
            item: "process".into(),
            at: Point::new(300.0, 400.0),
            parent: None
        }]
    );
    h.state_mut().view.armed = Some("decision".into());
    double_click(&mut h, (500.0, 400.0));
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::AddFromPalette {
            item: "decision".into(),
            at: Point::new(500.0, 400.0),
            parent: None
        }]
    );
}

#[test]
fn clicking_with_an_armed_item_places_it_once_and_escape_disarms() {
    let mut h = setup();
    h.state_mut().view.armed = Some("database".into());
    h.run();
    click(&mut h, (500.0, 400.0));
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::AddFromPalette {
            item: "database".into(),
            at: Point::new(500.0, 400.0),
            parent: None
        }]
    );
    assert_eq!(h.state().view.armed, None);
    click(&mut h, (500.0, 450.0));
    assert!(take_log(&mut h).is_empty(), "plain click selects again");

    h.state_mut().view.armed = Some("database".into());
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().view.armed, None);
}

#[test]
fn placing_inside_a_container_names_it_as_parent() {
    let mut h = setup();
    h.state_mut().view.armed = Some("process".into());
    h.run();
    click(&mut h, (800.0, 160.0));
    let log = take_log(&mut h);
    assert!(
        matches!(&log[..], [CanvasAction::AddFromPalette { parent: Some(p), .. }] if *p == K),
        "{log:?}"
    );
}

#[test]
fn an_armed_edge_style_becomes_the_default_instead_of_being_placed() {
    let mut h = setup();
    h.state_mut().view.armed = Some("thick".into());
    h.run();
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::SetDefaultEdgeFromPalette("thick".into())]
    );
    assert_eq!(h.state().view.armed, None);
}

fn drop_payload(h: &mut Harness<'_, St>, item: &str, at: (f64, f64)) {
    egui::DragAndDrop::set_payload(&h.ctx, PaletteDragPayload(item.into()));
    let pos = screen(h, at.0, at.1);
    h.hover_at(pos);
    h.run();
    button(h, pos, false, Modifiers::NONE);
    h.run();
}

#[test]
fn dropping_a_palette_item_creates_it_centred_under_the_cursor() {
    let mut h = setup();
    drop_payload(&mut h, "decision", (500.0, 400.0));
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::AddFromPalette {
            item: "decision".into(),
            at: Point::new(500.0, 400.0),
            parent: None
        }]
    );
}

#[test]
fn dropping_on_an_edge_inserts_into_it_and_on_a_container_nests() {
    let mut h = setup();
    drop_payload(&mut h, "process", (230.0, 41.0));
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::InsertInEdge {
            item: "process".into(),
            edge: E1
        }]
    );
    drop_payload(&mut h, "process", (800.0, 160.0));
    let log = take_log(&mut h);
    assert!(
        matches!(&log[..], [CanvasAction::AddFromPalette { parent: Some(p), .. }] if *p == K),
        "{log:?}"
    );
}

#[test]
fn hovering_a_palette_item_over_an_edge_previews_the_target_without_acting() {
    let mut h = setup();
    egui::DragAndDrop::set_payload(&h.ctx, PaletteDragPayload("process".into()));
    h.hover_at(screen(&h, 230.0, 41.0));
    h.run();
    assert!(take_log(&mut h).is_empty());
}

// --- moving, containers, re-parenting -------------------------------------------------------

#[test]
fn moving_emits_exactly_one_set_rects_on_release() {
    let mut h = setup();
    let (from, to) = (screen(&h, 80.0, 240.0), screen(&h, 130.0, 270.0));
    h.hover_at(from);
    button(&h, from, true, Modifiers::NONE);
    h.hover_at(from + egui::vec2(20.0, 10.0));
    h.hover_at(to);
    h.run();
    assert!(h.state().log.is_empty(), "live preview only while dragging");
    button(&h, to, false, Modifiers::NONE);
    h.run();
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::SetRects(vec![(
            C,
            Rect::new(50.0, 230.0, 210.0, 310.0)
        )])]
    );
}

#[test]
fn a_container_moves_with_its_children() {
    let mut h = setup();
    drag(&mut h, (620.0, 20.0), (640.0, 40.0), Modifiers::NONE);
    let log = take_log(&mut h);
    let [CanvasAction::SetRects(sets)] = &log[..] else {
        panic!("{log:?}")
    };
    let get = |id| sets.iter().find(|(i, _)| *i == id).map(|(_, r)| *r);
    assert_eq!(get(K), Some(Rect::new(620.0, 20.0, 920.0, 220.0)));
    assert_eq!(get(D), Some(Rect::new(670.0, 80.0, 770.0, 140.0)));
}

#[test]
fn dropping_a_node_into_a_container_reparents_it() {
    let mut h = setup();
    drag(&mut h, (80.0, 240.0), (800.0, 150.0), Modifiers::NONE);
    let log = take_log(&mut h);
    assert!(matches!(&log[0], CanvasAction::SetRects(_)));
    assert_eq!(
        log[1],
        CanvasAction::Reparent {
            ids: vec![C],
            parent: Some(K)
        }
    );
    assert_eq!(log.len(), 2);
}

#[test]
fn dragging_a_child_out_of_its_container_moves_it_to_top_level() {
    let mut h = setup();
    drag(&mut h, (700.0, 90.0), (700.0, 400.0), Modifiers::NONE);
    let log = take_log(&mut h);
    assert_eq!(
        log.last(),
        Some(&CanvasAction::Reparent {
            ids: vec![D],
            parent: None
        })
    );
}

#[test]
fn moving_a_child_within_its_container_does_not_reparent() {
    let mut h = setup();
    drag(&mut h, (700.0, 90.0), (720.0, 100.0), Modifiers::NONE);
    let log = take_log(&mut h);
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(matches!(&log[0], CanvasAction::SetRects(_)));
}

#[test]
fn resizing_emits_one_set_rects() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0));
    drag(&mut h, (160.0, 80.0), (200.0, 120.0), Modifiers::NONE);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::SetRects(vec![(
            A,
            Rect::new(0.0, 0.0, 200.0, 120.0)
        )])]
    );
}

#[test]
fn alt_drag_duplicates_with_the_drag_offset() {
    let mut h = setup();
    drag(&mut h, (80.0, 240.0), (100.0, 280.0), Modifiers::ALT);
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::Duplicate {
            ids: vec![C],
            offset: Vec2::new(20.0, 40.0)
        }]
    );
}

#[test]
fn locked_elements_do_not_move() {
    let mut h = setup();
    h.state_mut().src.els[3].locked = true; // C
    h.state_mut().src.rev += 1;
    h.run();
    drag(&mut h, (80.0, 240.0), (130.0, 270.0), Modifiers::NONE);
    assert!(take_log(&mut h).is_empty());
    assert_eq!(h.state().view.selection, vec![C], "still selectable");
}

// --- keyboard ---------------------------------------------------------------------------------

#[test]
fn delete_duplicate_undo_redo_emit_actions() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0));
    key(&mut h, Modifiers::COMMAND, Key::D);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    key(&mut h, Modifiers::NONE, Key::Backspace);
    assert_eq!(
        take_log(&mut h),
        vec![
            CanvasAction::Duplicate {
                ids: vec![A],
                offset: Vec2::new(20.0, 20.0)
            },
            CanvasAction::Undo,
            CanvasAction::Redo,
            CanvasAction::Delete(vec![A]),
        ]
    );
    assert!(h.state().view.selection.is_empty());
}

#[test]
fn deleting_a_selected_edge_emits_delete() {
    let mut h = setup();
    click(&mut h, (230.0, 40.0));
    key(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(take_log(&mut h), vec![CanvasAction::Delete(vec![E1])]);
}

#[test]
fn right_click_menu_offers_edit_delete_duplicate_reveal_and_fit() {
    let mut h = setup();
    let pos = screen(&h, 80.0, 40.0);
    h.hover_at(pos);
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run();
    for label in [
        "Edit Label",
        "Duplicate",
        "Delete",
        "Reveal in Code",
        "Zoom to Fit",
    ] {
        assert!(h.query_by_label(label).is_some(), "{label} in the menu");
    }
    assert_eq!(h.state().view.selection, vec![A], "right-click selects");
    h.get_by_label("Reveal in Code").click();
    h.run();
    assert_eq!(take_log(&mut h), vec![CanvasAction::RevealInCode(A)]);
}

#[test]
fn right_click_on_empty_canvas_offers_add_items() {
    let mut h = setup();
    let pos = screen(&h, 500.0, 400.0);
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run();
    h.get_by_label("Add Process here").click();
    h.run();
    assert_eq!(
        take_log(&mut h),
        vec![CanvasAction::AddFromPalette {
            item: "process".into(),
            at: Point::new(500.0, 400.0),
            parent: None
        }]
    );
}

#[test]
fn focus_element_centres_the_camera_on_it() {
    let mut h = setup();
    h.state_mut().view.focus_element(C);
    h.run();
    let st = h.state();
    let vis = st.view.camera.visible_world((1100.0, 700.0), 0.0);
    let c = vis.center();
    // The canvas is a few points smaller than the 1100x700 window.
    assert!(
        (c.x - 80.0).abs() < 12.0 && (c.y - 240.0).abs() < 12.0,
        "{c:?}"
    );
    assert_eq!(st.view.camera.zoom, 1.0);
}

#[test]
fn set_selection_and_select_all() {
    let mut h = setup();
    h.state_mut().view.set_selection(vec![B, C]);
    h.run();
    assert_eq!(h.state().view.selection, vec![B, C]);
    h.state_mut().view.set_selection(vec![ElementId(999), A]);
    h.state_mut().src.rev += 1;
    h.run();
    assert_eq!(h.state().view.selection, vec![A], "unknown ids are dropped");
    key(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(h.state().view.selection.len(), 6);
}

// --- read-only -------------------------------------------------------------------------------

fn read_only() -> Harness<'static, St> {
    let mut h = setup();
    h.state_mut().src.editable = false;
    h.run();
    h
}

#[test]
fn read_only_blocks_every_mutating_gesture() {
    let mut h = read_only();
    // Move, resize, connect.
    drag(&mut h, (80.0, 240.0), (130.0, 270.0), Modifiers::NONE);
    click(&mut h, (80.0, 40.0));
    drag(&mut h, (160.0, 80.0), (200.0, 120.0), Modifiers::NONE);
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (80.0, 240.0),
        Modifiers::ALT,
    );
    // Keyboard.
    key(&mut h, Modifiers::COMMAND, Key::D);
    key(&mut h, Modifiers::NONE, Key::Delete);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    key(&mut h, Modifiers::NONE, Key::Enter);
    type_text(&mut h, "x");
    // Placing.
    double_click(&mut h, (500.0, 400.0));
    h.state_mut().view.armed = Some("process".into());
    click(&mut h, (500.0, 400.0));
    drop_payload(&mut h, "process", (500.0, 400.0));
    assert_eq!(take_log(&mut h), vec![], "no action may be emitted");
    assert_eq!(h.state().view.editing_label, None);
    assert!(!h.state().view.quick_add_open());
}

#[test]
fn read_only_still_selects_pans_and_zooms() {
    let mut h = read_only();
    click(&mut h, (80.0, 40.0));
    assert_eq!(h.state().view.selection, vec![A]);
    click(&mut h, (230.0, 40.0));
    assert_eq!(h.state().view.selection, vec![E1]);
    drag(&mut h, (-50.0, -50.0), (190.0, 100.0), Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![A, E1]);
    click(&mut h, (500.0, 400.0));
    let o0 = h.state().view.camera.origin;
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_ne!(
        h.state().view.camera.origin,
        o0,
        "arrows pan when nothing is selected"
    );
    key(&mut h, Modifiers::COMMAND, Key::Equals);
    assert!(h.state().view.camera.zoom > 1.0);
}

#[test]
fn read_only_shows_no_connection_handles_but_reveal_in_code_works() {
    let mut h = read_only();
    h.hover_at(screen(&h, 80.0, 40.0));
    h.run();
    assert_eq!(h.state().view.hovered_element(), None);
    let pos = screen(&h, 80.0, 40.0);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run();
    h.get_by_label("Reveal in Code").click();
    h.run();
    assert_eq!(take_log(&mut h), vec![CanvasAction::RevealInCode(A)]);
}

#[test]
fn losing_editability_closes_the_editor_and_popover() {
    let mut h = setup();
    click(&mut h, (80.0, 40.0));
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().view.editing_label, Some(A));
    h.state_mut().src.editable = false;
    h.run();
    assert_eq!(h.state().view.editing_label, None);
}

#[test]
fn a_source_with_non_finite_geometry_does_not_crash_the_canvas() {
    let mut h = setup();
    let bad = Rect::new(f64::NAN, 0.0, f64::INFINITY, 10.0);
    h.state_mut().src.els.push(CanvasElement {
        rect: bad,
        ..node(ElementId(99), bad, "bad", None)
    });
    h.state_mut().src.els.push(CanvasElement {
        kind: ElementClass::Edge,
        ends: Some((A, ElementId(99))),
        behaviour: ElementBehaviour::EDGE,
        ..node(ElementId(98), bad, "", None)
    });
    h.state_mut().src.routes.insert(
        ElementId(98),
        vec![Point::new(f64::NAN, 1.0), Point::new(2.0, f64::NAN)],
    );
    h.state_mut().src.rev += 1;
    h.run();
    click(&mut h, (80.0, 40.0));
    drag(&mut h, (80.0, 40.0), (130.0, 70.0), Modifiers::NONE);
    key(&mut h, Modifiers::COMMAND, Key::A);
    h.state_mut().view.request_fit_all();
    h.run();
    h.state_mut().view.focus_element(ElementId(99));
    h.run();
}

// --- structured behaviour: axes, resize sides, edge rows, release point, drop indicator -------

fn set_behaviour(h: &mut Harness<'_, St>, id: ElementId, drag: DragAxis, resize: ResizeEdges) {
    let st = h.state_mut();
    for e in st.src.els.iter_mut().filter(|e| e.id == id) {
        e.behaviour = ElementBehaviour { drag, resize };
    }
    st.src.rev += 1;
    h.run();
}

fn rects_of(log: &[CanvasAction]) -> Vec<(ElementId, Rect)> {
    log.iter()
        .filter_map(|a| match a {
            CanvasAction::SetRects(r) => Some(r.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn a_horizontal_element_moves_only_sideways() {
    let mut h = setup();
    set_behaviour(&mut h, A, DragAxis::Horizontal, ResizeEdges::ALL);
    drag(&mut h, (80.0, 40.0), (130.0, 100.0), Modifiers::NONE);
    assert_eq!(
        rects_of(&take_log(&mut h)),
        vec![(A, A_RECT + Vec2::new(50.0, 0.0))]
    );
    let mut h = setup();
    set_behaviour(&mut h, A, DragAxis::Vertical, ResizeEdges::ALL);
    drag(&mut h, (80.0, 40.0), (130.0, 100.0), Modifiers::NONE);
    assert_eq!(
        rects_of(&take_log(&mut h)),
        vec![(A, A_RECT + Vec2::new(0.0, 60.0))]
    );
}

#[test]
fn a_locked_axis_element_does_not_move() {
    let mut h = setup();
    set_behaviour(&mut h, A, DragAxis::Locked, ResizeEdges::ALL);
    drag(&mut h, (80.0, 40.0), (130.0, 100.0), Modifiers::NONE);
    assert!(rects_of(&take_log(&mut h)).is_empty());
}

#[test]
fn arrow_keys_respect_the_drag_axis() {
    let mut h = setup();
    set_behaviour(&mut h, A, DragAxis::Horizontal, ResizeEdges::ALL);
    click(&mut h, (80.0, 40.0));
    take_log(&mut h);
    key(&mut h, Modifiers::NONE, Key::ArrowDown);
    assert!(
        rects_of(&take_log(&mut h)).is_empty(),
        "down is not allowed"
    );
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(
        rects_of(&take_log(&mut h)),
        vec![(A, A_RECT + Vec2::new(1.0, 0.0))]
    );
}

#[test]
fn an_edge_that_is_not_locked_is_dragged_by_its_body_and_returns_its_row() {
    let mut h = setup();
    let row = Rect::new(160.0, 40.0, 300.0, 40.0);
    // The default edge cannot be dragged.
    drag(&mut h, (230.0, 40.0), (260.0, 90.0), Modifiers::NONE);
    assert!(rects_of(&take_log(&mut h)).is_empty());
    set_behaviour(&mut h, E1, DragAxis::Vertical, ResizeEdges::NONE);
    drag(&mut h, (230.0, 40.0), (260.0, 90.0), Modifiers::NONE);
    assert_eq!(
        rects_of(&take_log(&mut h)),
        vec![(E1, row + Vec2::new(0.0, 50.0))]
    );
}

#[test]
fn only_the_allowed_resize_handles_work() {
    let mut h = setup();
    set_behaviour(&mut h, A, DragAxis::Free, ResizeEdges::E | ResizeEdges::W);
    click(&mut h, (80.0, 40.0));
    take_log(&mut h);
    // East handle: resizes.
    drag(&mut h, (160.0, 40.0), (200.0, 40.0), Modifiers::NONE);
    assert_eq!(
        rects_of(&take_log(&mut h)),
        vec![(A, Rect::new(0.0, 0.0, 200.0, 80.0))]
    );
    // North handle: not offered, so the press does not resize.
    click(&mut h, (80.0, 40.0));
    take_log(&mut h);
    drag(&mut h, (80.0, 0.0), (80.0, -30.0), Modifiers::NONE);
    assert!(rects_of(&take_log(&mut h)).is_empty(), "no north resize");
}

#[test]
fn a_connect_carries_the_release_point() {
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (80.0, 240.0),
        Modifiers::NONE,
    );
    let log = take_log(&mut h);
    let [CanvasAction::Connect { at, .. }] = log[..] else {
        panic!("one Connect, got {log:?}");
    };
    assert!(at.distance(Point::new(80.0, 240.0)) < 1.5, "{at:?}");
}

#[test]
fn the_source_is_asked_for_a_drop_indicator_while_dragging() {
    let mut h = setup();
    drag(&mut h, (80.0, 40.0), (130.0, 100.0), Modifiers::NONE);
    let calls = h.state().src.indicator_calls.borrow().clone();
    assert!(
        calls.iter().any(|(m, _)| *m == Some(A)),
        "a moved element is the `moving` argument: {calls:?}"
    );
    let mut h = setup();
    drag(
        &mut h,
        handle(A_RECT, Side::S),
        (80.0, 240.0),
        Modifiers::NONE,
    );
    let calls = h.state().src.indicator_calls.borrow().clone();
    assert!(
        calls.iter().any(|(m, _)| m.is_none()),
        "a connector has no moving element: {calls:?}"
    );
    // Nothing is asked when idle.
    let mut h = setup();
    h.hover_at(screen(&h, 400.0, 400.0));
    h.run();
    assert!(h.state().src.indicator_calls.borrow().is_empty());
}

// --- parts and slot buttons ------------------------------------------------------------------

#[test]
fn a_click_on_any_part_of_an_element_selects_it() {
    let mut h = setup();
    {
        let st = h.state_mut();
        // C is drawn in two pieces: its rectangle is the lower one, the other is far above it.
        st.src.parts.insert(
            C,
            vec![
                Rect::new(0.0, 400.0, 160.0, 440.0),
                Rect::new(0.0, 200.0, 160.0, 280.0),
            ],
        );
        st.src.rev += 1;
        st.src.els.iter_mut().find(|e| e.id == C).unwrap().rect =
            Rect::new(0.0, 200.0, 160.0, 280.0);
    }
    h.run();
    click(&mut h, (80.0, 420.0));
    assert_eq!(h.state().view.selection, vec![C], "the second piece hits");
    click(&mut h, (80.0, 340.0));
    assert!(
        h.state().view.selection.is_empty(),
        "between the pieces misses"
    );
    click(&mut h, (80.0, 240.0));
    assert_eq!(h.state().view.selection, vec![C]);
}

#[test]
fn a_click_on_a_slot_button_adds_from_the_palette_and_selects_nothing() {
    let mut h = setup();
    h.state_mut()
        .src
        .buttons
        .push((Rect::new(500.0, 300.0, 600.0, 330.0), "process"));
    h.run();
    click(&mut h, (550.0, 315.0));
    let log = take_log(&mut h);
    let [CanvasAction::AddFromPalette {
        item,
        at,
        parent: None,
    }] = &log[..]
    else {
        panic!("one AddFromPalette, got {log:?}");
    };
    assert_eq!(item, "process");
    assert!(at.distance(Point::new(550.0, 315.0)) < 1.5, "{at:?}");
    assert!(h.state().view.selection.is_empty());
    click(&mut h, (550.0, 400.0));
    assert!(
        take_log(&mut h).is_empty(),
        "outside the button nothing is added"
    );
    h.state_mut().src.editable = false;
    h.run();
    click(&mut h, (550.0, 315.0));
    assert!(
        take_log(&mut h).is_empty(),
        "a read-only canvas adds nothing"
    );
}

// --- the Branch connector of Hierarchy kinds (CR-008) --------------------------------------

fn arm(h: &mut Harness<'_, St>, dangling: bool) {
    h.state_mut().view.arm_edge(Some(alp_canvas::ArmedEdge {
        item: "thick".into(),
        label: "Branch".into(),
        props: Vec::new(),
        dangling,
    }));
    h.run();
}

#[test]
fn a_branch_from_a_node_onto_another_node_connects_them() {
    let mut h = setup();
    arm(&mut h, false);
    drag(&mut h, (80.0, 40.0), (80.0, 260.0), Modifiers::NONE);
    assert!(
        matches!(
            take_log(&mut h)[..],
            [CanvasAction::Connect { from: A, to: C, .. }]
        ),
        "one Connect A to C"
    );
}

#[test]
fn a_branch_from_a_node_to_blank_canvas_opens_quick_add_and_adds_a_child() {
    let mut h = setup();
    arm(&mut h, false);
    drag(&mut h, (80.0, 40.0), (330.0, 330.0), Modifiers::NONE);
    h.run();
    assert!(h.state().view.quick_add_open());
    assert!(take_log(&mut h).is_empty(), "no draft edge");
    h.get_by_label("Decision").click();
    h.run();
    assert!(
        matches!(
            take_log(&mut h)[..],
            [CanvasAction::ConnectToNew { from: A, .. }]
        ),
        "one ConnectToNew"
    );
}

#[test]
fn a_branch_from_blank_canvas_makes_nothing() {
    let mut h = setup();
    arm(&mut h, false);
    drag(&mut h, (330.0, 330.0), (80.0, 260.0), Modifiers::NONE);
    h.run();
    assert!(!h.state().view.quick_add_open());
    assert!(
        !take_log(&mut h).iter().any(|a| matches!(
            a,
            CanvasAction::AddDraftEdge { .. } | CanvasAction::Connect { .. }
        )),
        "no draft and no connect"
    );
}

#[test]
fn a_dangling_arrow_from_blank_canvas_still_makes_a_draft() {
    let mut h = setup();
    arm(&mut h, true);
    drag(&mut h, (330.0, 330.0), (500.0, 420.0), Modifiers::NONE);
    assert!(
        take_log(&mut h)
            .iter()
            .any(|a| matches!(a, CanvasAction::AddDraftEdge { .. })),
        "a draft"
    );
}

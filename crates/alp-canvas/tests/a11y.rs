//! VoiceOver support: every visible element is an AccessKit node with a spoken label, Tab walks
//! them in reading order, focus selects, Return edits the label and selection changes are announced.

use alp_canvas::camera::Camera;
use alp_canvas::{CanvasAction, CanvasElement, CanvasSource, CanvasView, DemoSource, ElementClass};
use alp_core::layout::ElementBehaviour;
use alp_core::{ElementId, Palette};
use alp_render::text::{ApproxMeasurer, TextMeasurer};
use alp_render::{Lod, Scene};
use egui::{Key, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use kurbo::{Point, Rect};
use std::collections::HashMap;

const A: ElementId = ElementId(1);
const B: ElementId = ElementId(2);
const C: ElementId = ElementId(3);
const G: ElementId = ElementId(4);
const D: ElementId = ElementId(5);
const E: ElementId = ElementId(6);
const F: ElementId = ElementId(7);

fn el(id: ElementId, kind: ElementClass, rect: Rect, label: &str) -> CanvasElement {
    CanvasElement {
        id,
        rect,
        kind,
        locked: false,
        parent: None,
        label: label.into(),
        ends: None,
        behaviour: ElementBehaviour::NODE,
    }
}

/// Receive order (A) -> Pack (B); Pack -> Ship (C); a group holding Dock (D); Pack -> Pack.
struct Src {
    els: Vec<CanvasElement>,
    palette: Palette,
}

impl Src {
    fn new() -> Self {
        let n = ElementClass::Node;
        let mut d = el(D, n, Rect::new(20.0, 420.0, 120.0, 480.0), "Dock");
        d.parent = Some(G);
        let mut e = el(
            E,
            ElementClass::Edge,
            Rect::new(160.0, 40.0, 300.0, 41.0),
            "",
        );
        e.ends = Some((A, B));
        let mut f = el(
            F,
            ElementClass::Edge,
            Rect::new(380.0, 40.0, 520.0, 41.0),
            "next",
        );
        f.ends = Some((B, C));
        Self {
            // Deliberately not in reading order.
            els: vec![
                el(C, n, Rect::new(500.0, 0.0, 660.0, 80.0), "Ship"),
                el(B, n, Rect::new(300.0, 0.0, 460.0, 80.0), "Pack"),
                el(A, n, Rect::new(0.0, 0.0, 160.0, 80.0), "Receive order"),
                el(
                    G,
                    ElementClass::Container,
                    Rect::new(0.0, 400.0, 200.0, 500.0),
                    "Yard",
                ),
                d,
                e,
                f,
            ],
            palette: Palette::default(),
        }
    }
}

impl CanvasSource for Src {
    fn revision(&self) -> u64 {
        1
    }
    fn elements(&self) -> &[CanvasElement] {
        &self.els
    }
    fn route(&self, _: ElementId) -> Option<&[Point]> {
        None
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
        None
    }
}

struct St<S: CanvasSource> {
    view: CanvasView,
    src: S,
    log: Vec<CanvasAction>,
}

fn harness<S: CanvasSource + 'static>(src: S, zoom: f64) -> Harness<'static, St<S>> {
    let st = St {
        view: CanvasView::default(),
        src,
        log: Vec::new(),
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_ui_state(
            |ui, st: &mut St<S>| {
                let out = st.view.show(ui, &st.src);
                st.log.extend(out);
            },
            st,
        );
    h.run();
    h.state_mut().view.camera = Camera {
        origin: Point::new(-100.0, -100.0),
        zoom,
    };
    h.run();
    h
}

/// Labels of the focused node, or None.
fn focused<S: CanvasSource>(h: &Harness<'_, St<S>>) -> Option<String> {
    h.query_all_by_role(Role::Button)
        .find(|n| n.is_focused())
        .and_then(|n| n.accesskit_node().label())
}

fn tab(h: &mut Harness<'_, St<Src>>) {
    h.key_press(Key::Tab);
    h.run();
}

#[test]
fn nodes_are_named_with_their_neighbours() {
    let h = harness(Src::new(), 1.0);
    h.get_by_label("Node Receive order, connected to Pack");
    h.get_by_label("Node Pack, connected to Ship, connected from Receive order");
    h.get_by_label("Node Ship, connected from Pack");
}

#[test]
fn groups_children_and_connectors_are_named() {
    let h = harness(Src::new(), 1.0);
    h.get_by_label("Group Yard");
    h.get_by_label("Node Dock, in Yard");
    h.get_by_label("Connector from Receive order to Pack");
    h.get_by_label("Connector next from Pack to Ship");
}

#[test]
fn the_accesskit_tree_lists_every_element() {
    let h = harness(Src::new(), 1.0);
    let dump = format!("{:?}", h.root());
    println!("{dump}");
    for needle in ["Receive order", "Pack", "Ship", "Yard", "Dock", "next"] {
        assert!(dump.contains(needle), "{needle} missing from the tree");
    }
}

#[test]
fn tab_walks_nodes_in_reading_order_then_connectors() {
    let mut h = harness(Src::new(), 1.0);
    let mut seen = Vec::new();
    for _ in 0..12 {
        tab(&mut h);
        if let Some(l) = focused(&h) {
            if seen.last() != Some(&l) {
                seen.push(l);
            }
        }
    }
    let nodes: Vec<&str> = seen.iter().map(|s| s.split(',').next().unwrap()).collect();
    let first_cycle: Vec<&str> = nodes.iter().copied().take(7).collect();
    assert_eq!(
        first_cycle,
        vec![
            "Node Receive order",
            "Node Pack",
            "Node Ship",
            "Group Yard",
            "Node Dock",
            "Connector from Receive order to Pack",
            "Connector next from Pack to Ship",
        ],
        "full focus log: {seen:?}"
    );
}

#[test]
fn focusing_a_node_selects_it_and_announces_it() {
    let mut h = harness(Src::new(), 1.0);
    for _ in 0..3 {
        tab(&mut h);
        if h.state().view.selection == [A] {
            break;
        }
    }
    assert_eq!(h.state().view.selection, vec![A]);
    h.get_by_value("Selected: Node Receive order, connected to Pack");
    h.state_mut().view.set_selection(vec![]);
    h.run();
    h.get_by_value("Nothing selected");
    h.state_mut().view.set_selection(vec![A, B]);
    h.run();
    h.get_by_value("2 elements selected");
}

#[test]
fn return_on_a_focused_node_starts_editing_its_label() {
    let mut h = harness(Src::new(), 1.0);
    for _ in 0..3 {
        tab(&mut h);
        if h.state().view.selection == [A] {
            break;
        }
    }
    assert_eq!(
        focused(&h).as_deref(),
        Some("Node Receive order, connected to Pack")
    );
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().view.editing_label, Some(A));
}

#[test]
fn the_label_editor_has_an_accessible_name() {
    let mut h = harness(Src::new(), 1.0);
    for _ in 0..3 {
        tab(&mut h);
        if h.state().view.selection == [A] {
            break;
        }
    }
    h.key_press(Key::Enter);
    h.run();
    h.run();
    let editor = h.get_by_role(Role::MultilineTextInput);
    assert_eq!(
        editor.accesskit_node().label().as_deref(),
        Some("Label. Return saves, Escape cancels.")
    );
}

#[test]
fn only_visible_elements_are_exposed() {
    // At zoom 1 the viewport holds x in -100..900, y in -100..600: move away from everything.
    let mut h = harness(Src::new(), 1.0);
    h.state_mut().view.camera.origin = Point::new(5000.0, 5000.0);
    h.run();
    assert!(h
        .query_by_label("Node Pack, connected to Ship, connected from Receive order")
        .is_none());
}

#[test]
fn a_huge_canvas_exposes_a_bounded_number_of_nodes() {
    let mut h = harness(DemoSource::grid(5000), 0.02);
    h.state_mut().view.camera.zoom = 0.02;
    h.run();
    let n = h.query_all_by_role(Role::Button).count();
    assert!(n > 0 && n <= 300, "{n} nodes exposed");
}

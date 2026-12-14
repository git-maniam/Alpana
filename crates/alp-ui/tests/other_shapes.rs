//! "Other Shapes" in the palette and the type-switch dialog (ADR-0013), through egui_kittest.

use alp_canvas::CanvasAction;
use alp_core::schema::{Palette, PaletteAction, PaletteItem, PaletteSection};
use alp_core::ElementKind;
use alp_ui::editor::switch::strings;
use alp_ui::editor::Editor;
use alp_ui::palette::{foreign_item_id, OtherPalette, PaletteEvent, PalettePanel};
use alp_ui::theme::{Appearance, Theme};
use egui::{vec2, Role};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kurbo::Point;

// ---- the panel ---------------------------------------------------------------------------------

fn item(id: &str, name: &str) -> PaletteItem {
    PaletteItem {
        id: id.into(),
        name: name.into(),
        aliases: vec![],
        syntax_hint: String::new(),
        icon_shape: String::new(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: vec![],
        },
    }
}

fn section(title: &str, items: Vec<PaletteItem>) -> Palette {
    Palette {
        sections: vec![PaletteSection {
            title: title.into(),
            items,
        }],
    }
}

fn others() -> Vec<OtherPalette> {
    vec![
        OtherPalette {
            key: "seq".into(),
            title: "Sequence".into(),
            group: "Software Design".into(),
            palette: section("Participants", vec![item("lifeline", "Lifeline")]),
        },
        OtherPalette {
            key: "gantt".into(),
            title: "Gantt".into(),
            group: "Planning".into(),
            palette: section("Tasks", vec![item("task", "Task bar")]),
        },
    ]
}

struct App {
    panel: PalettePanel,
    events: Vec<PaletteEvent>,
}

fn panel_harness() -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(vec2(260.0, 600.0))
        .with_step_dt(0.02)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut App| {
                let theme = Theme::new(Appearance::Light);
                let own = section("Basic", vec![item("rect", "Rectangle")]);
                let ev =
                    app.panel
                        .show_with_others(ui, &own, &others(), &theme, &|_| None, &|_, _| None);
                app.events.extend(ev);
            },
            App {
                panel: PalettePanel::new(),
                events: Vec::new(),
            },
        );
    h.run();
    h
}

fn open(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_label(label).click();
    h.run();
}

#[test]
fn other_shapes_is_collapsed_below_the_own_sections_and_expands_level_by_level() {
    let mut h = panel_harness();
    assert!(h.query_by_label("Rectangle").is_some());
    let own = h.get_by_label("Basic").rect().top();
    let other = h.get_by_label("Other Shapes").rect().top();
    assert!(
        other > own,
        "Other Shapes sits below the type's own sections"
    );
    for hidden in ["Software Design", "Sequence", "Lifeline"] {
        assert!(
            h.query_by_label(hidden).is_none(),
            "{hidden} hidden at first"
        );
    }
    open(&mut h, "Other Shapes");
    assert!(h.query_by_label("Software Design").is_some());
    assert!(h.query_by_label("Planning").is_some());
    assert!(
        h.query_by_label("Sequence").is_none(),
        "categories start collapsed"
    );
    open(&mut h, "Software Design");
    assert!(h.query_by_label("Sequence").is_some());
    assert!(
        h.query_by_label("Lifeline").is_none(),
        "types start collapsed"
    );
    open(&mut h, "Sequence");
    h.get_by_label("Lifeline").click();
    h.run();
    let id = foreign_item_id("seq", "lifeline");
    assert_eq!(h.state().events, vec![PaletteEvent::Arm(id.clone())]);
    assert_eq!(h.state().panel.armed(), Some(id.as_str()));
    assert!(
        h.state().panel.recent().is_empty(),
        "items of another type are not recent"
    );
}

#[test]
fn search_finds_other_shapes_and_leaves_them_collapsed_afterwards() {
    let mut h = panel_harness();
    h.get_by_role(Role::TextInput).focus();
    h.run();
    h.get_by_role(Role::TextInput).type_text("task");
    h.run();
    assert!(
        h.query_by_label("Task bar").is_some(),
        "match expands its sections"
    );
    assert!(h.query_by_label("Lifeline").is_none());
    assert!(h.query_by_label("Rectangle").is_none());
    // A type's name lists all its items.
    h.state_mut().panel.set_search("sequence");
    h.run();
    assert!(h.query_by_label("Lifeline").is_some());
    h.state_mut().panel.set_search("");
    h.run();
    assert!(
        h.query_by_label("Lifeline").is_none(),
        "the remembered state is kept"
    );
    assert!(h.query_by_label("Software Design").is_none());
}

// ---- the editor --------------------------------------------------------------------------------

const FLOW: &str = "---\ntitle: Orders\n---\nflowchart TD\n    A[Start] --> B{Ok?}\n";

fn editor_harness(text: &str) -> Harness<'static, Editor> {
    let mut h = Harness::builder()
        .with_size(vec2(1300.0, 800.0))
        .with_step_dt(0.02)
        .allow_missing_glyphs()
        .build_ui_state(|ui, ed: &mut Editor| ed.ui(ui), Editor::new(text));
    h.run();
    h
}

/// A class diagram item: an interface.
fn class_item() -> String {
    foreign_item_id("class", "classifier:interface")
}

fn drop_class(h: &mut Harness<'_, Editor>) {
    let action = CanvasAction::AddFromPalette {
        item: class_item(),
        at: Point::new(200.0, 150.0),
        parent: None,
    };
    h.state_mut().dispatch(action).expect("routed");
    h.run();
}

#[test]
fn the_editor_lists_other_types_and_search_finds_their_items() {
    let mut h = editor_harness(FLOW);
    assert!(h.query_by_label("Other Shapes").is_some());
    assert!(h.query_by_label("Namespace").is_none());
    let search = h.get_all_by_role(Role::TextInput).next().expect("search");
    search.focus();
    h.run();
    h.get_all_by_role(Role::TextInput)
        .next()
        .unwrap()
        .type_text("namespace");
    h.run();
    assert!(
        h.query_by_label("Namespace").is_some(),
        "found under Other Shapes"
    );
}

#[test]
fn cancel_leaves_the_document_untouched() {
    let mut h = editor_harness(FLOW);
    drop_class(&mut h);
    let p = h.state().pending_type_switch().expect("asks first").clone();
    assert_eq!(p.from, Some("Flowchart"));
    assert_eq!(p.to, "Class");
    assert!(h.query_by_label(&strings::title()).is_some());
    assert!(h.query_by_label(&p.message()).is_some());
    assert!(p
        .message()
        .starts_with("This diagram is of type Flowchart. Adding Class shapes"));
    h.get_by_label(&strings::cancel()).click();
    h.run();
    assert!(h.state().pending_type_switch().is_none());
    assert!(h.query_by_label(&strings::title()).is_none());
    assert_eq!(h.state().source(), FLOW);
    assert!(!h.state().dirty());
}

#[test]
fn escape_cancels() {
    let mut h = editor_harness(FLOW);
    drop_class(&mut h);
    assert!(h.state().pending_type_switch().is_some());
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.state().pending_type_switch().is_none());
    assert_eq!(h.state().source(), FLOW);
}

#[test]
fn confirm_switches_keeps_the_body_as_comments_and_one_undo_restores_it() {
    let mut h = editor_harness(FLOW);
    drop_class(&mut h);
    h.get_by_label(&strings::confirm()).click();
    h.run();
    let ed = h.state();
    assert!(ed.pending_type_switch().is_none());
    let src = ed.source().to_owned();
    assert!(
        src.starts_with("---\ntitle: Orders\n---\nclassDiagram\n"),
        "{src}"
    );
    assert!(
        src.contains("%% flowchart TD\n%%     A[Start] --> B{Ok?}\n"),
        "the old body is kept as comments: {src}"
    );
    assert!(src.contains("Interface"), "the shape was added: {src}");
    assert!(!ed.has_errors(), "{src}");
    assert_eq!(ed.engine().kind().map(|k| k.id().as_str()), Some("class"));
    assert_eq!(ed.engine().elements().len(), 1);
    // The palette now has Class on top and Flowchart under Other Shapes.
    assert!(
        h.query_by_label("Namespace").is_some(),
        "own section of Class"
    );
    h.state_mut()
        .dispatch(CanvasAction::Undo)
        .expect("one undo step");
    h.run();
    assert_eq!(h.state().source(), FLOW, "byte for byte");
    assert!(!h.state().can_undo());
}

#[test]
fn a_header_only_document_switches_without_asking() {
    let mut h = editor_harness("flowchart TD\n");
    drop_class(&mut h);
    let ed = h.state();
    assert!(ed.pending_type_switch().is_none());
    assert!(ed.source().starts_with("classDiagram\n"), "{}", ed.source());
    assert!(
        !ed.source().contains("%%"),
        "nothing to keep: {}",
        ed.source()
    );
    assert_eq!(ed.engine().elements().len(), 1);
}

#[test]
fn an_item_of_the_current_type_with_a_qualified_id_is_added_directly() {
    let mut h = editor_harness("classDiagram\n    class A\n");
    drop_class(&mut h);
    let ed = h.state();
    assert!(ed.pending_type_switch().is_none());
    assert!(ed.source().contains("Interface"), "{}", ed.source());
}

#[test]
fn an_edge_style_of_another_type_switches_and_becomes_the_default_connection() {
    let mut h = editor_harness("flowchart TD\n");
    let edge = alp_sync::convert::kind_named("class")
        .unwrap()
        .palette()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| matches!(i.action, PaletteAction::EdgeStyle { .. }))
        .expect("class has relation styles");
    let id = foreign_item_id("class", &edge.id);
    h.state_mut()
        .dispatch(CanvasAction::SetDefaultEdgeFromPalette(id))
        .expect("switched");
    h.run();
    let ed = h.state();
    assert_eq!(ed.engine().kind().map(|k| k.id().as_str()), Some("class"));
    assert!(
        ed.engine().elements().is_empty(),
        "no shape for an edge style"
    );
}

//! egui_kittest tests for the palette and the inspector panels.

use std::collections::HashMap;

use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_core::{ElementId, ElementKind, PropValue};
use alp_mermaid_common::config::ConfigType;
use alp_ui::inspector::{
    normalize_hex, validate_identifier, ConfigKeyView, InspectorConfigView, InspectorEdit,
    InspectorPanel, InspectorSelection, InspectorTab, ShapeCatalogue,
};
use alp_ui::palette::{item_matches, PaletteDragPayload, PaletteEvent, PalettePanel};
use alp_ui::theme::{Appearance, Theme};
use egui::{vec2, Event, Key, Modifiers, PointerButton, Pos2, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use serde_json::{json, Value};

// ---------------------------------------------------------------------------------------------
// Palette

fn item(id: &str, name: &str, aliases: &[&str], hint: &str) -> PaletteItem {
    PaletteItem {
        id: id.into(),
        name: name.into(),
        aliases: aliases.iter().map(|s| (*s).to_owned()).collect(),
        syntax_hint: hint.into(),
        icon_shape: String::new(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: vec![],
        },
    }
}

fn edge_item(id: &str, name: &str) -> PaletteItem {
    PaletteItem {
        action: PaletteAction::EdgeStyle { props: vec![] },
        ..item(id, name, &[], "A --> B")
    }
}

fn palette() -> Palette {
    Palette {
        sections: vec![
            PaletteSection {
                title: "Basic".into(),
                items: vec![
                    item("rect", "Rectangle", &["box"], "id[Text]"),
                    item("round", "Rounded", &["stadium"], "id(Text)"),
                    item("decision", "Decision", &["rhombus", "diamond"], "id{Text}"),
                    item("db", "Database", &["cyl", "cylinder"], "id[(Text)]"),
                ],
            },
            PaletteSection {
                title: "Edges".into(),
                items: vec![edge_item("arrow", "Arrow"), edge_item("dotted", "Dotted")],
            },
        ],
    }
}

struct PaletteApp {
    panel: PalettePanel,
    palette: Palette,
    events: Vec<PaletteEvent>,
    payload: Option<PaletteDragPayload>,
}

fn palette_harness(panel: PalettePanel) -> Harness<'static, PaletteApp> {
    Harness::builder()
        .with_size(vec2(260.0, 520.0))
        // Short frames, so that two clicks count as a double-click (egui: 0.3 s).
        .with_step_dt(0.02)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut PaletteApp| {
                let theme = Theme::new(Appearance::Light);
                let ev = app
                    .panel
                    .show(ui, &app.palette, &theme, &|_: &PaletteItem| None);
                app.events.extend(ev);
                if let Some(p) = egui::DragAndDrop::payload::<PaletteDragPayload>(ui.ctx()) {
                    app.payload = Some((*p).clone());
                }
            },
            PaletteApp {
                panel,
                palette: palette(),
                events: Vec::new(),
                payload: None,
            },
        )
}

/// Clicks the last item with this name (the one in its section, not in "Recent").
fn click(h: &mut Harness<'_, PaletteApp>, label: &str) {
    h.get_all_by_label(label)
        .last()
        .expect("item present")
        .click();
    h.run();
}

#[test]
fn matching_by_name_alias_hint_and_id() {
    let db = item("db", "Database", &["cyl", "cylinder"], "id[(Text)]");
    for q in [
        "", "  ", "data", "DATABASE", "cyl", "Cylin", "[(", "db", "cyl base",
    ] {
        assert!(item_matches(&db, q), "query {q:?} should match");
    }
    for q in ["rhombus", "zzz", "cyl rect"] {
        assert!(!item_matches(&db, q), "query {q:?} should not match");
    }
}

#[test]
fn the_palette_search_has_an_accessible_name() {
    let mut h = palette_harness(PalettePanel::new());
    h.run();
    let field = h.get_by_role(egui::accesskit::Role::TextInput);
    assert_eq!(
        field.accesskit_node().label().as_deref(),
        Some("Search shapes")
    );
}

#[test]
fn search_filters_and_cyl_finds_database() {
    let mut h = palette_harness(PalettePanel::new());
    h.run();
    for name in ["Rectangle", "Database", "Arrow"] {
        assert!(h.query_by_label(name).is_some(), "{name} visible at first");
    }
    h.get_by_role(Role::TextInput).focus();
    h.run();
    h.get_by_role(Role::TextInput).type_text("cyl");
    h.run();
    assert_eq!(h.state().panel.search(), "cyl");
    assert!(h.query_by_label("Database").is_some());
    for name in ["Rectangle", "Rounded", "Decision", "Arrow"] {
        assert!(h.query_by_label(name).is_none(), "{name} filtered out");
    }
    // The "Edges" section has no match and disappears with its items.
    assert!(h.query_by_label("Edges").is_none());
}

#[test]
fn no_match_says_so() {
    let mut h = palette_harness(PalettePanel::new());
    h.state_mut().panel.set_search("qqq");
    h.run();
    assert!(h.query_by_label("No matching items").is_some());
}

#[test]
fn click_arms_and_second_click_disarms() {
    let mut h = palette_harness(PalettePanel::new());
    h.run();
    click(&mut h, "Decision");
    assert_eq!(h.state().events, vec![PaletteEvent::Arm("decision".into())]);
    assert_eq!(h.state().panel.armed(), Some("decision"));
    h.state_mut().events.clear();
    // Arming another item moves the arming.
    click(&mut h, "Rectangle");
    assert_eq!(h.state().events, vec![PaletteEvent::Arm("rect".into())]);
    h.state_mut().events.clear();
    click(&mut h, "Rectangle");
    assert_eq!(h.state().events, vec![PaletteEvent::Disarm]);
    assert_eq!(h.state().panel.armed(), None);
}

#[test]
fn escape_disarms_only_when_armed() {
    let mut h = palette_harness(PalettePanel::new());
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert!(
        h.state().events.is_empty(),
        "Esc with nothing armed does nothing"
    );
    click(&mut h, "Rounded");
    h.state_mut().events.clear();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().events, vec![PaletteEvent::Disarm]);
    assert_eq!(h.state().panel.armed(), None);
}

#[test]
fn set_armed_highlights_item_and_edge_click_sets_style() {
    let mut h = palette_harness(PalettePanel::new());
    h.state_mut().panel.set_armed(Some("db".into()));
    h.run();
    assert_eq!(h.state().panel.armed(), Some("db"));
    click(&mut h, "Dotted");
    assert_eq!(
        h.state().events,
        vec![PaletteEvent::EdgeStyle("dotted".into())]
    );
    assert_eq!(h.state().panel.edge_style(), Some("dotted"));
    // An edge style does not arm anything and keeps the armed element item.
    assert_eq!(h.state().panel.armed(), Some("db"));
}

#[test]
fn double_click_places_at_centre_and_disarms() {
    let mut h = palette_harness(PalettePanel::new());
    h.run();
    let pos = h.get_by_label("Decision").rect().center();
    for _ in 0..2 {
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        h.step();
    }
    h.run();
    let ev = &h.state().events;
    assert!(
        ev.contains(&PaletteEvent::PlaceAtCentre("decision".into())),
        "events: {ev:?}"
    );
    assert_eq!(h.state().panel.armed(), None);
}

#[test]
fn recent_section_lists_last_six_most_recent_first() {
    let mut h = palette_harness(PalettePanel::new());
    h.run();
    assert!(h.query_by_label("Recent").is_none());
    click(&mut h, "Rectangle");
    click(&mut h, "Rounded");
    click(&mut h, "Decision");
    assert_eq!(h.state().panel.recent(), ["decision", "round", "rect"]);
    assert!(h.query_by_label("Recent").is_some());
    // The items now appear twice: in "Recent" and in "Basic".
    assert_eq!(h.get_all_by_label("Decision").count(), 2);
    // Using an older item again moves it to the front without duplicates.
    click(&mut h, "Rectangle");
    // (it is armed from the first click, so this one disarmed; it is still "used")
    click(&mut h, "Rectangle");
    assert_eq!(h.state().panel.recent()[0], "rect");
    assert_eq!(h.state().panel.recent().len(), 3);
}

#[test]
fn recent_is_capped_persisted_and_hidden_while_searching() {
    let mut panel = PalettePanel::new();
    panel.set_recent(
        [
            "a", "b", "rect", "a", "db", "round", "decision", "arrow", "x",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect(),
    );
    assert_eq!(
        panel.recent(),
        ["a", "b", "rect", "db", "round", "decision"],
        "dedupe and cap at 6"
    );
    let mut h = palette_harness(panel);
    h.run();
    // Unknown ids ("a", "b") are skipped; the known ones are listed before the sections.
    assert!(h.query_by_label("Recent").is_some());
    h.state_mut().panel.set_search("rect");
    h.run();
    assert!(h.query_by_label("Recent").is_none());
}

#[test]
fn dragging_an_item_sets_the_payload() {
    let mut h = palette_harness(PalettePanel::new());
    h.step();
    let start = h.get_by_label("Database").rect().center();
    h.hover_at(start);
    h.step();
    h.drag_at(start);
    h.step();
    h.hover_at(start + vec2(60.0, 40.0));
    h.step();
    h.hover_at(start + vec2(120.0, 90.0));
    h.step();
    assert_eq!(h.state().payload, Some(PaletteDragPayload("db".into())));
    assert_eq!(h.state().panel.recent(), ["db"]);
    h.drop_at(start + vec2(120.0, 90.0));
    h.step();
    h.step();
    assert!(
        egui::DragAndDrop::payload::<PaletteDragPayload>(&h.ctx).is_none(),
        "payload cleared after the drop"
    );
}

// ---------------------------------------------------------------------------------------------
// Inspector

const NODE: &str = "node";
const EDGE: &str = "edge";

fn node() -> ElementKind {
    ElementKind::new(NODE)
}

fn schema() -> InspectorSchema {
    let n = vec![node()];
    InspectorSchema {
        sections: vec![
            InspectorSection {
                title: "Node".into(),
                applies_to: n.clone(),
                fields: vec![
                    Field {
                        key: "id".into(),
                        label: "Id".into(),
                        ty: FieldType::Identifier,
                        help: None,
                    },
                    Field {
                        key: "label".into(),
                        label: "Label".into(),
                        ty: FieldType::MultilineText,
                        help: None,
                    },
                    Field {
                        key: "shape".into(),
                        label: "Shape".into(),
                        ty: FieldType::ShapePicker,
                        help: None,
                    },
                    Field {
                        key: "members".into(),
                        label: "Members".into(),
                        ty: FieldType::Lines {
                            add: "+attribute".into(),
                        },
                        help: None,
                    },
                ],
            },
            InspectorSection {
                title: "Style".into(),
                applies_to: vec![node(), ElementKind::new(EDGE)],
                fields: vec![
                    Field {
                        key: "fill".into(),
                        label: "Fill".into(),
                        ty: FieldType::Color,
                        help: None,
                    },
                    Field {
                        key: "locked".into(),
                        label: "Locked".into(),
                        ty: FieldType::Bool,
                        help: None,
                    },
                    Field {
                        key: "min_len".into(),
                        label: "Minimum length".into(),
                        ty: FieldType::Int { min: 1, max: 20 },
                        help: None,
                    },
                    Field {
                        key: "line".into(),
                        label: "Line".into(),
                        ty: FieldType::Enum(vec![
                            ("solid".into(), "Solid".into()),
                            ("dotted".into(), "Dotted".into()),
                        ]),
                        help: None,
                    },
                ],
            },
            InspectorSection {
                title: "General".into(),
                applies_to: vec![],
                fields: vec![Field {
                    key: "direction".into(),
                    label: "Direction".into(),
                    ty: FieldType::Enum(vec![
                        ("TD".into(), "Top down".into()),
                        ("LR".into(), "Left to right".into()),
                    ]),
                    help: None,
                }],
            },
        ],
    }
}

struct InspApp {
    panel: InspectorPanel,
    schema: InspectorSchema,
    ids: Vec<ElementId>,
    kinds: Vec<ElementKind>,
    values: HashMap<(u64, String), PropValue>,
    diagram: HashMap<String, PropValue>,
    config: InspectorConfigView,
    edits: Vec<InspectorEdit>,
    /// Frames in which `show` returned something.
    batches: usize,
}

impl InspApp {
    fn new(ids: &[u64]) -> Self {
        let mut a = Self {
            panel: InspectorPanel::new(),
            schema: schema(),
            ids: vec![],
            kinds: vec![],
            values: HashMap::new(),
            diagram: HashMap::new(),
            config: InspectorConfigView {
                kind_config_key: "flowchart",
                kind_keys: vec![
                    ConfigKeyView {
                        key: "nodeSpacing".into(),
                        ty: ConfigType::Number,
                        default: Some(json!(50)),
                    },
                    ConfigKeyView {
                        key: "htmlLabels".into(),
                        ty: ConfigType::Bool,
                        default: Some(json!(true)),
                    },
                    ConfigKeyView {
                        key: "curve".into(),
                        ty: ConfigType::Enum(&["basis", "linear", "step"]),
                        default: Some(json!("basis")),
                    },
                ],
                frontmatter: json!({}),
                valid_layouts: vec!["dagre".into(), "elk".into()],
                mermaid_disabled: false,
            },
            edits: vec![],
            batches: 0,
        };
        a.select(ids);
        a
    }

    fn select(&mut self, ids: &[u64]) {
        self.ids = ids.iter().map(|i| ElementId(*i)).collect();
        self.kinds = ids.iter().map(|_| node()).collect();
    }

    fn set(&mut self, id: u64, key: &str, v: PropValue) {
        self.values.insert((id, key.into()), v);
    }
}

fn insp_harness(app: InspApp) -> Harness<'static, InspApp> {
    Harness::builder()
        .with_size(vec2(300.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut InspApp| {
                let theme = Theme::new(Appearance::Light);
                let values = app.values.clone();
                let diagram = app.diagram.clone();
                let sel = InspectorSelection {
                    ids: app.ids.clone(),
                    kinds: app.kinds.clone(),
                    values: &|id, key| values.get(&(id.0, key.to_owned())).cloned(),
                };
                let shapes_list: Vec<(String, String)> = vec![
                    ("rect".into(), "Rectangle".into()),
                    ("diamond".into(), "Diamond".into()),
                    ("cyl".into(), "Database".into()),
                ];
                let shapes = ShapeCatalogue {
                    shapes: &shapes_list,
                    icon: &|_| None,
                };
                let out = app.panel.show(
                    ui,
                    &app.schema,
                    &sel,
                    &|k| diagram.get(k).cloned(),
                    &app.config,
                    &shapes,
                    &theme,
                );
                if !out.is_empty() {
                    app.batches += 1;
                }
                app.edits.extend(out);
            },
            app,
        )
}

/// The text field labelled `label`.
fn field<'a>(h: &'a Harness<'static, InspApp>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_label(label)
}

fn select_all_and_type(h: &mut Harness<'static, InspApp>, label: &str, text: &str) {
    field(h, label).focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    field(h, label).type_text(text);
    h.run();
}

fn commit(h: &mut Harness<'static, InspApp>) {
    h.key_press(Key::Enter);
    h.run();
}

fn ids(v: &[u64]) -> Vec<ElementId> {
    v.iter().map(|i| ElementId(*i)).collect()
}

#[test]
fn identifier_grammar() {
    for ok in ["a", "A1", "_x", "node_2", "é", "日本"] {
        assert!(validate_identifier(ok).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "1a",
        "a b",
        "a-b",
        "a.b",
        "end",
        "subgraph",
        "a\n",
        &"x".repeat(129),
    ] {
        assert!(validate_identifier(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn hex_normalisation() {
    assert_eq!(normalize_hex("#FF8800").unwrap(), "#ff8800");
    assert_eq!(normalize_hex(" f80 ").unwrap(), "#f80");
    assert_eq!(normalize_hex("#ff880080").unwrap(), "#ff880080");
    for bad in ["", "#", "red", "#ggg", "#12345", "#1234567"] {
        assert!(normalize_hex(bad).is_err(), "{bad}");
    }
}

#[test]
fn text_edit_commits_once_on_return_not_while_typing() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "label", PropValue::Str("Start".into()));
    let mut h = insp_harness(app);
    h.run();
    assert_eq!(field(&h, "Label").value().as_deref(), Some("Start"));
    select_all_and_type(&mut h, "Label", "Begin");
    assert!(h.state().edits.is_empty(), "no edit while typing");
    // Multi-line text commits on focus loss; click elsewhere.
    h.get_by_label("Id").focus();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "label".into(),
            value: PropValue::Str("Begin".into()),
        }]
    );
    h.run();
    h.run();
    assert_eq!(h.state().edits.len(), 1, "no repeated edit on later frames");
}

#[test]
fn unchanged_text_commits_nothing_and_escape_cancels() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "id", PropValue::Str("n1".into()));
    let mut h = insp_harness(app);
    h.run();
    // Focus and leave without typing.
    field(&h, "Id").focus();
    h.run();
    commit(&mut h);
    assert!(h.state().edits.is_empty());
    // Type, then Esc: nothing.
    select_all_and_type(&mut h, "Id", "n9");
    h.key_press(Key::Escape);
    h.run();
    h.run();
    assert!(h.state().edits.is_empty(), "{:?}", h.state().edits);
    assert_eq!(field(&h, "Id").value().as_deref(), Some("n1"));
}

#[test]
fn identifier_validation_blocks_invalid_input() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "id", PropValue::Str("n1".into()));
    let mut h = insp_harness(app);
    h.run();
    select_all_and_type(&mut h, "Id", "bad id");
    assert!(
        h.query_by_label("Use letters, digits and _ only").is_some(),
        "message shown while typing"
    );
    commit(&mut h);
    assert!(h.state().edits.is_empty(), "invalid id emits no edit");
    assert_eq!(field(&h, "Id").value().as_deref(), Some("n1"), "reverts");

    select_all_and_type(&mut h, "Id", "end");
    assert!(h.query_by_label("\"end\" is a reserved word").is_some());
    commit(&mut h);
    assert!(h.state().edits.is_empty());

    select_all_and_type(&mut h, "Id", "n2");
    assert!(h.query_by_label("Use letters, digits and _ only").is_none());
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "id".into(),
            value: PropValue::Str("n2".into()),
        }]
    );
}

#[test]
fn clearing_a_label_resets_it() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "label", PropValue::Str("Start".into()));
    let mut h = insp_harness(app);
    h.run();
    field(&h, "Label").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.key_press(Key::Backspace);
    h.run();
    h.get_by_label("Id").focus();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "label".into(),
            value: PropValue::None,
        }]
    );
}

#[test]
fn multi_select_shows_dash_for_mixed_and_one_edit_for_all() {
    let mut app = InspApp::new(&[1, 2, 3]);
    app.set(1, "label", PropValue::Str("A".into()));
    app.set(2, "label", PropValue::Str("B".into()));
    app.set(3, "label", PropValue::Str("A".into()));
    for i in 1..=3 {
        app.set(i, "fill", PropValue::Str("#ff0000".into()));
        app.set(i, "locked", PropValue::Bool(false));
    }
    app.set(2, "locked", PropValue::Bool(true));
    let mut h = insp_harness(app);
    h.run();
    // Mixed label shows "—"; equal fill shows the shared value; the Id section would be shared too.
    assert_eq!(field(&h, "Label").value().as_deref(), Some("—"));
    assert_eq!(field(&h, "Fill").value().as_deref(), Some("#ff0000"));
    assert!(h.query_by_label("3 × node").is_some());

    // Focusing the mixed field and leaving it untouched changes nothing.
    field(&h, "Label").focus();
    h.run();
    h.get_by_label("Id").focus();
    h.run();
    assert!(h.state().edits.is_empty());

    // Typing applies to all three in ONE edit.
    select_all_and_type(&mut h, "Label", "Same");
    h.get_by_label("Id").focus();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1, 2, 3]),
            key: "label".into(),
            value: PropValue::Str("Same".into()),
        }]
    );
}

#[test]
fn mixed_bool_shows_dash_button_and_sets_all() {
    let mut app = InspApp::new(&[1, 2]);
    app.set(1, "locked", PropValue::Bool(false));
    app.set(2, "locked", PropValue::Bool(true));
    let mut h = insp_harness(app);
    h.run();
    h.get_by_label("— Locked").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1, 2]),
            key: "locked".into(),
            value: PropValue::Bool(true),
        }]
    );
}

#[test]
fn bool_toggle_emits_one_edit() {
    let mut h = insp_harness(InspApp::new(&[7]));
    h.run();
    h.get_by_label("Locked").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[7]),
            key: "locked".into(),
            value: PropValue::Bool(true),
        }]
    );
}

#[test]
fn colour_validates_hex_and_normalises() {
    let mut h = insp_harness(InspApp::new(&[1]));
    h.run();
    select_all_and_type(&mut h, "Fill", "red");
    assert!(h
        .query_by_label("Use a hex colour such as #ff8800")
        .is_some());
    commit(&mut h);
    assert!(h.state().edits.is_empty());
    select_all_and_type(&mut h, "Fill", "#FF8800");
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "fill".into(),
            value: PropValue::Str("#ff8800".into()),
        }]
    );
}

#[test]
fn int_field_commits_typed_value_once() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "min_len", PropValue::Int(2));
    let mut h = insp_harness(app);
    h.run();
    let spin = h.get_by_role(Role::SpinButton);
    spin.click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::SpinButton).type_text("9");
    h.run();
    assert!(h.state().edits.is_empty(), "{:?}", h.state().edits);
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "min_len".into(),
            value: PropValue::Int(9),
        }]
    );
}

#[test]
fn enum_choice_emits_one_edit() {
    let mut app = InspApp::new(&[1, 2]);
    app.set(1, "line", PropValue::Str("solid".into()));
    app.set(2, "line", PropValue::Str("solid".into()));
    let mut h = insp_harness(app);
    h.run();
    h.get_by_label("Line: Solid").click();
    h.run();
    h.get_by_label("Dotted").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1, 2]),
            key: "line".into(),
            value: PropValue::Str("dotted".into()),
        }]
    );
}

#[test]
fn shape_picker_lists_all_shapes_and_emits_choice() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "shape", PropValue::Str("rect".into()));
    let mut h = insp_harness(app);
    h.run();
    h.get_by_label("Shape: Rectangle").click();
    h.run();
    for name in ["Rectangle", "Diamond", "Database"] {
        assert!(h.query_by_label(name).is_some(), "{name} in the picker");
    }
    h.get_by_label("Diamond").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "shape".into(),
            value: PropValue::Str("diamond".into()),
        }]
    );
}

#[test]
fn only_sections_valid_for_every_selected_kind_are_shown() {
    let mut app = InspApp::new(&[1, 2]);
    app.kinds[1] = ElementKind::new(EDGE);
    let mut h = insp_harness(app);
    h.run();
    assert!(h.query_by_label("Style").is_some());
    assert!(
        h.query_by_label("Node").is_none(),
        "node-only section hidden"
    );
    assert!(h.query_by_label("Id").is_none());
    assert!(h.query_by_label("Minimum length").is_some());
}

#[test]
fn nothing_selected_shows_diagram_tab() {
    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    assert!(h.query_by_label("Title").is_some());
    assert!(h.query_by_label("Appearance").is_some());
    assert!(h.query_by_label("Label").is_none());
    // Selecting something switches to the Element tab; deselecting goes back.
    h.state_mut().select(&[1]);
    h.run();
    h.run();
    assert_eq!(h.state().panel.tab(), InspectorTab::Element);
    assert!(h.query_by_label("Label").is_some());
}

#[test]
fn diagram_and_document_titles_are_independent() {
    let mut app = InspApp::new(&[]);
    app.diagram
        .insert("title".into(), PropValue::Str("A Gantt Diagram".into()));
    let mut h = insp_harness(app);
    h.run();
    assert_eq!(
        field(&h, "Diagram title").value().as_deref(),
        Some("A Gantt Diagram")
    );
    assert!(h.query_by_label("Document title").is_some());
    select_all_and_type(&mut h, "Diagram title", "Updated");
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Diagram {
            key: "title".into(),
            value: PropValue::Str("Updated".into())
        }]
    );
}

#[test]
fn title_and_accessibility_edits() {
    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    select_all_and_type(&mut h, "Title", "Order flow");
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Title(Some("Order flow".into()))]
    );

    h.state_mut().edits.clear();
    h.state_mut().config.frontmatter = json!({"title": "Order flow"});
    h.run();
    field(&h, "Title").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.key_press(Key::Backspace);
    h.run();
    commit(&mut h);
    assert_eq!(h.state().edits, vec![InspectorEdit::Title(None)]);

    h.state_mut().edits.clear();
    h.get_by_label("Accessibility").click();
    h.run();
    select_all_and_type(&mut h, "Accessible title", "Orders");
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Diagram {
            key: "accTitle".into(),
            value: PropValue::Str("Orders".into()),
        }]
    );
}

#[test]
fn diagram_schema_fields_use_diagram_edits() {
    let mut app = InspApp::new(&[]);
    app.diagram
        .insert("direction".into(), PropValue::Str("TD".into()));
    let mut h = insp_harness(app);
    h.run();
    h.get_by_label("Direction: Top down").click();
    h.run();
    h.get_by_label("Left to right").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Diagram {
            key: "direction".into(),
            value: PropValue::Str("LR".into()),
        }]
    );
}

fn config_value(h: &Harness<'static, InspApp>) -> Option<Value> {
    h.state()
        .config
        .frontmatter
        .pointer("/config/flowchart/nodeSpacing")
        .cloned()
}

#[test]
fn config_writes_only_non_default_values() {
    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    // The default is the placeholder; typing the default writes nothing.
    select_all_and_type(&mut h, "nodeSpacing", "50");
    commit(&mut h);
    assert!(h.state().edits.is_empty(), "{:?}", h.state().edits);

    select_all_and_type(&mut h, "nodeSpacing", "80");
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["flowchart".into(), "nodeSpacing".into()],
            value: Some(json!(80)),
        }]
    );

    // With 80 in the frontmatter, typing the default removes the key; the same value is a no-op.
    h.state_mut().edits.clear();
    h.state_mut().config.frontmatter = json!({"config": {"flowchart": {"nodeSpacing": 80}}});
    h.run();
    assert_eq!(config_value(&h), Some(json!(80)));
    assert_eq!(field(&h, "nodeSpacing").value().as_deref(), Some("80"));
    select_all_and_type(&mut h, "nodeSpacing", "80");
    commit(&mut h);
    assert!(h.state().edits.is_empty());
    select_all_and_type(&mut h, "nodeSpacing", "50");
    commit(&mut h);
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["flowchart".into(), "nodeSpacing".into()],
            value: None,
        }]
    );

    // Clearing the field also removes the key; text that is not a number is refused.
    h.state_mut().edits.clear();
    select_all_and_type(&mut h, "nodeSpacing", "wide");
    assert!(h.query_by_label("Enter a number").is_some());
    commit(&mut h);
    assert!(h.state().edits.is_empty());
}

#[test]
fn config_bool_and_enum_default_values_reset() {
    let mut app = InspApp::new(&[]);
    app.config.frontmatter =
        json!({"config": {"flowchart": {"htmlLabels": false, "curve": "step"}}});
    let mut h = insp_harness(app);
    h.run();
    // htmlLabels is explicitly false, default true: ticking it equals the default, so it is removed.
    h.get_by_label("htmlLabels").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["flowchart".into(), "htmlLabels".into()],
            value: None,
        }]
    );
    h.state_mut().edits.clear();
    h.get_by_label("curve: step").click();
    h.run();
    h.get_by_label("basis").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["flowchart".into(), "curve".into()],
            value: None,
        }]
    );
    h.state_mut().edits.clear();
    h.get_by_label("curve: step").click();
    h.run();
    h.get_by_label("linear").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["flowchart".into(), "curve".into()],
            value: Some(json!("linear")),
        }]
    );
}

#[test]
fn appearance_theme_and_layout_only_valid_values() {
    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    // flowchart defaults: theme redux-color, look neo, layout elk.
    h.get_by_label("Theme: Redux Color").click();
    h.run();
    h.get_by_label("Forest").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["theme".into()],
            value: Some(json!("forest")),
        }]
    );
    h.state_mut().edits.clear();
    h.get_by_label("Mermaid Settings").click();
    h.run();
    h.get_by_label("Layout: ELK").click();
    h.run();
    assert!(h.query_by_label("Dagre").is_some());
    assert!(
        h.query_by_label("Cose Bilkent").is_none(),
        "invalid for this type"
    );
    assert!(h.query_by_label("Tidy Tree").is_none());
    h.get_by_label("Dagre").click();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Config {
            path: vec!["layout".into()],
            value: Some(json!("dagre")),
        }]
    );
}

#[test]
fn mermaid_settings_is_collapsed_and_holds_render_only_keys() {
    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    h.run();
    assert!(h.query_by_label("Appearance").is_some());
    assert!(h.query_by_label("Mermaid Settings").is_some());
    // Collapsed: its keys and tip are not shown; Appearance keeps Theme and Look.
    assert!(h.query_by_label("Hand Draw Seed").is_none());
    assert!(h.query_by_label("Layout: ELK").is_none());
    assert!(h.query_all_by_label_contains("Theme").next().is_some());
    assert!(h.query_all_by_label_contains("Look").next().is_some());
    h.get_by_label("Mermaid Settings").click();
    h.run();
    assert!(h.query_by_label("Hand Draw Seed").is_some());
    assert!(h.query_by_label("Layout: ELK").is_some());
    assert!(h
        .query_by_label_contains("These settings change how Mermaid renders")
        .is_some());
}

#[test]
fn hand_drawn_seed_is_disabled_unless_look_is_hand_drawn() {
    let mut h0 = insp_harness(InspApp::new(&[]));
    h0.run();
    h0.get_by_label("Mermaid Settings").click();
    h0.run();
    assert!(h0
        .get_by_label("Hand Draw Seed")
        .accesskit_node()
        .is_disabled());

    let mut app = InspApp::new(&[]);
    app.config.frontmatter = json!({"config": {"look": "handDrawn"}});
    let mut h1 = insp_harness(app);
    h1.run();
    h1.get_by_label("Mermaid Settings").click();
    h1.run();
    assert!(!h1
        .get_by_label("Hand Draw Seed")
        .accesskit_node()
        .is_disabled());
}

#[test]
fn field_being_edited_commits_to_old_target_when_selection_changes() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "id", PropValue::Str("n1".into()));
    app.set(2, "id", PropValue::Str("n2".into()));
    let mut h = insp_harness(app);
    h.run();
    select_all_and_type(&mut h, "Id", "first");
    assert!(h.state().edits.is_empty());
    h.state_mut().select(&[2]);
    h.run();
    h.run();
    assert_eq!(
        h.state().edits,
        vec![InspectorEdit::Element {
            ids: ids(&[1]),
            key: "id".into(),
            value: PropValue::Str("first".into()),
        }],
        "committed to the element it was typed for"
    );
    assert_eq!(field(&h, "Id").value().as_deref(), Some("n2"));
}

#[test]
fn panels_draw_in_dark_theme_without_panicking() {
    let theme = Theme::new(Appearance::Dark);
    let mut h = Harness::builder()
        .with_size(Pos2::new(300.0, 500.0).to_vec2())
        .allow_missing_glyphs()
        .build_ui(move |ui| {
            let mut p = PalettePanel::new();
            p.set_armed(Some("rect".into()));
            let _ = p.show(ui, &palette(), &theme, &|_: &PaletteItem| None);
        });
    h.run();
}

mod props {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn identifier_validation_never_panics_and_accepts_only_word_characters(s in ".{0,200}") {
            if validate_identifier(&s).is_ok() {
                prop_assert!(!s.is_empty());
                prop_assert!(s.chars().all(|c| c.is_alphanumeric() || c == '_'));
                prop_assert!(!s.chars().next().unwrap().is_ascii_digit());
            }
        }

        #[test]
        fn generated_ids_are_valid(s in "[A-Za-z_][A-Za-z0-9_]{0,40}") {
            prop_assume!(!["end", "graph", "flowchart", "subgraph", "style", "class", "classDef",
                           "click", "linkStyle", "direction", "default"].contains(&s.as_str()));
            prop_assert!(validate_identifier(&s).is_ok());
        }

        #[test]
        fn hex_normalisation_is_idempotent(s in ".{0,20}") {
            if let Ok(n) = normalize_hex(&s) {
                prop_assert_eq!(normalize_hex(&n), Ok(n.clone()));
                prop_assert!(n.starts_with('#'));
            }
        }

        #[test]
        fn any_part_of_the_name_finds_the_item(name in "[A-Za-z ]{1,16}", a in 0usize..16, b in 0usize..16) {
            let it = item("x", &name, &[], "");
            let chars: Vec<char> = name.chars().collect();
            let (lo, hi) = (a.min(b).min(chars.len()), a.max(b).min(chars.len()));
            let part: String = chars[lo..hi].iter().collect();
            prop_assert!(item_matches(&it, &part));
        }

        #[test]
        fn matching_never_panics(q in ".{0,40}") {
            let it = item("id", "Name", &["alias"], "id[Text]");
            let _ = item_matches(&it, &q);
        }
    }
}

#[test]
fn mermaid_settings_and_accessibility_are_the_last_sections() {
    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    h.run();
    let y = |l: &str| h.get_by_label(l).rect().top();
    assert!(y("Appearance") < y("Mermaid Settings"));
    assert!(y("Diagram config") < y("Mermaid Settings"));
    assert!(y("Mermaid Settings") < y("Accessibility"));
    assert!(h.query_by_label("Accessibility Title").is_none());
}

#[test]
fn mermaid_settings_is_disabled_only_with_foreign_shapes() {
    let mut app = InspApp::new(&[]);
    app.config.mermaid_disabled = true;
    let mut h = insp_harness(app);
    h.run();
    h.get_by_label("Mermaid Settings").click();
    h.run();
    assert!(h
        .query_by_label_contains("Mermaid is unavailable while")
        .is_some());
    assert!(h
        .get_by_label("Hand Draw Seed")
        .accesskit_node()
        .is_disabled());
    assert!(h.get_by_label("Layout: ELK").accesskit_node().is_disabled());

    let mut h = insp_harness(InspApp::new(&[]));
    h.run();
    h.get_by_label("Mermaid Settings").click();
    h.run();
    assert!(h
        .query_by_label_contains("Mermaid is unavailable while")
        .is_none());
    assert!(!h.get_by_label("Layout: ELK").accesskit_node().is_disabled());
}

#[test]
fn pinned_sections_ignore_the_search_and_stay_open() {
    let mut panel = PalettePanel::new();
    panel.set_pinned(1);
    panel.set_search("zzz-no-match");
    let mut h = palette_harness(panel);
    let mut p = palette();
    p.sections.reverse(); // Edges first, so it is the pinned section
    h.state_mut().palette = p;
    h.run();
    assert_eq!(h.state().panel.pinned(), 1);
    // The pinned items are still there, the filtered ones are not.
    h.get_by_label("Arrow");
    h.get_by_label("Dotted");
    assert!(h.query_by_label("Rectangle").is_none());
    click(&mut h, "Dotted");
    assert_eq!(
        h.state().events,
        vec![PaletteEvent::EdgeStyle("dotted".into())]
    );
}

fn members_edit(h: &Harness<'_, InspApp>, value: &str) -> bool {
    h.state().edits.iter().any(|e| matches!(e,
        InspectorEdit::Element { key, value: PropValue::Str(v), .. } if key == "members" && v == value))
}

#[test]
fn the_lines_field_adds_removes_and_moves_rows() {
    let mut app = InspApp::new(&[1]);
    app.set(1, "members", PropValue::Str("+a\n+b".into()));
    let mut h = insp_harness(app);
    h.run();
    h.get_by_label("Add").click();
    h.run();
    assert!(
        members_edit(&h, "+a\n+b\n+attribute"),
        "{:?}",
        h.state().edits
    );

    let mut h = {
        let mut app = InspApp::new(&[1]);
        app.set(1, "members", PropValue::Str("+a\n+b".into()));
        insp_harness(app)
    };
    h.run();
    h.get_all_by_label("Move up")
        .nth(1)
        .expect("second row")
        .click();
    h.run();
    assert!(members_edit(&h, "+b\n+a"), "{:?}", h.state().edits);

    let mut h = {
        let mut app = InspApp::new(&[1]);
        app.set(1, "members", PropValue::Str("+a\n+b".into()));
        insp_harness(app)
    };
    h.run();
    h.get_all_by_label("Remove this row")
        .next()
        .expect("first row")
        .click();
    h.run();
    assert!(members_edit(&h, "+b"), "{:?}", h.state().edits);
}

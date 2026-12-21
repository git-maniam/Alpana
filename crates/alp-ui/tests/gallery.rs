//! egui_kittest tests for the New Diagram gallery, against stub kinds. The registry-backed checks
//! (every real kind has a card, "uml" finds Class, Swimlanes opens `swimlane-beta`) live in
//! `alp-app`, which is the crate that links the registry.

use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Since, SyntaxStatus, Template,
};
use alp_mermaid_common::KindDefaults;
use alp_ui::gallery::{starter_text, Filter, Gallery, GalleryEvent};
use alp_ui::theme::{Appearance, Theme};
use egui::vec2;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

struct Stub {
    id: &'static str,
    name: &'static str,
    category: GalleryCategory,
    status: SyntaxStatus,
    keywords: &'static [&'static str],
    synonyms: &'static [&'static str],
    templates: &'static [Template],
}

impl DiagramKind for Stub {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId(self.id)
    }
    fn display_name(&self) -> &'static str {
        self.name
    }
    fn category(&self) -> GalleryCategory {
        self.category
    }
    fn status(&self) -> SyntaxStatus {
        self.status
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        self.keywords
    }
    fn synonyms(&self) -> &'static [&'static str] {
        self.synonyms
    }
    fn templates(&self) -> &'static [Template] {
        self.templates
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "stub",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(1, 0, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://example.invalid/stub"
    }
}

static FLOW: Stub = Stub {
    id: "flow",
    name: "Flowchart",
    category: GalleryCategory::FlowAndProcess,
    status: SyntaxStatus::Stable,
    keywords: &["flowchart", "graph"],
    synonyms: &["flow"],
    templates: &[
        Template {
            name: "Decision",
            source: "flowchart TD\n    A --> B\n",
        },
        Template {
            name: "Phases",
            source: "flowchart LR\n    subgraph s\n    end\n",
        },
    ],
};
static LANES: Stub = Stub {
    id: "lanes",
    name: "Swimlanes",
    category: GalleryCategory::FlowAndProcess,
    status: SyntaxStatus::Beta,
    keywords: &["swimlane-beta"],
    synonyms: &[],
    templates: &[],
};
static CLASS: Stub = Stub {
    id: "class",
    name: "Class",
    category: GalleryCategory::SoftwareDesign,
    status: SyntaxStatus::Stable,
    keywords: &["classDiagram"],
    synonyms: &["uml", "objects"],
    templates: &[Template {
        name: "Inheritance",
        source: "classDiagram\n    A <|-- B\n",
    }],
};
static GANTT: Stub = Stub {
    id: "gantt",
    name: "Gantt",
    category: GalleryCategory::Planning,
    status: SyntaxStatus::Stable,
    keywords: &["gantt"],
    synonyms: &["schedule"],
    templates: &[],
};
static MIND: Stub = Stub {
    id: "mind",
    name: "Mindmap",
    category: GalleryCategory::ThinkingAndStrategy,
    status: SyntaxStatus::Stable,
    keywords: &["mindmap"],
    synonyms: &[],
    templates: &[],
};

fn kinds() -> Vec<&'static dyn DiagramKind> {
    vec![&FLOW, &LANES, &CLASS, &GANTT, &MIND]
}

struct App {
    gallery: Gallery,
    events: Vec<GalleryEvent>,
}

fn harness() -> Harness<'static, App> {
    Harness::builder()
        .with_size(vec2(900.0, 640.0))
        .with_step_dt(0.02)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut App| {
                let theme = Theme::new(Appearance::Light);
                if let Some(ev) = app.gallery.show(ui, &theme) {
                    app.events.push(ev);
                }
            },
            App {
                gallery: Gallery::new(&kinds()),
                events: vec![],
            },
        )
}

fn names_shown(g: &Gallery) -> Vec<&'static str> {
    g.groups()
        .iter()
        .flat_map(|(_, ids)| ids.iter().map(|i| g.entries()[*i].name()))
        .collect()
}

#[test]
fn renders_one_card_per_kind() {
    let mut h = harness();
    h.run();
    for k in kinds() {
        assert!(
            h.query_by_label(k.display_name()).is_some(),
            "{} has a card",
            k.display_name()
        );
    }
    // One card per kind plus the Free Hand Canvas card.
    assert_eq!(h.state().gallery.entries().len(), 6);
    assert!(h.query_by_label("Free Hand Canvas").is_some());
}

#[test]
fn groups_follow_category_order_and_skip_empty_ones() {
    let g = Gallery::new(&kinds());
    let cats: Vec<_> = g.groups().iter().map(|(c, _)| *c).collect();
    assert_eq!(
        cats,
        [
            GalleryCategory::FlowAndProcess,
            GalleryCategory::SoftwareDesign,
            GalleryCategory::Planning,
            GalleryCategory::ThinkingAndStrategy,
            GalleryCategory::FreeHand,
        ]
    );
    let mut g = g;
    g.set_filter(Filter::Category(GalleryCategory::Planning));
    assert_eq!(names_shown(&g), ["Gantt"]);
}

#[test]
fn hidden_selection_is_cleared_when_filter_or_search_changes() {
    let mut g = Gallery::new(&kinds());
    g.select(Some(0));
    g.set_query("flow");
    assert_eq!(g.selected(), Some(0));
    g.set_query("gantt");
    assert_eq!(g.selected(), None);
    assert!(g.create_event().is_none());

    g.set_query("");
    g.select(Some(0));
    g.set_filter(Filter::Category(GalleryCategory::Planning));
    assert_eq!(g.selected(), None);
    assert!(g.create_event().is_none());
}

#[test]
fn search_matches_name_synonym_keyword_and_category() {
    let mut g = Gallery::new(&kinds());
    for (q, want) in [
        ("uml", vec!["Class"]),
        ("UML", vec!["Class"]),
        ("swimlane-beta", vec!["Swimlanes"]),
        ("schedule", vec!["Gantt"]),
        ("planning", vec!["Gantt"]),
        ("graph", vec!["Flowchart"]),
        ("class obj", vec!["Class"]),
        (
            "",
            vec![
                "Flowchart",
                "Swimlanes",
                "Class",
                "Gantt",
                "Mindmap",
                "Free Hand Canvas",
            ],
        ),
        ("zzz", vec![]),
    ] {
        g.set_query(q);
        assert_eq!(names_shown(&g), want, "query {q:?}");
    }
}

#[test]
fn the_search_box_has_an_accessible_name() {
    use egui_kittest::kittest::NodeT;
    let mut h = harness();
    h.run();
    let field = h.get_by_role(egui::accesskit::Role::TextInput);
    assert_eq!(
        field.accesskit_node().label().as_deref(),
        Some("Search diagrams…")
    );
}

#[test]
fn typing_in_the_search_box_filters_the_cards() {
    let mut h = harness();
    h.run();
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text("uml");
    h.run();
    assert_eq!(h.state().gallery.query(), "uml");
    assert!(h.query_by_label("Class").is_some());
    assert!(h.query_by_label("Gantt").is_none());
    h.state_mut().gallery.set_query("zzz");
    h.run();
    assert!(h.query_by_label("No matching diagram types").is_some());
}

#[test]
fn badges_beta_and_code_only() {
    let g = Gallery::new(&kinds());
    let lanes = g.entries().iter().find(|e| e.name() == "Swimlanes");
    assert!(lanes.is_some_and(|e| e.is_beta()));
    // A stub with no real parser behind it is code only. (Stubs that share an id with a real
    // kind are detected as that kind, so they are not.)
    let stub = g.entries().iter().find(|e| e.name() == "Mindmap");
    assert!(stub.is_some_and(|e| e.is_code_only()));
    assert!(!g
        .entries()
        .iter()
        .any(|e| e.name() == "Mindmap" && e.is_beta()));
}

/// A stub with the id of the real flowchart, so the gallery draws it from its starter text.
static REAL_FLOW: Stub = Stub {
    id: "flowchart",
    name: "Flowchart",
    category: GalleryCategory::FlowAndProcess,
    status: SyntaxStatus::Stable,
    keywords: &["flowchart"],
    synonyms: &[],
    templates: &[
        Template {
            name: "Decision",
            source: "flowchart TD\n    A --> B\n",
        },
        Template {
            name: "Phases",
            source: "flowchart LR\n    A --> B --> C\n",
        },
    ],
};

fn preview_harness() -> Harness<'static, App> {
    let kinds: Vec<&'static dyn DiagramKind> = vec![&REAL_FLOW, &MIND];
    Harness::builder()
        .with_size(vec2(900.0, 640.0))
        .with_step_dt(0.02)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut App| {
                let theme = Theme::new(Appearance::Light);
                if let Some(ev) = app.gallery.show(ui, &theme) {
                    app.events.push(ev);
                }
            },
            App {
                gallery: Gallery::new(&kinds),
                events: vec![],
            },
        )
}

#[test]
fn tiles_build_a_rendered_preview_for_a_drawable_kind_and_keep_the_text_for_the_rest() {
    use alp_ui::gallery_preview::PreviewKey;
    let mut h = preview_harness();
    h.run();
    let g = &h.state().gallery;
    assert!(
        !g.previews_pending(),
        "the visible tiles' previews are built"
    );
    let flow = g.previews().preview(&PreviewKey::new(&REAL_FLOW, 0, false));
    assert!(flow.is_some_and(|p| !p.scene().is_empty()));
    // A code-only type has no preview, so its tile falls back to the source text.
    assert!(g
        .previews()
        .preview(&PreviewKey::new(&MIND, 0, false))
        .is_none());
    // The cards stay reachable by their names.
    assert!(h.query_by_label("Flowchart").is_some());
    assert!(h.query_by_label("Mindmap").is_some());
}

#[test]
fn a_selected_tile_previews_the_chosen_template() {
    use alp_ui::gallery_preview::PreviewKey;
    let mut h = preview_harness();
    h.state_mut().gallery.select(Some(0));
    h.state_mut().gallery.set_template(1);
    h.run();
    let g = &h.state().gallery;
    assert!(g
        .previews()
        .preview(&PreviewKey::new(&REAL_FLOW, 1, false))
        .is_some());
}

#[test]
fn starter_text_uses_template_or_header() {
    assert_eq!(starter_text(&FLOW, 0), "flowchart TD\n    A --> B\n");
    assert_eq!(
        starter_text(&FLOW, 1),
        "flowchart LR\n    subgraph s\n    end\n"
    );
    assert_eq!(starter_text(&FLOW, 99), starter_text(&FLOW, 1), "clamped");
    assert_eq!(starter_text(&LANES, 0), "swimlane-beta\n");
}

#[test]
fn create_button_needs_a_selection_and_uses_the_chosen_template() {
    let mut h = harness();
    h.run();
    assert!(h.state().gallery.create_event().is_none());
    h.get_by_label("Flowchart").click();
    h.run();
    h.get_by_label("Phases").click();
    // The bindu slides to the new tab over 0.12 s, longer than `run` allows.
    h.run_steps(10);
    assert_eq!(h.state().gallery.template(), 1);
    h.get_by_label("Create").click();
    h.run();
    assert_eq!(
        h.state().events,
        [GalleryEvent::Create {
            kind: DiagramTypeId("flow"),
            text: "flowchart LR\n    subgraph s\n    end\n".into()
        }]
    );
}

#[test]
fn double_click_creates_with_the_first_template_and_a_blank_type_gets_its_header() {
    let mut h = harness();
    h.run();
    for _ in 0..2 {
        h.get_by_label("Swimlanes").click();
        h.step();
    }
    h.run();
    assert_eq!(
        h.state().events,
        [GalleryEvent::Create {
            kind: DiagramTypeId("lanes"),
            text: "swimlane-beta\n".into()
        }]
    );
}

#[test]
fn selecting_another_card_resets_the_template() {
    let mut g = Gallery::new(&kinds());
    g.select(Some(0));
    g.set_template(1);
    g.select(Some(0));
    assert_eq!(g.template(), 1, "re-selecting keeps it");
    g.select(Some(2));
    assert_eq!(g.template(), 0);
    g.select(Some(99));
    assert_eq!(g.selected(), None);
}

#[test]
fn cancel_open_file_and_escape() {
    let mut h = harness();
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    h.get_by_label("Open File…").click();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(
        h.state().events,
        [
            GalleryEvent::Cancel,
            GalleryEvent::OpenFile,
            GalleryEvent::Cancel
        ]
    );
}

#[test]
fn every_category_has_its_own_hue() {
    use alp_ui::gallery::category_hue;
    let hues: std::collections::HashSet<usize> = GalleryCategory::ALL
        .iter()
        .map(|c| category_hue(*c))
        .collect();
    assert_eq!(hues.len(), GalleryCategory::ALL.len());
    // Vermilion (0) belongs to "All".
    assert!(!hues.contains(&0));
}

fn recent_files() -> Vec<std::path::PathBuf> {
    vec![
        "/work/diagrams/alpha.mmd".into(),
        "/work/diagrams/beta.mmd".into(),
        "/tmp/gamma.mmd".into(),
    ]
}

#[test]
fn recent_filter_lists_files_and_search_narrows_them() {
    let mut g = Gallery::new(&kinds());
    assert_eq!(g.recent_files().len(), 0);
    g.set_recent(recent_files());
    assert_eq!(g.recent_files().len(), 3);
    g.set_query("beta");
    let shown = g.recent_files();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].ends_with("beta.mmd"));
    g.set_filter(Filter::Recent);
    assert!(g.groups().is_empty(), "no diagram groups under Recent");
}

#[test]
fn clicking_a_recent_file_yields_open_recent() {
    let mut h = harness();
    h.state_mut().gallery.set_recent(recent_files());
    h.run();
    h.get_by_label("Recent").click();
    h.run();
    assert_eq!(h.state().gallery.filter(), Filter::Recent);
    h.get_by_label("beta.mmd").click();
    h.run();
    assert_eq!(
        h.state().events,
        [GalleryEvent::OpenRecent("/work/diagrams/beta.mmd".into())]
    );
}

#[test]
fn empty_recent_list_shows_a_message() {
    let mut h = harness();
    h.state_mut().gallery.set_filter(Filter::Recent);
    h.run();
    assert!(h.query_by_label("No recent files").is_some());
    assert!(h.state().events.is_empty());
}

#[test]
fn the_free_hand_card_is_always_there_and_creates_a_canvas() {
    let mut g = Gallery::new(&kinds());
    for filter in [Filter::All, Filter::Category(GalleryCategory::FreeHand)] {
        g.set_filter(filter);
        assert!(names_shown(&g).contains(&"Free Hand Canvas"), "{filter:?}");
    }
    g.set_filter(Filter::All);
    g.set_query("mixed");
    assert_eq!(names_shown(&g), ["Free Hand Canvas"]);
    let i = g
        .entries()
        .iter()
        .position(alp_ui::gallery::Entry::is_canvas)
        .unwrap();
    g.select(Some(i));
    assert_eq!(
        g.create_event(),
        Some(alp_ui::gallery::GalleryEvent::CreateCanvas)
    );
    for dark in [false, true] {
        assert!(!alp_ui::gallery_preview::free_hand_art(dark).is_empty());
    }
}

#[test]
fn format_icons_follow_what_each_entry_can_produce() {
    let g = Gallery::new(&kinds());
    for e in g.entries() {
        let c = e.compat();
        match e.kind() {
            Some(k) => {
                assert!(c.mermaid, "{} is Mermaid", e.name());
                assert_eq!(c.python, k.python_target().is_available(), "{}", e.name());
            }
            None => {
                assert!(!c.mermaid && c.python, "Free Hand is Python only");
            }
        }
    }
}

#[test]
fn every_type_with_templates_also_offers_a_blank_header_only_choice() {
    let g = Gallery::new(alp_diagrams::registry().all());
    let mut checked = 0;
    for e in g.entries().iter().filter(|e| e.has_blank_choice()) {
        let blank = e.starter(e.templates().len());
        let kind = e.kind().expect("a kind");
        let header = kind.header_keywords()[0];
        assert_eq!(blank, format!("{header}\n"), "{}", e.name());
        // The first choice is still the example.
        assert_ne!(e.starter(0), blank, "{}", e.name());
        checked += 1;
    }
    assert!(checked > 10, "only {checked} types offer Blank");
    // Pie ships a "Blank Pie" template already: no second blank.
    let pie = g
        .entries()
        .iter()
        .find(|e| e.kind().is_some_and(|k| k.id().0 == "pie"))
        .expect("pie");
    assert!(!pie.has_blank_choice());
}

#[test]
fn every_type_with_an_example_offers_a_tutorial_that_still_parses_cleanly() {
    use alp_ui::editor::Editor;
    let g = Gallery::new(alp_diagrams::registry().all());
    let mut checked = 0;
    for e in g.entries().iter().filter(|e| e.has_tutorial_choice()) {
        let tutorial = e.starter(e.template_choices() - 1);
        let example = e.starter(0);
        assert!(
            tutorial.contains("%% Tutorial:"),
            "{}: {tutorial}",
            e.name()
        );
        assert!(
            tutorial.contains(e.kind().unwrap().docs_url()),
            "{}",
            e.name()
        );
        // Only comment lines were added.
        let kept: Vec<&str> = tutorial.lines().filter(|l| !l.starts_with("%% ")).collect();
        assert_eq!(kept, example.lines().collect::<Vec<_>>(), "{}", e.name());
        let (plain, annotated) = (Editor::new(&example), Editor::new(&tutorial));
        assert_eq!(
            annotated.has_errors(),
            plain.has_errors(),
            "{}: {tutorial}",
            e.name()
        );
        assert_eq!(
            annotated.engine().elements().len(),
            plain.engine().elements().len(),
            "{}",
            e.name()
        );
        checked += 1;
    }
    assert!(checked > 25, "only {checked} types offer a Tutorial");
}

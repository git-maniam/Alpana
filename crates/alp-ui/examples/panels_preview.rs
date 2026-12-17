//! Manual check of the palette and inspector panels, light and dark side by side, with a fake
//! schema. Edits are applied to the fake data so the panels behave as in the app.
//!
//! Run with `cargo run -p alp-ui --example panels_preview`.

use std::collections::HashMap;

use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_core::{ElementId, ElementKind, PropValue};
use alp_mermaid_common::config::ConfigType;
use alp_render::{Color, Prim, Scene, Stroke};
use alp_ui::inspector::{
    ConfigKeyView, InspectorConfigView, InspectorEdit, InspectorPanel, InspectorSelection,
    ShapeCatalogue,
};
use alp_ui::palette::{PaletteEvent, PalettePanel};
use alp_ui::theme::{Appearance, Theme};
use kurbo::{BezPath, Circle, Point, Rect, RoundedRect, Shape};
use serde_json::json;

/// Scene of a shape key, in a neutral earth colour: enough to see the icon painter work.
fn shape_scene(shape: &str) -> Option<Scene> {
    let path = match shape {
        "rect" => Rect::new(0.0, 0.0, 80.0, 50.0).to_path(0.1),
        "round" => RoundedRect::new(0.0, 0.0, 80.0, 50.0, 14.0).to_path(0.1),
        "stadium" => RoundedRect::new(0.0, 0.0, 80.0, 50.0, 25.0).to_path(0.1),
        "circle" => Circle::new(Point::new(25.0, 25.0), 25.0).to_path(0.1),
        "diamond" => {
            let mut p = BezPath::new();
            p.move_to((40.0, 0.0));
            p.line_to((80.0, 25.0));
            p.line_to((40.0, 50.0));
            p.line_to((0.0, 25.0));
            p.close_path();
            p
        }
        _ => return None,
    };
    let mut scene = Scene::new();
    scene.push(Prim::Path {
        path,
        fill: Some(Color(0xd9, 0xc7, 0xa8, 0x90)),
        stroke: Some(Stroke {
            color: Color(0x4a, 0x35, 0x28, 0xff),
            width: 2.0,
            dash: None,
        }),
    });
    Some(scene)
}

fn palette() -> Palette {
    let item = |id: &str, name: &str, aliases: &[&str], hint: &str| PaletteItem {
        id: id.into(),
        name: name.into(),
        aliases: aliases.iter().map(|s| (*s).to_owned()).collect(),
        syntax_hint: hint.into(),
        icon_shape: id.into(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: vec![],
        },
    };
    let edge = |id: &str, name: &str, hint: &str| PaletteItem {
        action: PaletteAction::EdgeStyle { props: vec![] },
        icon_shape: String::new(),
        ..item(id, name, &[], hint)
    };
    Palette {
        sections: vec![
            PaletteSection {
                title: "Basic".into(),
                items: vec![
                    item("rect", "Rectangle", &["box"], "id[Text]"),
                    item("round", "Rounded", &[], "id(Text)"),
                    item("stadium", "Stadium", &["pill"], "id([Text])"),
                    item("circle", "Circle", &["ellipse"], "id((Text))"),
                    item("diamond", "Decision", &["rhombus"], "id{Text}"),
                    item("cyl", "Database", &["cylinder"], "id[(Text)]"),
                ],
            },
            PaletteSection {
                title: "Edges".into(),
                items: vec![
                    edge("arrow", "Arrow", "A --> B"),
                    edge("dotted", "Dotted", "A -.-> B"),
                    edge("thick", "Thick", "A ==> B"),
                ],
            },
        ],
    }
}

fn schema() -> InspectorSchema {
    let field = |key: &str, label: &str, ty: FieldType| Field {
        key: key.into(),
        label: label.into(),
        ty,
        help: None,
    };
    InspectorSchema {
        sections: vec![
            InspectorSection {
                title: "Node".into(),
                applies_to: vec![ElementKind::new("node")],
                fields: vec![
                    field("id", "Id", FieldType::Identifier),
                    field("label", "Label", FieldType::MultilineText),
                    field("shape", "Shape", FieldType::ShapePicker),
                ],
            },
            InspectorSection {
                title: "Style".into(),
                applies_to: vec![ElementKind::new("node")],
                fields: vec![
                    field("fill", "Fill", FieldType::Color),
                    field("stroke", "Stroke", FieldType::Color),
                    field(
                        "min_len",
                        "Minimum length",
                        FieldType::Int { min: 1, max: 20 },
                    ),
                    field("locked", "Locked", FieldType::Bool),
                ],
            },
            InspectorSection {
                title: "General".into(),
                applies_to: vec![],
                fields: vec![field(
                    "direction",
                    "Direction",
                    FieldType::Enum(vec![
                        ("TD".into(), "Top down".into()),
                        ("LR".into(), "Left to right".into()),
                    ]),
                )],
            },
        ],
    }
}

/// One column: a palette and an inspector with their fake data.
struct Column {
    palette_panel: PalettePanel,
    inspector: InspectorPanel,
    values: HashMap<(u64, String), PropValue>,
    diagram: HashMap<String, PropValue>,
    config: InspectorConfigView,
    selected: Vec<u64>,
    log: Vec<String>,
}

impl Column {
    fn new() -> Self {
        let mut values = HashMap::new();
        for (id, label) in [(1u64, "Start"), (2, "Validate"), (3, "Ship")] {
            values.insert((id, "id".into()), PropValue::Str(format!("n{id}")));
            values.insert((id, "label".into()), PropValue::Str(label.into()));
            values.insert((id, "shape".into()), PropValue::Str("rect".into()));
            values.insert((id, "fill".into()), PropValue::Str("#f4e9d4".into()));
            values.insert((id, "min_len".into()), PropValue::Int(1));
        }
        values.insert((2, "shape".into()), PropValue::Str("diamond".into()));
        Self {
            palette_panel: PalettePanel::new(),
            inspector: InspectorPanel::new(),
            values,
            diagram: HashMap::from([("direction".into(), PropValue::Str("TD".into()))]),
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
                frontmatter: json!({"title": "Order flow"}),
                valid_layouts: vec!["dagre".into(), "elk".into()],
                mermaid_disabled: false,
            },
            selected: vec![1],
            log: Vec::new(),
        }
    }

    fn apply(&mut self, edit: InspectorEdit) {
        if !matches!(edit, InspectorEdit::Tofu { .. }) {
            self.log.push(format!("{edit:?}"));
        }
        match edit {
            InspectorEdit::Tofu { .. } => return,
            InspectorEdit::Element { ids, key, value } => {
                for id in ids {
                    self.values.insert((id.0, key.clone()), value.clone());
                }
            }
            InspectorEdit::Diagram { key, value } => {
                self.diagram.insert(key, value);
            }
            InspectorEdit::Title(t) => {
                self.config.frontmatter["title"] = t.map_or(json!(null), |t| json!(t));
            }
            InspectorEdit::ConfigMany(_) => {}
            InspectorEdit::Config { path, value } => {
                let mut node = &mut self.config.frontmatter;
                node = &mut node["config"];
                if node.is_null() {
                    *node = json!({});
                }
                let (last, parents) = path.split_last().expect("non-empty path");
                for p in parents {
                    if node.get(p).is_none_or(|v| !v.is_object()) {
                        node[p] = json!({});
                    }
                    node = &mut node[p];
                }
                match value {
                    Some(v) => node[last] = v,
                    None => {
                        if let Some(o) = node.as_object_mut() {
                            o.remove(last);
                        }
                    }
                }
            }
        }
        if self.log.len() > 6 {
            self.log.remove(0);
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, appearance: Appearance) {
        let theme = Theme::new(appearance);
        ui.set_style(theme.style());
        egui::Frame::new().fill(theme.panel_bg()).show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            ui.horizontal(|ui| {
                ui.label(format!("{appearance:?}"));
                for sel in [vec![], vec![1], vec![1, 3], vec![1, 2]] {
                    if ui
                        .selectable_label(self.selected == sel, format!("sel {sel:?}"))
                        .clicked()
                    {
                        self.selected = sel;
                    }
                }
            });
            ui.separator();
            ui.columns(2, |cols| {
                let events = cols[0].scope(|ui| {
                    ui.set_height(520.0);
                    self.palette_panel
                        .show(ui, &palette(), &theme, &|it: &PaletteItem| {
                            shape_scene(&it.icon_shape)
                        })
                });
                for e in events.inner {
                    self.log.push(format!("{e:?}"));
                    if let PaletteEvent::PlaceAtCentre(id) = &e {
                        self.log.push(format!("place {id}"));
                    }
                }
                let values = self.values.clone();
                let diagram = self.diagram.clone();
                let sel = InspectorSelection {
                    ids: self.selected.iter().map(|i| ElementId(*i)).collect(),
                    kinds: self
                        .selected
                        .iter()
                        .map(|_| ElementKind::new("node"))
                        .collect(),
                    values: &|id, key| values.get(&(id.0, key.to_owned())).cloned(),
                };
                let shapes: Vec<(String, String)> = [
                    ("rect", "Rectangle"),
                    ("round", "Rounded"),
                    ("stadium", "Stadium"),
                    ("circle", "Circle"),
                    ("diamond", "Decision"),
                ]
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect();
                let catalogue = ShapeCatalogue {
                    shapes: &shapes,
                    icon: &shape_scene,
                };
                let edits = cols[1].scope(|ui| {
                    ui.set_height(520.0);
                    self.inspector.show(
                        ui,
                        &schema(),
                        &sel,
                        &|k| diagram.get(k).cloned(),
                        &self.config,
                        &catalogue,
                        &theme,
                    )
                });
                for e in edits.inner {
                    self.apply(e);
                }
            });
            ui.separator();
            for line in &self.log {
                ui.label(
                    egui::RichText::new(line)
                        .small()
                        .color(theme.text_secondary()),
                );
            }
        });
    }
}

struct Preview {
    light: Column,
    dark: Column,
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.columns(2, |cols| {
                self.light.show(&mut cols[0], Appearance::Light);
                self.dark.show(&mut cols[1], Appearance::Dark);
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Alpana panels preview",
        options,
        Box::new(|_cc| {
            Ok(Box::new(Preview {
                light: Column::new(),
                dark: Column::new(),
            }))
        }),
    )
}

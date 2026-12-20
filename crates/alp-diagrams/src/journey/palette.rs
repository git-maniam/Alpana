//! Palette, inspector schema, icons and starter templates for User Journey (spec §12.8, §7.4,
//! §7.5).

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::basic_shapes::circle;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn item(
    id: &str,
    name: &str,
    hint: &str,
    kind: &str,
    icon: &str,
    aliases: &[&str],
    props: Vec<(&str, PropValue)>,
) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        syntax_hint: hint.to_owned(),
        icon_shape: icon.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        },
    }
}

/// The palette: Section, Task, Actor.
pub fn palette() -> Palette {
    Palette {
        sections: vec![
            PaletteSection {
                title: "Journey".to_owned(),
                items: vec![
                    item(
                        "section:new",
                        "Section",
                        "section Name",
                        "section",
                        "section",
                        &["phase", "stage"],
                        vec![("label", s("New section"))],
                    ),
                    item(
                        "task:new",
                        "Task",
                        "Task name: 5: Actor",
                        "task",
                        "task",
                        &["step", "touchpoint"],
                        vec![
                            ("label", s("New task")),
                            ("score", PropValue::Int(3)),
                            ("actors", s("Me")),
                        ],
                    ),
                ],
            },
            PaletteSection {
                title: "Actors".to_owned(),
                items: vec![item(
                    "actor:new",
                    "Actor",
                    "Name (drop on a task)",
                    "actor",
                    "actor",
                    &["persona", "person", "role"],
                    vec![("label", s("New actor"))],
                )],
            },
        ],
    }
}

fn field(key: &str, label: &str, ty: FieldType, help: Option<&str>) -> Field {
    Field {
        key: key.to_owned(),
        label: label.to_owned(),
        ty,
        help: help.map(str::to_owned),
    }
}

fn section(title: &str, kind: Option<&str>, fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: kind.map(ElementKind::new).into_iter().collect(),
        fields,
    }
}

/// The inspector: section, task, actor and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    InspectorSchema {
        sections: vec![
            section(
                "Section",
                Some("section"),
                vec![field("label", "Name", FieldType::Text, None)],
            ),
            section(
                "Task",
                Some("task"),
                vec![
                    field("label", "Name", FieldType::Text, None),
                    field(
                        "score",
                        "Score",
                        FieldType::Int { min: 1, max: 5 },
                        Some("1 is low and 5 is high. Dragging a task up or down changes it."),
                    ),
                    field(
                        "actors",
                        "Actors",
                        FieldType::Text,
                        Some("Comma separated: Me, Cat"),
                    ),
                ],
            ),
            section(
                "Actor",
                Some("actor"),
                vec![field(
                    "label",
                    "Name",
                    FieldType::Text,
                    Some("Renames the actor in every task."),
                )],
            ),
            section(
                "User journey",
                None,
                vec![
                    field("title", "Title", FieldType::Text, None),
                    field("accTitle", "Accessible title", FieldType::Text, None),
                    field("accDescr", "Accessible description", FieldType::MultilineText, None),
                ],
            ),
        ],
    }
}

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn stroke(p: BezPath) -> Prim {
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke {
            color: ink(),
            width: 1.5,
            dash: None,
        }),
    }
}

fn bar(r: Rect) -> Prim {
    let c = ink();
    Prim::Path {
        path: r.to_path(0.1),
        fill: Some(Color(c.0, c.1, c.2, 90)),
        stroke: None,
    }
}

/// Small stroke-only drawings (56 x 36 px) for the palette.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    match key {
        "section" => {
            scene.push(stroke(Rect::new(6.0, 5.0, 50.0, 14.0).to_path(0.1)));
            scene.push(bar(Rect::new(6.0, 5.0, 50.0, 14.0)));
            scene.push(stroke(Rect::new(6.0, 19.0, 26.0, 31.0).to_path(0.1)));
            scene.push(stroke(Rect::new(30.0, 19.0, 50.0, 31.0).to_path(0.1)));
        }
        "task" => {
            scene.push(stroke(Rect::new(10.0, 3.0, 46.0, 14.0).to_path(0.1)));
            scene.push(stroke(circle(Point::new(28.0, 24.0), 7.0)));
            let mut mouth = BezPath::new();
            mouth.move_to(Point::new(24.5, 26.0));
            mouth.quad_to(Point::new(28.0, 30.0), Point::new(31.5, 26.0));
            scene.push(stroke(mouth));
        }
        "actor" => {
            scene.push(stroke(Rect::new(6.0, 8.0, 50.0, 28.0).to_path(0.1)));
            scene.push(stroke(circle(Point::new(16.0, 18.0), 5.0)));
            scene.push(bar(Rect::new(26.0, 16.0, 44.0, 20.0)));
        }
        _ => return None,
    }
    Some(scene)
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "My working day",
        source: "journey\n    title My working day\n    section Go to work\n        Make tea: 5: Me\n        Go upstairs: 3: Me\n        Do work: 1: Me, Cat\n    section Go home\n        Go downstairs: 5: Me\n        Sit down: 5: Me\n",
    },
    Template {
        name: "Online order",
        source: "journey\n    title Buying a book online\n    section Discover\n        Search the shop: 4: Customer\n        Read reviews: 3: Customer\n    section Buy\n        Check out: 2: Customer, Support\n        Pay: 3: Customer\n    section Receive\n        Track the parcel: 4: Customer\n        Open the box: 5: Customer\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

//! Palette, inspector schema, icons and starter templates for Timeline (spec §12.17, §7.4, §7.5).

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn item(id: &str, name: &str, hint: &str, kind: &str, label: &str, aliases: &[&str]) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        syntax_hint: hint.to_owned(),
        icon_shape: kind.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: vec![("label".to_owned(), s(label))],
        },
    }
}

/// The palette: Section, Time period, Event.
pub fn palette() -> Palette {
    Palette {
        sections: vec![PaletteSection {
            title: "Timeline".to_owned(),
            items: vec![
                item(
                    "section:new",
                    "Section",
                    "section Name",
                    "section",
                    "New section",
                    &["age", "era", "group"],
                ),
                item(
                    "period:new",
                    "Time period",
                    "period : event",
                    "period",
                    "New period",
                    &["date", "year", "time"],
                ),
                item(
                    "event:new",
                    "Event",
                    ": event",
                    "event",
                    "New event",
                    &["milestone", "entry"],
                ),
            ],
        }],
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

/// The inspector: section, period, event and the diagram.
pub fn inspector_schema() -> InspectorSchema {
    InspectorSchema {
        sections: vec![
            section(
                "Section",
                Some("section"),
                vec![field("label", "Name", FieldType::Text, None)],
            ),
            section(
                "Time period",
                Some("period"),
                vec![
                    field(
                        "label",
                        "Time period",
                        FieldType::Text,
                        Some("Free text, not only numbers. It cannot contain `#` or `:`."),
                    ),
                    field(
                        "events",
                        "Events",
                        FieldType::MultilineText,
                        Some("One event per line. `<br>` forces a line break."),
                    ),
                ],
            ),
            section(
                "Event",
                Some("event"),
                vec![field(
                    "label",
                    "Event",
                    FieldType::Text,
                    Some("It cannot contain a colon followed by a space."),
                )],
            ),
            section(
                "Timeline",
                None,
                vec![
                    field("title", "Title", FieldType::Text, None),
                    field("accTitle", "Accessible title", FieldType::Text, None),
                    field("accDescr", "Accessible description", FieldType::MultilineText, None),
                    field(
                        "direction",
                        "Direction",
                        FieldType::Enum(vec![
                            ("LR".to_owned(), "Left to right".to_owned()),
                            ("TD".to_owned(), "Top to bottom".to_owned()),
                        ]),
                        None,
                    ),
                    field(
                        "disableMulticolor",
                        "Disable multicolor",
                        FieldType::Bool,
                        Some("One colour for every period when there are no sections."),
                    ),
                ],
            ),
        ],
    }
}

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn stroke(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke {
            color: ink(),
            width: 1.5,
            dash,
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

fn vline(x: f64, y0: f64, y1: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(Point::new(x, y0));
    p.line_to(Point::new(x, y1));
    p
}

/// Small stroke-only drawings (56 x 36 px) for the palette.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    match key {
        "section" => {
            scene.push(stroke(Rect::new(4.0, 4.0, 52.0, 14.0).to_path(0.1), None));
            scene.push(bar(Rect::new(4.0, 4.0, 52.0, 14.0)));
            scene.push(stroke(Rect::new(6.0, 20.0, 24.0, 30.0).to_path(0.1), None));
            scene.push(stroke(Rect::new(32.0, 20.0, 50.0, 30.0).to_path(0.1), None));
        }
        "period" => {
            scene.push(stroke(Rect::new(12.0, 4.0, 44.0, 14.0).to_path(0.1), None));
            scene.push(bar(Rect::new(12.0, 4.0, 44.0, 14.0)));
            scene.push(stroke(vline(28.0, 14.0, 32.0), Some((3.0, 2.0))));
        }
        "event" => {
            scene.push(stroke(vline(28.0, 2.0, 8.0), Some((3.0, 2.0))));
            scene.push(stroke(Rect::new(10.0, 8.0, 46.0, 18.0).to_path(0.1), None));
            scene.push(stroke(Rect::new(10.0, 22.0, 46.0, 32.0).to_path(0.1), None));
            scene.push(bar(Rect::new(14.0, 11.0, 38.0, 15.0)));
        }
        _ => return None,
    }
    Some(scene)
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Social media history",
        source: "timeline\n    title History of Social Media\n    section 2000s\n        2002 : LinkedIn\n        2004 : Facebook\n             : Google\n        2005 : YouTube\n    section 2010s\n        2010 : Instagram\n        2011 : Snapchat\n",
    },
    Template {
        name: "Project milestones",
        source: "timeline\n    title Project milestones\n    2024 Q1 : Kick-off\n    2024 Q2 : Prototype : First user test\n    2024 Q3 : Beta release\n    2024 Q4 : General availability\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

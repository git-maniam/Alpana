//! Palette, inspector schema, icons and starter templates for Kanban (spec §12.23, §7.4, §7.5).

use super::syntax::PRIORITIES;
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Rect, Shape};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn item(id: &str, name: &str, hint: &str, kind: &str, props: Vec<(&str, PropValue)>) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: kind_icon(id).to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        },
    }
}

fn kind_icon(id: &str) -> &'static str {
    match id {
        "column:new" => "column",
        "task:meta" => "task-meta",
        _ => "task",
    }
}

/// The palette: Column, Task, Task with metadata.
pub fn palette() -> Palette {
    Palette {
        sections: vec![
            PaletteSection {
                title: "Columns".to_owned(),
                items: vec![PaletteItem {
                    aliases: vec!["lane".to_owned(), "status".to_owned()],
                    ..item(
                        "column:new",
                        "Column",
                        "id[Title]",
                        "column",
                        vec![("label", s("New column"))],
                    )
                }],
            },
            PaletteSection {
                title: "Tasks".to_owned(),
                items: vec![
                    PaletteItem {
                        aliases: vec!["card".to_owned(), "ticket".to_owned()],
                        ..item(
                            "task:plain",
                            "Task",
                            "id[Description]",
                            "task",
                            vec![("label", s("New task"))],
                        )
                    },
                    item(
                        "task:meta",
                        "Task with metadata",
                        "id[Description]@{ ticket: …, assigned: …, priority: … }",
                        "task",
                        vec![
                            ("label", s("New task")),
                            ("ticket", s("TICKET-1")),
                            ("assigned", s("name")),
                            ("priority", s("High")),
                        ],
                    ),
                ],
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

fn section(title: &str, kind: &str, fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: vec![ElementKind::new(kind)],
        fields,
    }
}

/// The inspector: column and task sections.
pub fn inspector_schema() -> InspectorSchema {
    let mut prio = vec![(String::new(), "None".to_owned())];
    prio.extend(PRIORITIES.iter().map(|p| ((*p).to_owned(), (*p).to_owned())));
    InspectorSchema {
        sections: vec![
            section(
                "Column",
                "column",
                vec![
                    field("id", "Id", FieldType::Identifier, None),
                    field("label", "Title", FieldType::Text, None),
                ],
            ),
            section(
                "Task",
                "task",
                vec![
                    field("id", "Id", FieldType::Identifier, None),
                    field("label", "Description", FieldType::Text, None),
                    field("assigned", "Assigned to", FieldType::Text, None),
                    field(
                        "ticket",
                        "Ticket",
                        FieldType::Text,
                        Some("Linked through kanban.ticketBaseUrl; the link is never opened by the editor."),
                    ),
                    field("priority", "Priority", FieldType::Enum(prio), None),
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

/// Small stroke-only drawings (56 x 36 px) for the palette.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    match key {
        "column" => {
            scene.push(stroke(Rect::new(8.0, 3.0, 48.0, 33.0).to_path(0.1), None));
            scene.push(bar(Rect::new(8.0, 3.0, 48.0, 10.0)));
            scene.push(stroke(Rect::new(12.0, 14.0, 44.0, 20.0).to_path(0.1), None));
            scene.push(stroke(Rect::new(12.0, 24.0, 44.0, 30.0).to_path(0.1), Some((3.0, 2.0))));
        }
        "task" | "task-meta" => {
            scene.push(stroke(Rect::new(6.0, 6.0, 50.0, 30.0).to_path(0.1), None));
            scene.push(bar(Rect::new(10.0, 12.0, 38.0, 15.0)));
            if key == "task-meta" {
                scene.push(bar(Rect::new(10.0, 20.0, 22.0, 23.0)));
                scene.push(bar(Rect::new(32.0, 20.0, 46.0, 23.0)));
                scene.push(bar(Rect::new(6.0, 6.0, 9.0, 30.0)));
            }
        }
        _ => return None,
    }
    Some(scene)
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Sprint board",
        source: "kanban\n    todo[Todo]\n        t1[Write the spec]@{ priority: High }\n        t2[Design the schema]\n    doing[In progress]\n        t3[Build the importer]@{ assigned: ana, ticket: PRJ-12, priority: Very High }\n    done[Done]\n        t4[Set up the repository]\n",
    },
    Template {
        name: "Simple board",
        source: "kanban\n    backlog[Backlog]\n        a1[First idea]\n    active[Active]\n    finished[Finished]\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

//! Palette, inspector schema, templates and icons of GitGraph (spec §12.14, §7.4, §7.5).
//!
//! The palette adds commits and branches; Merge and Cherry-pick are connector styles: drag from
//! a commit onto a branch and the chosen connector decides which statement is written.

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_graphlike::palette as gp;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, Shape};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn item(id: &str, name: &str, hint: &str, icon: &str, action: PaletteAction) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: icon.to_owned(),
        action,
    }
}

fn add(kind: &str, props: Vec<(&str, PropValue)>) -> PaletteAction {
    PaletteAction::AddElement {
        kind: ElementKind::new(kind),
        props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
    }
}

fn connector(word: &str) -> PaletteAction {
    PaletteAction::EdgeStyle {
        props: vec![("connector".to_owned(), s(word))],
    }
}

/// The GitGraph palette.
pub fn palette() -> Palette {
    let commits = PaletteSection {
        title: "Commits".to_owned(),
        items: vec![
            item("commit:normal", "Commit", "commit", "commit", add("commit", vec![])),
            item(
                "commit:highlight",
                "Highlight commit",
                "commit type: HIGHLIGHT",
                "highlight",
                add("commit", vec![("type", s("HIGHLIGHT"))]),
            ),
            item(
                "commit:reverse",
                "Reverse commit",
                "commit type: REVERSE",
                "reverse",
                add("commit", vec![("type", s("REVERSE"))]),
            ),
            PaletteItem {
                aliases: vec!["release".to_owned(), "version".to_owned()],
                ..item(
                    "commit:tagged",
                    "Tag",
                    "commit tag: \"v1.0\"",
                    "tag",
                    add("commit", vec![("tag", s("v1.0"))]),
                )
            },
        ],
    };
    let branches = PaletteSection {
        title: "Branches".to_owned(),
        items: vec![item(
            "branch:new",
            "Branch",
            "branch name",
            "branch",
            add("branch", vec![]),
        )],
    };
    let connectors = PaletteSection {
        title: "Connectors".to_owned(),
        items: vec![
            item(
                "connector:merge",
                "Merge",
                "merge branch",
                "merge",
                connector("merge"),
            ),
            item(
                "connector:cherry-pick",
                "Cherry-pick",
                "cherry-pick id: \"…\"",
                "cherry-pick",
                connector("cherry-pick"),
            ),
        ],
    };
    Palette {
        sections: vec![commits, branches, connectors],
    }
}

fn types() -> FieldType {
    gp::choices(&[
        ("NORMAL", "Normal"),
        ("REVERSE", "Reverse"),
        ("HIGHLIGHT", "Highlight"),
    ])
}

fn field(key: &str, label: &str, ty: FieldType, help: Option<&str>) -> Field {
    Field {
        help: help.map(str::to_owned),
        ..gp::field(key, label, ty)
    }
}

/// The GitGraph inspector.
pub fn inspector_schema() -> InspectorSchema {
    let lane = field(
        "lane",
        "Branch",
        FieldType::Text,
        Some("Type another branch's name to move this to it."),
    );
    let commit = gp::section(
        "Commit",
        &["commit"],
        vec![
            field("label", "Id", FieldType::Text, Some("Shown next to the dot; a cherry-pick refers to it.")),
            field("type", "Type", types(), None),
            field("tag", "Tag", FieldType::Text, None),
            field("message", "Message", FieldType::Text, None),
            lane.clone(),
        ],
    );
    let merge = gp::section(
        "Merge",
        &["merge"],
        vec![
            field("branch", "Merged branch", FieldType::Text, None),
            field("label", "Id", FieldType::Text, None),
            field("type", "Type", types(), None),
            field("tag", "Tag", FieldType::Text, None),
            lane.clone(),
        ],
    );
    let pick = gp::section(
        "Cherry-pick",
        &["cherry-pick"],
        vec![
            field("commit", "Commit id", FieldType::Text, None),
            field(
                "parent",
                "Parent id",
                FieldType::Text,
                Some("Needed when the commit is a merge."),
            ),
            field("tag", "Tag", FieldType::Text, None),
            lane,
        ],
    );
    let branch = gp::section(
        "Branch",
        &["branch"],
        vec![
            field("name", "Name", FieldType::Text, None),
            field(
                "order",
                "Order",
                FieldType::Int {
                    min: 0,
                    max: 999_999_999,
                },
                Some("Lanes are sorted by order; branches without one keep their creation order."),
            ),
        ],
    );
    let diagram = InspectorSection {
        title: "GitGraph".to_owned(),
        applies_to: Vec::new(),
        fields: vec![field(
            "direction",
            "Direction",
            gp::choices(&[("LR", "Left to right"), ("TB", "Top to bottom"), ("BT", "Bottom to top")]),
            None,
        )],
    };
    InspectorSchema {
        sections: vec![commit, merge, pick, branch, diagram],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Release flow",
        source: "gitGraph\n    commit id: \"init\"\n    branch develop\n    checkout develop\n    commit id: \"feature-a\"\n    commit id: \"feature-b\" type: HIGHLIGHT\n    checkout main\n    merge develop tag: \"v1.0\"\n    commit\n",
    },
    Template {
        name: "Hotfix and cherry-pick",
        source: "gitGraph\n    commit id: \"A\"\n    commit id: \"B\"\n    branch hotfix\n    checkout hotfix\n    commit id: \"fix\" type: REVERSE\n    checkout main\n    commit id: \"C\"\n    cherry-pick id: \"fix\"\n    branch release\n    commit tag: \"v2.0\"\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn stroke_path(p: BezPath) -> Prim {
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

fn line(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

fn dot(c: Point, r: f64) -> Prim {
    stroke_path(Circle::new(c, r).to_path(0.1))
}

/// The icon for a palette `icon_shape` (56 x 36 px, strokes only).
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    let mid = 18.0;
    match key {
        "commit" | "tag" | "highlight" | "reverse" => {
            scene.push(stroke_path(line(Point::new(2.0, mid), Point::new(54.0, mid))));
            let c = Point::new(28.0, mid);
            match key {
                "highlight" => scene.push(stroke_path(
                    Rect::new(c.x - 8.0, c.y - 8.0, c.x + 8.0, c.y + 8.0).to_path(0.1),
                )),
                "reverse" => {
                    scene.push(dot(c, 8.0));
                    scene.push(stroke_path(line(Point::new(c.x - 4.0, c.y - 4.0), Point::new(c.x + 4.0, c.y + 4.0))));
                    scene.push(stroke_path(line(Point::new(c.x - 4.0, c.y + 4.0), Point::new(c.x + 4.0, c.y - 4.0))));
                }
                "tag" => {
                    scene.push(dot(c, 7.0));
                    scene.push(stroke_path(Rect::new(c.x - 12.0, 2.0, c.x + 12.0, 10.0).to_path(0.1)));
                }
                _ => scene.push(dot(c, 8.0)),
            }
        }
        "branch" => {
            scene.push(stroke_path(line(Point::new(2.0, 28.0), Point::new(54.0, 28.0))));
            scene.push(stroke_path(line(Point::new(14.0, 28.0), Point::new(26.0, 8.0))));
            scene.push(stroke_path(line(Point::new(26.0, 8.0), Point::new(54.0, 8.0))));
            scene.push(dot(Point::new(14.0, 28.0), 4.0));
            scene.push(dot(Point::new(40.0, 8.0), 4.0));
        }
        "merge" | "cherry-pick" => {
            scene.push(stroke_path(line(Point::new(2.0, 28.0), Point::new(54.0, 28.0))));
            scene.push(stroke_path(line(Point::new(2.0, 8.0), Point::new(26.0, 8.0))));
            scene.push(stroke_path(line(Point::new(26.0, 8.0), Point::new(40.0, 28.0))));
            scene.push(dot(Point::new(40.0, 28.0), if key == "merge" { 6.0 } else { 4.0 }));
            if key == "merge" {
                scene.push(dot(Point::new(40.0, 28.0), 3.0));
            } else {
                scene.push(dot(Point::new(12.0, 8.0), 4.0));
            }
        }
        _ => return None,
    }
    Some(scene)
}

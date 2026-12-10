//! Palette, inspector schema and starter templates for flowcharts (spec §12.1, §7.4, §7.5).
//!
//! Everything is generated from the shape catalogue in [`super::shapes`], so a new shape appears
//! in the palette and in the shape picker without further wiring.

use super::shapes::{self, PaletteGroup, ShapeDef};
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

fn shape_item(d: &ShapeDef) -> PaletteItem {
    let syntax_hint = match d.classic {
        Some((o, c)) => format!("{o} {c}"),
        None => format!("@{{ shape: {} }}", d.key),
    };
    let mut props = vec![("label".to_string(), s(d.default_label))];
    if d.key != shapes::DEFAULT_SHAPE {
        props.push(("shape".to_string(), s(d.key)));
    }
    PaletteItem {
        id: format!("shape:{}", d.key),
        name: d.name.to_string(),
        aliases: d.aliases.iter().map(|a| (*a).to_string()).collect(),
        syntax_hint,
        icon_shape: d.key.to_string(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props,
        },
    }
}

fn edge_item(id: &str, name: &str, hint: &str, line: &str, start: &str, end: &str) -> PaletteItem {
    PaletteItem {
        id: format!("edge:{id}"),
        name: name.to_string(),
        aliases: Vec::new(),
        syntax_hint: hint.to_string(),
        icon_shape: format!("edge:{id}"),
        action: PaletteAction::EdgeStyle {
            props: vec![
                ("line".to_string(), s(line)),
                ("start_marker".to_string(), s(start)),
                ("end_marker".to_string(), s(end)),
            ],
        },
    }
}

/// The flowchart palette: Basic, Extended and Special shapes, Containers, Edges.
pub fn palette() -> Palette {
    let section = |title: &str, group: PaletteGroup| PaletteSection {
        title: title.to_string(),
        items: shapes::group_keys(group).map(shape_item).collect(),
    };
    let containers = PaletteSection {
        title: "Containers".to_string(),
        items: vec![PaletteItem {
            id: "subgraph".to_string(),
            name: "Subgraph".to_string(),
            aliases: vec!["group".to_string(), "container".to_string()],
            syntax_hint: "subgraph … end".to_string(),
            icon_shape: "subgraph".to_string(),
            action: PaletteAction::AddElement {
                kind: ElementKind::new("subgraph"),
                props: vec![("title".to_string(), s("Subgraph"))],
            },
        }],
    };
    let edges = PaletteSection {
        title: "Edges".to_string(),
        items: vec![
            edge_item("arrow", "Arrow", "-->", "solid", "none", "arrow"),
            edge_item("open", "Open line", "---", "solid", "none", "none"),
            edge_item("dotted-arrow", "Dotted arrow", "-.->", "dotted", "none", "arrow"),
            edge_item("dotted", "Dotted line", "-.-", "dotted", "none", "none"),
            edge_item("thick-arrow", "Thick arrow", "==>", "thick", "none", "arrow"),
            edge_item("thick", "Thick line", "===", "thick", "none", "none"),
            edge_item("invisible", "Invisible", "~~~", "invisible", "none", "none"),
            edge_item("circle-end", "Circle end", "--o", "solid", "none", "circle"),
            edge_item("cross-end", "Cross end", "--x", "solid", "none", "cross"),
            edge_item("bidirectional", "Bidirectional arrow", "<-->", "solid", "arrow", "arrow"),
            edge_item("bi-circle", "Bidirectional circle", "o--o", "solid", "circle", "circle"),
            edge_item("bi-cross", "Bidirectional cross", "x--x", "solid", "cross", "cross"),
        ],
    };
    Palette {
        sections: vec![
            section("Basic", PaletteGroup::Basic),
            section("Extended", PaletteGroup::Extended),
            section("Special", PaletteGroup::Special),
            containers,
            edges,
        ],
    }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field {
        key: key.to_string(),
        label: label.to_string(),
        ty,
        help: None,
    }
}

fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(items.iter().map(|(v, l)| ((*v).to_string(), (*l).to_string())).collect())
}

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_string(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

/// The flowchart inspector: node, edge, subgraph and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let node = section(
        "Node",
        &["node"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::MultilineText),
            field("markdown", "Markdown label", FieldType::Bool),
            field("shape", "Shape", FieldType::ShapePicker),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let special = section(
        "Icon and image",
        &["node"],
        vec![
            field("icon", "Icon", FieldType::Text),
            field(
                "form",
                "Icon form",
                choices(&[("square", "Square"), ("circle", "Circle"), ("rounded", "Rounded")]),
            ),
            field("img", "Image URL", FieldType::Text),
            field("pos", "Label position", choices(&[("t", "Top"), ("b", "Bottom")])),
            field("h", "Height", FieldType::Int { min: 8, max: 2000 }),
            field("w", "Width", FieldType::Int { min: 8, max: 2000 }),
            field("constraint", "Keep aspect", choices(&[("on", "On"), ("off", "Off")])),
        ],
    );
    let edge = section(
        "Edge",
        &["edge"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::MultilineText),
            field("markdown", "Markdown label", FieldType::Bool),
            field(
                "line",
                "Line",
                choices(&[
                    ("solid", "Solid"),
                    ("dotted", "Dotted"),
                    ("thick", "Thick"),
                    ("invisible", "Invisible"),
                ]),
            ),
            field(
                "start_marker",
                "Start marker",
                choices(&[("none", "None"), ("arrow", "Arrow"), ("circle", "Circle"), ("cross", "Cross")]),
            ),
            field(
                "end_marker",
                "End marker",
                choices(&[("none", "None"), ("arrow", "Arrow"), ("circle", "Circle"), ("cross", "Cross")]),
            ),
            field("min_len", "Length", FieldType::Int { min: 1, max: 5 }),
        ],
    );
    let animation = section(
        "Animation",
        &["edge"],
        vec![
            field("animate", "Animate", FieldType::Bool),
            field("animation", "Speed", choices(&[("fast", "Fast"), ("slow", "Slow")])),
            field(
                "curve",
                "Curve",
                choices(&[
                    ("basis", "Basis"),
                    ("bumpX", "Bump X"),
                    ("bumpY", "Bump Y"),
                    ("cardinal", "Cardinal"),
                    ("catmullRom", "Catmull-Rom"),
                    ("linear", "Linear"),
                    ("monotoneX", "Monotone X"),
                    ("monotoneY", "Monotone Y"),
                    ("natural", "Natural"),
                    ("step", "Step"),
                    ("stepAfter", "Step after"),
                    ("stepBefore", "Step before"),
                ]),
            ),
            field("step", "Flow step", FieldType::Int { min: 1, max: 999 }),
        ],
    );
    let subgraph = section(
        "Subgraph",
        &["subgraph"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("title", "Title", FieldType::Text),
            field("markdown", "Markdown title", FieldType::Bool),
            field(
                "direction",
                "Direction",
                choices(&[
                    ("TB", "Top to bottom"),
                    ("BT", "Bottom to top"),
                    ("LR", "Left to right"),
                    ("RL", "Right to left"),
                ]),
            ),
            field("collapsed", "Collapsed", FieldType::Bool),
        ],
    );
    let diagram = InspectorSection {
        title: "Flowchart".to_string(),
        applies_to: Vec::new(),
        fields: vec![field(
            "direction",
            "Direction",
            choices(&[
                ("TB", "Top to bottom"),
                ("TD", "Top-down"),
                ("BT", "Bottom to top"),
                ("LR", "Left to right"),
                ("RL", "Right to left"),
            ]),
        )],
    };
    InspectorSchema {
        sections: vec![node, special, edge, animation, subgraph, diagram],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Decision",
        source: "flowchart TD\n    start([Start]) --> check{Is it ready?}\n    check -->|Yes| done([Done])\n    check -->|No| work[Keep working]\n    work --> check\n",
    },
    Template {
        name: "Process with phases",
        source: "flowchart LR\n    subgraph plan [Plan]\n        idea[Idea] --> spec[Write spec]\n    end\n    subgraph build [Build]\n        code[Code] --> test[Test]\n    end\n    spec --> code\n    test --> ship([Ship])\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_lists_every_shape_once() {
        let p = palette();
        let n: usize = p.sections.iter().take(3).map(|s| s.items.len()).sum();
        assert_eq!(n, shapes::SHAPES.len());
        assert!(p.sections.iter().any(|s| s.title == "Edges" && s.items.len() == 12));
    }

    #[test]
    fn schema_covers_kinds() {
        let sc = inspector_schema();
        for k in ["node", "edge", "subgraph"] {
            assert!(sc.sections.iter().any(|s| s.applies_to.iter().any(|a| a.0 == k)));
        }
        assert!(sc.sections.iter().any(|s| s.applies_to.is_empty()));
    }
}

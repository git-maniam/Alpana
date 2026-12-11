//! Palette, inspector schema and starter templates for Block diagrams (spec §12.21, §7.4, §7.5).

use super::syntax::ArrowDir;
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_graphlike::{palette as gp, shapes};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn add_item(
    id: &str,
    name: &str,
    hint: &str,
    icon: &str,
    kind: &str,
    props: Vec<(&str, PropValue)>,
) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: icon.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        },
    }
}

/// The shapes a Block can draw: every shape of the catalogue with classic delimiters except the
/// plain rectangle (which is the "Block" item).
pub const SHAPE_KEYS: [&str; 13] = [
    "rounded", "stadium", "fr-rect", "cyl", "circle", "odd", "diam", "hex", "lean-r", "lean-l",
    "trap-b", "trap-t", "dbl-circ",
];

fn arrow_name(d: ArrowDir) -> &'static str {
    match d {
        ArrowDir::Right => "Arrow right",
        ArrowDir::Left => "Arrow left",
        ArrowDir::Up => "Arrow up",
        ArrowDir::Down => "Arrow down",
        ArrowDir::X => "Arrow left and right",
        ArrowDir::Y => "Arrow up and down",
    }
}

/// The Block palette: Blocks, Shapes, Containers, Space, Block arrows, Links.
pub fn palette() -> Palette {
    let blocks = PaletteSection {
        title: "Blocks".to_owned(),
        items: vec![add_item(
            "block:plain",
            "Block",
            "id[\"label\"]",
            "rect",
            "block",
            vec![("label", s("Block"))],
        )],
    };
    let shape_items = SHAPE_KEYS
        .iter()
        .filter_map(|k| shapes::by_key(k))
        .map(gp::shape_item)
        .collect();
    let shapes_section = PaletteSection {
        title: "Shapes".to_owned(),
        items: shape_items,
    };
    let containers = PaletteSection {
        title: "Containers".to_owned(),
        items: vec![PaletteItem {
            aliases: vec!["group".to_owned(), "nested".to_owned()],
            ..add_item(
                "composite",
                "Composite block",
                "block:id … end",
                "composite",
                "composite",
                Vec::new(),
            )
        }],
    };
    let spaces = PaletteSection {
        title: "Space".to_owned(),
        items: vec![
            add_item("space:1", "Space", "space", "space", "space", Vec::new()),
            add_item(
                "space:2",
                "Space, two columns",
                "space:2",
                "space",
                "space",
                vec![("span", PropValue::Int(2))],
            ),
        ],
    };
    let arrows = PaletteSection {
        title: "Block arrows".to_owned(),
        items: ArrowDir::ALL
            .iter()
            .map(|d| {
                add_item(
                    &format!("arrow:{}", d.as_str()),
                    arrow_name(*d),
                    &format!("id<[\" \"]>({})", d.as_str()),
                    &format!("arrow:{}", d.as_str()),
                    "arrow",
                    vec![("direction", s(d.as_str()))],
                )
            })
            .collect(),
    };
    let links = PaletteSection {
        title: "Links".to_owned(),
        items: gp::edge_items(&["arrow", "open", "thick-arrow", "dotted-arrow", "bidirectional"]),
    };
    Palette {
        sections: vec![blocks, shapes_section, containers, spaces, arrows, links],
    }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    gp::field(key, label, ty)
}

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    gp::section(title, kinds, fields)
}

fn shape_choices() -> FieldType {
    let mut items: Vec<(String, String)> = vec![("rect".to_owned(), "Rectangle".to_owned())];
    items.extend(
        SHAPE_KEYS
            .iter()
            .filter_map(|k| shapes::by_key(k))
            .map(|d| (d.key.to_owned(), d.outline.to_owned())),
    );
    FieldType::Enum(items)
}

fn span_field() -> Field {
    field(
        "span",
        "Width in columns",
        FieldType::Int { min: 1, max: 64 },
    )
}

/// The Block inspector: block, arrow, space, composite, link and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let dirs = FieldType::Enum(
        ArrowDir::ALL
            .iter()
            .map(|d| (d.as_str().to_owned(), arrow_name(*d).to_owned()))
            .collect(),
    );
    let block = section(
        "Block",
        &["block"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::Text),
            field("shape", "Shape", shape_choices()),
            span_field(),
        ],
    );
    let arrow = section(
        "Block arrow",
        &["arrow"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::Text),
            field("direction", "Direction", dirs),
            span_field(),
        ],
    );
    let space = section("Space", &["space"], vec![span_field()]);
    let composite = section(
        "Composite block",
        &["composite"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("columns", "Columns (empty: auto)", FieldType::Int { min: 1, max: 64 }),
            span_field(),
        ],
    );
    let link = section(
        "Link",
        &["edge"],
        vec![
            field("label", "Label", FieldType::Text),
            field(
                "line",
                "Line",
                gp::choices(&[("solid", "Solid"), ("dotted", "Dotted"), ("thick", "Thick")]),
            ),
            field(
                "start_marker",
                "Start",
                gp::choices(&[("none", "None"), ("arrow", "Arrow")]),
            ),
            field(
                "end_marker",
                "End",
                gp::choices(&[
                    ("none", "None"),
                    ("arrow", "Arrow"),
                    ("circle", "Circle"),
                    ("cross", "Cross"),
                ]),
            ),
        ],
    );
    let diagram = InspectorSection {
        title: "Block diagram".to_owned(),
        applies_to: Vec::new(),
        fields: vec![field(
            "columns",
            "Columns (empty: auto)",
            FieldType::Int { min: 1, max: 64 },
        )],
    };
    InspectorSchema {
        sections: vec![block, arrow, space, composite, link, diagram],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "System architecture",
        source: "block\n    columns 3\n    Frontend[\"Frontend\"] toBackend<[\" \"]>(right) Backend[\"Backend\"]\n    space:2 toDisk<[\" \"]>(down)\n    Disk[\"Disk\"] fromDb<[\" \"]>(left) Database[(\"Database\")]\n    classDef front fill:#696,stroke:#333\n    classDef back fill:#969,stroke:#333\n    class Frontend front\n    class Backend,Database back\n",
    },
    Template {
        name: "Layers",
        source: "block\n    columns 1\n    Client((\"Client\"))\n    block:server\n        columns 2\n        Api[\"API\"] Cache[(\"Cache\")]\n    end\n    Db[(\"Database\")]\n    Client --> Api\n    Api --> Db\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

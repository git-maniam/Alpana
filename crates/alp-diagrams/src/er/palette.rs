//! Palette, inspector schema and starter templates for ER diagrams (spec §12.7, §7.4, §7.5).

use super::model::card_choices;
use super::syntax::Card;
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

fn add_item(id: &str, name: &str, hint: &str, icon: &str, kind: &str, props: Vec<(String, PropValue)>) -> PaletteItem {
    PaletteItem {
        id: id.to_string(),
        name: name.to_string(),
        aliases: Vec::new(),
        syntax_hint: hint.to_string(),
        icon_shape: icon.to_string(),
        action: PaletteAction::AddElement { kind: ElementKind::new(kind), props },
    }
}

/// The relationship kinds of the palette: name, id part, left and right cardinality.
const RELATIONS: [(&str, &str, Card, Card); 6] = [
    ("One to one", "one-to-one", Card::ExactlyOne, Card::ExactlyOne),
    ("One to many", "one-to-many", Card::ExactlyOne, Card::OneOrMore),
    ("One to zero or many", "one-to-zero-many", Card::ExactlyOne, Card::ZeroOrMore),
    ("Zero or one to many", "zero-one-to-many", Card::ZeroOrOne, Card::ZeroOrMore),
    ("One to zero or one", "one-to-zero-one", Card::ExactlyOne, Card::ZeroOrOne),
    ("Many to many", "many-to-many", Card::ZeroOrMore, Card::ZeroOrMore),
];

fn relation_item(name: &str, id: &str, left: Card, right: Card, identifying: bool) -> PaletteItem {
    let op = super::syntax::Op::new(left, right, identifying);
    let (title, id) = if identifying {
        (format!("{name} (identifying)"), format!("rel:{id}"))
    } else {
        (format!("{name} (non-identifying)"), format!("rel:{id}-non"))
    };
    PaletteItem {
        id,
        name: title,
        aliases: Vec::new(),
        syntax_hint: op.text(),
        icon_shape: format!("rel:{}:{}:{}", left.key(), right.key(), u8::from(identifying)),
        action: PaletteAction::EdgeStyle {
            props: vec![
                ("left_card".to_string(), s(left.key())),
                ("right_card".to_string(), s(right.key())),
                ("identifying".to_string(), PropValue::Bool(identifying)),
            ],
        },
    }
}

/// The ER palette: Entities, Containers, Relationships.
pub fn palette() -> Palette {
    let entities = PaletteSection {
        title: "Entities".to_string(),
        items: vec![
            add_item("entity:plain", "Entity", "NAME", "entity", "entity", Vec::new()),
            add_item(
                "entity:attributes",
                "Entity with attributes",
                "NAME { type name PK }",
                "entity-attrs",
                "entity",
                vec![("attributes".to_string(), s("int id PK"))],
            ),
            add_item(
                "entity:alias",
                "Entity with alias",
                "NAME[\"Alias\"]",
                "entity-alias",
                "entity",
                vec![("alias".to_string(), s("Entity"))],
            ),
        ],
    };
    let containers = PaletteSection {
        title: "Containers".to_string(),
        items: vec![PaletteItem {
            aliases: vec!["group".to_string(), "container".to_string()],
            ..add_item(
                "subgraph",
                "Subgraph",
                "subgraph … end",
                "subgraph",
                "subgraph",
                vec![("title".to_string(), s("Group"))],
            )
        }],
    };
    let relationships = PaletteSection {
        title: "Relationships".to_string(),
        items: RELATIONS
            .iter()
            .flat_map(|(n, id, l, r)| [relation_item(n, id, *l, *r, true), relation_item(n, id, *l, *r, false)])
            .collect(),
    };
    Palette { sections: vec![entities, containers, relationships] }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field { key: key.to_string(), label: label.to_string(), ty, help: None }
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

fn directions() -> FieldType {
    choices(&[
        ("TB", "Top to bottom"),
        ("BT", "Bottom to top"),
        ("LR", "Left to right"),
        ("RL", "Right to left"),
    ])
}

/// The ER inspector: entity, relationship, subgraph and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let entity = section(
        "Entity",
        &["entity"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("alias", "Alias", FieldType::Text),
            field("attributes", "Attributes (type name KEYS \"comment\")", FieldType::MultilineText),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let card = || FieldType::Enum(card_choices());
    let relationship = section(
        "Relationship",
        &["relationship"],
        vec![
            field("label", "Label", FieldType::Text),
            field("left_card", "Left cardinality", card()),
            field("right_card", "Right cardinality", card()),
            field("identifying", "Identifying (solid line)", FieldType::Bool),
        ],
    );
    let subgraph = section(
        "Subgraph",
        &["subgraph"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("title", "Title", FieldType::Text),
            field("direction", "Direction", directions()),
        ],
    );
    let diagram = InspectorSection {
        title: "Entity Relationship".to_string(),
        applies_to: Vec::new(),
        fields: vec![field("direction", "Direction", directions())],
    };
    InspectorSchema { sections: vec![entity, relationship, subgraph, diagram] }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Customers and orders",
        source: "erDiagram\n    CUSTOMER {\n        string name\n        string email PK\n    }\n    ORDER {\n        int number PK\n        date placed\n    }\n    CUSTOMER ||--o{ ORDER : places\n    ORDER ||--|{ LINE_ITEM : contains\n    PRODUCT ||--o{ LINE_ITEM : \"is in\"\n",
    },
    Template {
        name: "Library",
        source: "erDiagram\n    subgraph catalogue [Catalogue]\n        BOOK\n        AUTHOR\n    end\n    AUTHOR }o--o{ BOOK : writes\n    MEMBER ||--o{ LOAN : borrows\n    BOOK ||--o{ LOAN : \"lent as\"\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

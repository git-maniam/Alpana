//! Palette, inspector schema and starter templates for state diagrams (spec §12.6, §7.4, §7.5).

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

fn item(id: &str, name: &str, aliases: &[&str], hint: &str, kind: &str, props: Vec<(String, PropValue)>) -> PaletteItem {
    PaletteItem {
        id: id.to_string(),
        name: name.to_string(),
        aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
        syntax_hint: hint.to_string(),
        icon_shape: id.to_string(),
        action: PaletteAction::AddElement { kind: ElementKind::new(kind), props },
    }
}

fn prop(k: &str, v: &str) -> (String, PropValue) {
    (k.to_string(), s(v))
}

/// The state palette: States, Notes and containers, Edges.
pub fn palette() -> Palette {
    let states = PaletteSection {
        title: "States".to_string(),
        items: vec![
            item("state:state", "State", &["node"], "Id : text", "state", vec![prop("label", "State")]),
            item("state:start", "Start", &["initial"], "[*] --> Id", "start", Vec::new()),
            item("state:end", "End", &["final"], "Id --> [*]", "end", Vec::new()),
            item("state:choice", "Choice", &["decision"], "state Id <<choice>>", "state", vec![prop("kind", "choice")]),
            item("state:fork", "Fork", &["split"], "state Id <<fork>>", "state", vec![prop("kind", "fork")]),
            item("state:join", "Join", &["merge"], "state Id <<join>>", "state", vec![prop("kind", "join")]),
        ],
    };
    let containers = PaletteSection {
        title: "Containers and notes".to_string(),
        items: vec![
            item("state:composite", "Composite state", &["group", "container", "nested"], "state Id { … }", "composite", vec![prop("label", "Composite")]),
            item("region:divider", "Concurrent region", &["parallel", "divider"], "--", "region", Vec::new()),
            item("note:note", "Note", &["comment", "annotation"], "note right of Id : text", "note", vec![prop("label", "Note")]),
        ],
    };
    let edges = PaletteSection {
        title: "Edges".to_string(),
        items: vec![PaletteItem {
            id: "edge:transition".to_string(),
            name: "Transition".to_string(),
            aliases: vec!["arrow".to_string(), "edge".to_string()],
            syntax_hint: "A --> B : event".to_string(),
            icon_shape: "edge:transition".to_string(),
            action: PaletteAction::EdgeStyle { props: Vec::new() },
        }],
    };
    Palette { sections: vec![states, containers, edges] }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field { key: key.to_string(), label: label.to_string(), ty, help: None }
}

fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(items.iter().map(|(v, l)| ((*v).to_string(), (*l).to_string())).collect())
}

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection { title: title.to_string(), applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(), fields }
}

fn directions() -> FieldType {
    choices(&[("TB", "Top to bottom"), ("BT", "Bottom to top"), ("LR", "Left to right"), ("RL", "Right to left")])
}

/// The state inspector: state, composite, note, transition and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let state = section(
        "State",
        &["state"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Description", FieldType::MultilineText),
            field("kind", "Kind", choices(&[("normal", "Normal"), ("choice", "Choice"), ("fork", "Fork"), ("join", "Join")])),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let composite = section(
        "Composite state",
        &["composite"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Title", FieldType::MultilineText),
            field("direction", "Direction", directions()),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let note = section(
        "Note",
        &["note"],
        vec![field("label", "Text", FieldType::MultilineText), field("side", "Side", choices(&[("left", "Left"), ("right", "Right")]))],
    );
    let transition = section("Transition", &["transition"], vec![field("label", "Label", FieldType::Text)]);
    let diagram = InspectorSection {
        title: "State diagram".to_string(),
        applies_to: Vec::new(),
        fields: vec![field("direction", "Direction", directions())],
    };
    InspectorSchema { sections: vec![state, composite, note, transition, diagram] }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Lifecycle",
        source: "stateDiagram-v2\n    [*] --> Idle\n    Idle --> Active : start\n    Active --> Idle : stop\n    Active --> [*]\n",
    },
    Template {
        name: "Composite and concurrent regions",
        source: "stateDiagram-v2\n    [*] --> Active\n    state Active {\n        [*] --> Numbers\n        Numbers --> Numbers : tick\n        --\n        [*] --> Caps\n        Caps --> Caps : toggle\n    }\n    Active --> [*]\n",
    },
    Template {
        name: "Choice and fork",
        source: "stateDiagram-v2\n    state check <<choice>>\n    state split <<fork>>\n    state merge <<join>>\n    [*] --> check\n    check --> split : yes\n    check --> Failed : no\n    split --> A\n    split --> B\n    A --> merge\n    B --> merge\n    merge --> [*]\n    note right of Failed : Needs a retry\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

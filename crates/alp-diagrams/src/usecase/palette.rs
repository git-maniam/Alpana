//! Palette, inspector schema and starter templates of the Use Case kind (spec §12.13).

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

fn add(id: &str, name: &str, aliases: &[&str], hint: &str, kind: &str, props: Vec<(&str, PropValue)>) -> PaletteItem {
    PaletteItem {
        id: id.to_string(),
        name: name.to_string(),
        aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
        syntax_hint: hint.to_string(),
        icon_shape: id.to_string(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        },
    }
}

fn rel(id: &str, name: &str, hint: &str, kind: &str, arrow: Option<&str>) -> PaletteItem {
    let mut props = vec![("kind".to_string(), s(kind))];
    if let Some(a) = arrow {
        props.push(("arrow".to_string(), s(a)));
    }
    PaletteItem {
        id: id.to_string(),
        name: name.to_string(),
        aliases: Vec::new(),
        syntax_hint: hint.to_string(),
        icon_shape: id.to_string(),
        action: PaletteAction::EdgeStyle { props },
    }
}

/// The palette: Actors, Use cases, Containers and notes, Relationships.
pub fn palette() -> Palette {
    let actor = |id: &str, name: &str, hint: &str, variant: &str, business: bool| {
        let mut props = vec![("label", s("Actor")), ("variant", s(variant))];
        if business {
            props.push(("business", PropValue::Bool(true)));
        }
        add(id, name, &["person", "user"], hint, "actor", props)
    };
    let actors = PaletteSection {
        title: "Actors".to_string(),
        items: vec![
            actor("actor:normal", "Actor", "actor A", "normal", false),
            actor("actor:hollow", "Hollow actor", "actor A@{ type: hollow }", "hollow", false),
            actor("actor:awesome", "Awesome actor", "actor A@{ type: awesome }", "awesome", false),
            actor("actor:icon", "Icon actor", "actor A@{ icon: \"fa:user\" }", "icon", false),
            actor("actor:business", "Business actor", "actor A@{ business: true }", "normal", true),
        ],
    };
    let case = |id: &str, name: &str, hint: &str, shape: &str, business: bool| {
        let mut props = vec![("label", s("Use case")), ("shape", s(shape))];
        if business {
            props.push(("business", PropValue::Bool(true)));
        }
        add(id, name, &["case", "ellipse"], hint, "usecase", props)
    };
    let cases = PaletteSection {
        title: "Use cases".to_string(),
        items: vec![
            case("usecase:ellipse", "Use case", "UC(\"label\")", "ellipse", false),
            case("usecase:rect", "Rectangular use case", "UC[\"label\"]", "rect", false),
            case("usecase:business", "Business use case", "UC@{ business: true }", "ellipse", true),
        ],
    };
    let containers = PaletteSection {
        title: "Containers and notes".to_string(),
        items: vec![
            add(
                "boundary:rect",
                "System boundary",
                &["system", "group"],
                "systemBoundary … end",
                "boundary",
                vec![("label", s("System"))],
            ),
            add(
                "boundary:package",
                "Package boundary",
                &["system", "group"],
                "systemBoundary @{ type: package }",
                "boundary",
                vec![("label", s("System")), ("type", s("package"))],
            ),
            add("note:note", "Note", &["comment"], "note for A \"text\"", "note", vec![("label", s("Note"))]),
            add("json:table", "JSON table", &["properties", "data"], "json T@{ … }", "json", Vec::new()),
        ],
    };
    let relations = PaletteSection {
        title: "Relationships".to_string(),
        items: vec![
            rel("rel:association", "Association", "-->", "association", Some("forward")),
            rel("rel:line", "Plain association", "--", "association", Some("line")),
            rel("rel:circle", "Circle end", "--o", "association", Some("circle")),
            rel("rel:cross", "Cross end", "--x", "association", Some("cross")),
            rel("rel:include", "Include", "..> : include", "include", None),
            rel("rel:extend", "Extend", "..> : extend", "extend", None),
            rel("rel:generalization", "Generalization", "--|>", "generalization", None),
        ],
    };
    Palette {
        sections: vec![actors, cases, containers, relations],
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

/// The inspector: actor, use case, boundary, note, JSON table, relationship and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let actor = section(
        "Actor",
        &["actor"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::MultilineText),
            field("markdown", "Markdown label", FieldType::Bool),
            field(
                "variant",
                "Look",
                choices(&[
                    ("normal", "Normal"),
                    ("hollow", "Hollow"),
                    ("awesome", "Awesome"),
                    ("icon", "Icon"),
                ]),
            ),
            field("icon", "Icon name", FieldType::Text),
            field("business", "Business actor", FieldType::Bool),
            field("stereotype", "Stereotype", FieldType::Text),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let case = section(
        "Use case",
        &["usecase"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::MultilineText),
            field("markdown", "Markdown label", FieldType::Bool),
            field("shape", "Shape", choices(&[("ellipse", "Ellipse"), ("rect", "Rectangle")])),
            field("business", "Business use case", FieldType::Bool),
            field("stereotype", "Stereotype", FieldType::Text),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let boundary = section(
        "System boundary",
        &["boundary"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("title", "Title", FieldType::Text),
            field("markdown", "Markdown title", FieldType::Bool),
            field("type", "Look", choices(&[("rect", "Rectangle"), ("package", "Package")])),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let note = section(
        "Note",
        &["note"],
        vec![
            field("label", "Text", FieldType::MultilineText),
            field("markdown", "Markdown text", FieldType::Bool),
            field("target", "Attached to", FieldType::Identifier),
        ],
    );
    let json = section(
        "JSON table",
        &["json"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("json", "JSON", FieldType::MultilineText),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let relation = section(
        "Relationship",
        &["relation"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field(
                "kind",
                "Kind",
                choices(&[
                    ("association", "Association"),
                    ("include", "Include"),
                    ("extend", "Extend"),
                    ("generalization", "Generalization"),
                ]),
            ),
            field(
                "arrow",
                "Markers",
                choices(&[
                    ("forward", "Arrow to target"),
                    ("back", "Arrow to source"),
                    ("line", "None"),
                    ("circle", "Circle at target"),
                    ("cross", "Cross at target"),
                    ("circle_start", "Circle at source"),
                    ("cross_start", "Cross at source"),
                ]),
            ),
            field("label", "Label", FieldType::Text),
            field("markdown", "Markdown label", FieldType::Bool),
            field("min_len", "Length", FieldType::Int { min: 1, max: 20 }),
            field(
                "animation",
                "Animation",
                choices(&[("", "None"), ("on", "On"), ("fast", "Fast"), ("slow", "Slow")]),
            ),
        ],
    );
    let diagram = InspectorSection {
        title: "Use case diagram".to_string(),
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
        sections: vec![actor, case, boundary, note, json, relation, diagram],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Online shop",
        source: "usecase-beta\n    actor Customer\n    actor Clerk\n    systemBoundary Shop[\"Online shop\"]\n        Browse(\"Browse catalog\")\n        Order(\"Place order\")\n        Pay(\"Take payment\")\n    end\n    Customer --> Browse\n    Customer --> Order\n    Order ..> : include Pay\n    Clerk --> Order\n",
    },
    Template {
        name: "Actor with a note",
        source: "usecase-beta\n    actor User\n    Login(\"Log in\")\n    User --> Login\n    note for Login \"Needs an account\"\n",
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
    fn schema_covers_every_element_kind() {
        let sc = inspector_schema();
        for k in ["actor", "usecase", "boundary", "note", "json", "relation"] {
            assert!(sc.sections.iter().any(|s| s.applies_to.iter().any(|a| a.0 == k)), "{k}");
        }
        assert!(sc.sections.iter().any(|s| s.applies_to.is_empty()));
    }

    #[test]
    fn palette_ids_are_unique() {
        let p = palette();
        let mut ids: Vec<_> = p.sections.iter().flat_map(|s| s.items.iter().map(|i| i.id.clone())).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}

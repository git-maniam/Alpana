//! Palette, inspector schema, icons and starter templates for Requirement diagrams (spec §12.12,
//! §7.4, §7.5).

use super::model::rel_choices;
use super::syntax::{REQ_TYPES, RELS, RISKS, VERIFY};
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Vec2};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

/// The palette name and icon key of each requirement block.
const BLOCKS: [(&str, &str); 6] = [
    ("Requirement", "requirement"),
    ("Functional requirement", "functional"),
    ("Interface requirement", "interface"),
    ("Performance requirement", "performance"),
    ("Physical requirement", "physical"),
    ("Design constraint", "constraint"),
];

fn add_item(id: String, name: &str, hint: &str, icon: String, kind: &str, props: Vec<(String, PropValue)>) -> PaletteItem {
    PaletteItem {
        id,
        name: name.to_string(),
        aliases: Vec::new(),
        syntax_hint: hint.to_string(),
        icon_shape: icon,
        action: PaletteAction::AddElement { kind: ElementKind::new(kind), props },
    }
}

/// The Requirement palette: Requirements, Elements, Relations.
pub fn palette() -> Palette {
    let requirements = PaletteSection {
        title: "Requirements".to_string(),
        items: BLOCKS
            .iter()
            .zip(REQ_TYPES)
            .map(|((name, key), kw)| {
                add_item(
                    format!("req:{key}"),
                    name,
                    &format!("{kw} name {{ id: 1 }}"),
                    format!("req:{key}"),
                    "requirement",
                    vec![("type".to_string(), s(kw)), ("text".to_string(), s("Describe the requirement"))],
                )
            })
            .collect(),
    };
    let elements = PaletteSection {
        title: "Elements".to_string(),
        items: vec![add_item(
            "element:plain".to_string(),
            "Element",
            "element name { type: x }",
            "element".to_string(),
            "element",
            vec![("type".to_string(), s("component"))],
        )],
    };
    let relations = PaletteSection {
        title: "Relations".to_string(),
        items: RELS
            .iter()
            .map(|r| PaletteItem {
                id: format!("rel:{r}"),
                name: format!("{}{}", r[..1].to_uppercase(), &r[1..]),
                aliases: Vec::new(),
                syntax_hint: format!("a - {r} -> b"),
                icon_shape: format!("rel:{r}"),
                action: PaletteAction::EdgeStyle { props: vec![("type".to_string(), s(r))] },
            })
            .collect(),
    };
    Palette { sections: vec![requirements, elements, relations] }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field { key: key.to_string(), label: label.to_string(), ty, help: None }
}

fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(items.iter().map(|(v, l)| ((*v).to_string(), (*l).to_string())).collect())
}

fn words(none: bool, list: &[&str]) -> FieldType {
    let mut v: Vec<(String, String)> = Vec::new();
    if none {
        v.push((String::new(), "(none)".to_string()));
    }
    v.extend(list.iter().map(|w| ((*w).to_string(), (*w).to_string())));
    FieldType::Enum(v)
}

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_string(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

/// The inspector: requirement, element, relation and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let requirement = section(
        "Requirement",
        &["requirement"],
        vec![
            field("name", "Name", FieldType::Text),
            field("type", "Type", words(false, &REQ_TYPES)),
            field("id", "Id", FieldType::Text),
            field("text", "Text", FieldType::MultilineText),
            field("risk", "Risk", words(true, &RISKS)),
            field("verifymethod", "Verify method", words(true, &VERIFY)),
        ],
    );
    let element = section(
        "Element",
        &["element"],
        vec![
            field("name", "Name", FieldType::Text),
            field("type", "Type", FieldType::Text),
            field("docref", "Doc ref", FieldType::Text),
        ],
    );
    let relation = section(
        "Relation",
        &["relation"],
        vec![
            field("type", "Type", FieldType::Enum(rel_choices())),
            field("direction", "Written", choices(&[("forward", "a - rel -> b"), ("backward", "b <- rel - a")])),
        ],
    );
    let diagram = InspectorSection {
        title: "Requirement diagram".to_string(),
        applies_to: Vec::new(),
        fields: vec![field(
            "direction",
            "Direction",
            choices(&[("TB", "Top to bottom"), ("BT", "Bottom to top"), ("LR", "Left to right"), ("RL", "Right to left")]),
        )],
    };
    InspectorSchema { sections: vec![requirement, element, relation, diagram] }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Checkout requirements",
        source: "requirementDiagram\n    requirement checkout_req {\n        id: 1\n        text: Orders must be payable online.\n        risk: high\n        verifymethod: test\n    }\n    functionalRequirement payment_req {\n        id: 1.1\n        text: Card payments must be authorised.\n        risk: medium\n        verifymethod: demonstration\n    }\n    element checkout_service {\n        type: service\n    }\n    checkout_req - contains -> payment_req\n    checkout_service - satisfies -> payment_req\n",
    },
    Template {
        name: "Left to right",
        source: "requirementDiagram\n    direction LR\n    designConstraint latency {\n        id: 2\n        text: Pages load in under two seconds.\n        risk: low\n        verifymethod: analysis\n    }\n    element web_app {\n        type: application\n        docref: docs/web_app\n    }\n    web_app - satisfies -> latency\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

// ---- icons ------------------------------------------------------------------------------------

/// The ink of the icons: Mermaid's default line colour (the UI tints icons itself).
fn ink() -> Color {
    theme_for("default", "classic").line
}

fn path(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path { path: p, fill: None, stroke: Some(Stroke { color: ink(), width: 1.5, dash }) }
}

fn line(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

/// The icon for a palette `icon_shape`: `req:<key>`, `element` or `rel:<word>` (56 x 36 px).
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    if let Some(rel) = key.strip_prefix("rel:") {
        let (a, b) = (Point::new(2.0, 18.0), Point::new(54.0, 18.0));
        scene.push(path(line(a, b), Some((5.0, 4.0))));
        let (start, end) = if rel == "contains" { (Marker::CirclePlus, Marker::None) } else { (Marker::None, Marker::Arrow) };
        let paper = theme_for("default", "classic").node_fill;
        for p in edge::marker_prims(end, b, Vec2::new(1.0, 0.0), ink(), paper, 1.5) {
            scene.push(p);
        }
        for p in edge::marker_prims(start, a, Vec2::new(-1.0, 0.0), ink(), paper, 1.5) {
            scene.push(p);
        }
        return Some(scene);
    }
    if key != "element" && !key.starts_with("req:") {
        return None;
    }
    scene.push(path(Rect::new(4.0, 2.0, 52.0, 34.0).to_path(0.1), None));
    scene.push(path(line(Point::new(4.0, 14.0), Point::new(52.0, 14.0)), None));
    scene.push(path(line(Point::new(18.0, 8.0), Point::new(38.0, 8.0)), None));
    for y in [20.0, 26.0] {
        scene.push(path(line(Point::new(9.0, y), Point::new(if y < 24.0 { 40.0 } else { 30.0 }, y)), None));
    }
    Some(scene)
}

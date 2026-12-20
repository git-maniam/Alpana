//! Palette, inspector schema, icons and starter templates of the Class diagram (spec §12.5).

use super::model::{End, Line};
use super::props::KINDS;
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::edge::{marker_prims, Marker};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, Shape};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn item(section: &str, id: &str, name: &str, hint: &str, action: PaletteAction) -> PaletteItem {
    PaletteItem {
        id: format!("{section}:{id}"),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action,
    }
}

fn add(kind: &str, props: Vec<(String, PropValue)>) -> PaletteAction {
    PaletteAction::AddElement { kind: ElementKind::new(kind), props }
}

fn classifier(id: &str, name: &str, annotation: Option<&str>) -> PaletteItem {
    let props = annotation.map(|a| ("annotation".to_owned(), s(a))).into_iter().collect();
    let hint = annotation.map_or("class X".to_owned(), |a| format!("class X {{ <<{a}>> }}"));
    let mut it = item("classifier", id, name, &hint, add("class", props));
    it.aliases = vec!["uml".to_owned()];
    it
}

/// The palette: Classifiers, Containers, Annotations, Relations.
pub fn palette() -> Palette {
    let classifiers = PaletteSection {
        title: "Classifiers".to_owned(),
        items: vec![
            classifier("class", "Class", None),
            classifier("interface", "Interface", Some("Interface")),
            classifier("abstract", "Abstract class", Some("Abstract")),
            classifier("enumeration", "Enumeration", Some("Enumeration")),
            classifier("service", "Service", Some("Service")),
        ],
    };
    let containers = PaletteSection {
        title: "Containers".to_owned(),
        items: vec![item("container", "namespace", "Namespace", "namespace N { ... }", add("namespace", Vec::new()))],
    };
    let annotations = PaletteSection {
        title: "Annotations".to_owned(),
        items: vec![
            item("annotation", "note", "Note", "note \"text\"", add("note", Vec::new())),
            item(
                "annotation",
                "note-for",
                "Note for class",
                "note for X \"text\"",
                add("note", vec![("target".to_owned(), s(""))]),
            ),
        ],
    };
    let hints = [
        ("inheritance", "Inheritance", "<|--"),
        ("composition", "Composition", "*--"),
        ("aggregation", "Aggregation", "o--"),
        ("association", "Association", "-->"),
        ("link", "Link", "--"),
        ("dependency", "Dependency", "..>"),
        ("realization", "Realization", "..|>"),
        ("dashed-link", "Dashed link", ".."),
        ("lollipop", "Lollipop interface", "()--"),
    ];
    let relations = PaletteSection {
        title: "Relations".to_owned(),
        items: hints
            .iter()
            .filter_map(|(id, name, hint)| {
                let (_, line, l, r) = KINDS.iter().find(|k| k.0 == *id)?;
                let props = vec![
                    ("line".to_owned(), s(line.as_str())),
                    ("start_marker".to_owned(), s(l.as_str())),
                    ("end_marker".to_owned(), s(r.as_str())),
                ];
                let mut it = item("relation", id, name, hint, PaletteAction::EdgeStyle { props });
                it.icon_shape = format!("rel:{id}");
                Some(it)
            })
            .collect(),
    };
    Palette { sections: vec![classifiers, containers, annotations, relations] }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field { key: key.to_owned(), label: label.to_owned(), ty, help: None }
}

fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(items.iter().map(|(v, l)| ((*v).to_owned(), (*l).to_owned())).collect())
}

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

/// The inspector: class, relation, note, namespace and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let class = section(
        "Class",
        &["class"],
        vec![
            field("id", "Id", FieldType::Identifier),
            field("label", "Label", FieldType::Text),
            field("generic", "Generic type", FieldType::Text),
            field(
                "annotation",
                "Annotation",
                choices(&[
                    ("", "None"),
                    ("Interface", "Interface"),
                    ("Abstract", "Abstract"),
                    ("Service", "Service"),
                    ("Enumeration", "Enumeration"),
                ]),
            ),
            field("members", "Members", FieldType::Lines { add: "+attribute".to_owned() }),
            field("classes", "Classes", FieldType::Text),
        ],
    );
    let kinds: Vec<(&str, &str)> = vec![
        ("inheritance", "Inheritance"),
        ("composition", "Composition"),
        ("aggregation", "Aggregation"),
        ("association", "Association"),
        ("link", "Link"),
        ("dependency", "Dependency"),
        ("realization", "Realization"),
        ("dashed-link", "Dashed link"),
        ("lollipop", "Lollipop interface"),
    ];
    let relation = section(
        "Relation",
        &["relation"],
        vec![
            field("kind", "Kind", choices(&kinds)),
            field("two_way", "Two-way", FieldType::Bool),
            field("card_from", "Cardinality at the source", FieldType::Text),
            field("card_to", "Cardinality at the target", FieldType::Text),
            field("label", "Label", FieldType::Text),
        ],
    );
    let note = section(
        "Note",
        &["note"],
        vec![field("label", "Text", FieldType::Text), field("target", "For class", FieldType::Identifier)],
    );
    let namespace = section(
        "Namespace",
        &["namespace"],
        vec![field("id", "Id", FieldType::Identifier), field("label", "Label", FieldType::Text)],
    );
    let diagram = InspectorSection {
        title: "Class diagram".to_owned(),
        applies_to: Vec::new(),
        fields: vec![field(
            "direction",
            "Direction",
            choices(&[("TB", "Top to bottom"), ("BT", "Bottom to top"), ("LR", "Left to right"), ("RL", "Right to left")]),
        )],
    };
    InspectorSchema { sections: vec![class, relation, note, namespace, diagram] }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Classes and inheritance",
        source: "classDiagram\n    class Animal {\n        +String name\n        +eat() void\n    }\n    class Dog {\n        +bark() void\n    }\n    class Cat\n    Animal <|-- Dog\n    Animal <|-- Cat\n",
    },
    Template {
        name: "Domain with namespace",
        source: "classDiagram\n    direction LR\n    namespace Shop[\"Shop domain\"] {\n        class Order {\n            +String id\n            +total() Money\n        }\n        class Item\n    }\n    class Payable {\n        <<Interface>>\n        +pay() bool\n    }\n    Order \"1\" *-- \"1..*\" Item : contains\n    Order ..|> Payable\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

fn path(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    let ink = theme_for("default", "classic").line;
    Prim::Path { path: p, fill: None, stroke: Some(Stroke { color: ink, width: 1.5, dash }) }
}

fn hline(y: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(Point::new(0.0, y));
    p.line_to(Point::new(56.0, y));
    p
}

/// The icon for a palette `icon_shape`: `class`, `interface`, `abstract`, `enumeration`,
/// `service`, `namespace`, `note`, `note-for` or `rel:<kind>`.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    let body = Rect::new(0.0, 0.0, 56.0, 36.0);
    match key {
        "class" | "interface" | "abstract" | "enumeration" | "service" => {
            scene.push(path(body.to_path(0.1), None));
            scene.push(path(hline(13.0), None));
            scene.push(path(hline(24.0), None));
            let mut tag = BezPath::new();
            match key {
                "interface" => tag.extend(Circle::new(Point::new(28.0, 6.5), 3.0).to_path(0.1)),
                "abstract" => {
                    tag.move_to(Point::new(24.0, 10.0));
                    tag.line_to(Point::new(28.0, 3.0));
                    tag.line_to(Point::new(32.0, 10.0));
                }
                "enumeration" => {
                    tag.move_to(Point::new(22.0, 4.0));
                    tag.line_to(Point::new(34.0, 4.0));
                    tag.move_to(Point::new(22.0, 9.0));
                    tag.line_to(Point::new(34.0, 9.0));
                }
                "service" => tag.extend(Rect::new(25.0, 3.5, 31.0, 9.5).to_path(0.1)),
                _ => {
                    tag.move_to(Point::new(22.0, 6.5));
                    tag.line_to(Point::new(34.0, 6.5));
                }
            }
            scene.push(path(tag, None));
        }
        "namespace" => {
            scene.push(path(body.to_path(0.1), Some((4.0, 3.0))));
            scene.push(path(Rect::new(0.0, -1.0, 20.0, 8.0).to_path(0.1), None));
        }
        "note" | "note-for" => {
            let mut p = BezPath::new();
            p.move_to(Point::new(0.0, 0.0));
            p.line_to(Point::new(44.0, 0.0));
            p.line_to(Point::new(56.0, 12.0));
            p.line_to(Point::new(56.0, 36.0));
            p.line_to(Point::new(0.0, 36.0));
            p.close_path();
            scene.push(path(p, None));
            let mut fold = BezPath::new();
            fold.move_to(Point::new(44.0, 0.0));
            fold.line_to(Point::new(44.0, 12.0));
            fold.line_to(Point::new(56.0, 12.0));
            scene.push(path(fold, None));
            if key == "note-for" {
                let mut tie = BezPath::new();
                tie.move_to(Point::new(8.0, 36.0));
                tie.line_to(Point::new(8.0, 48.0));
                scene.push(path(tie, Some((3.0, 3.0))));
            }
        }
        _ => relation_icon(&mut scene, key.strip_prefix("rel:")?)?,
    }
    Some(scene)
}

fn relation_icon(scene: &mut Scene, kind: &str) -> Option<()> {
    let (_, line, left, right) = KINDS.iter().find(|k| k.0 == kind)?;
    let (x0, x1, y) = (4.0, 52.0, 18.0);
    let mut l = BezPath::new();
    l.move_to(Point::new(x0, y));
    l.line_to(Point::new(x1, y));
    let dash = (*line == Line::Dashed).then_some((4.0, 3.0));
    let ink = theme_for("default", "classic").line;
    let clear = Color(ink.0, ink.1, ink.2, ink.3 / 255);
    scene.push(path(l, dash));
    for (end, tip, dir) in [(*left, Point::new(x0, y), -1.0), (*right, Point::new(x1, y), 1.0)] {
        let m = match end {
            End::None => continue,
            End::Inherit => Marker::TriangleHollow,
            End::Compose => Marker::DiamondFilled,
            End::Aggregate => Marker::DiamondHollow,
            End::Depend => Marker::OpenArrow,
            End::Lollipop => Marker::Lollipop,
        };
        for p in marker_prims(m, tip, kurbo::Vec2::new(dir, 0.0), ink, clear, 1.5) {
            scene.push(p);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_item_has_an_icon() {
        for it in palette().sections.iter().flat_map(|s| &s.items) {
            assert!(icon_scene(&it.icon_shape).is_some_and(|s| !s.is_empty()), "{}", it.icon_shape);
        }
    }

    #[test]
    fn ids_are_section_item_pairs_and_unique() {
        let ids: Vec<String> = palette().sections.iter().flat_map(|s| &s.items).map(|i| i.id.clone()).collect();
        assert!(ids.iter().all(|i| i.contains(':')));
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
        assert_eq!(ids.len(), 5 + 1 + 2 + 9);
    }
}

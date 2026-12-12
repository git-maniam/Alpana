//! Palette and inspector builders (spec §7.4, §7.5). A kind composes its own palette and
//! inspector schema from these pieces.
//!
//! Everything is generated from the shape catalogue in [`super::shapes`], so a new shape appears
//! in the palette and in the shape picker without further wiring.

use super::shapes::{self, PaletteGroup, ShapeDef};
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSection, PaletteAction, PaletteItem, PaletteSection,
};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

/// The palette entry that adds a node of shape `d`.
pub fn shape_item(d: &ShapeDef) -> PaletteItem {
    let syntax_hint = match d.classic {
        Some((o, c)) => format!("{o} {c}"),
        None => format!("@{{ shape: {} }}", d.key),
    };
    let mut props = vec![("label".to_string(), s(d.default_label))];
    if d.key != shapes::DEFAULT_SHAPE {
        props.push(("shape".to_string(), s(d.key)));
    }
    // An icon or image node is written by its `icon:` / `img:` key; without one the text would
    // read back as an ordinary rectangle. Start with a placeholder the user replaces.
    match d.key {
        "icon" => props.push(("icon".to_string(), s("fa:bell"))),
        "img" => props.push(("img".to_string(), s("https://example.com/image.png"))),
        _ => {}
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

/// The shape sections of the palette, titled `Basic`, `Extended` and `Special`. `filter` lists
/// the groups to include by lowercase name (`"basic"`, `"extended"`, `"special"`); an empty
/// filter includes all three.
pub fn shape_sections(filter: &[&str]) -> Vec<PaletteSection> {
    [
        ("Basic", "basic", PaletteGroup::Basic),
        ("Extended", "extended", PaletteGroup::Extended),
        ("Special", "special", PaletteGroup::Special),
    ]
    .into_iter()
    .filter(|(_, name, _)| filter.is_empty() || filter.contains(name))
    .map(|(title, _, group)| PaletteSection {
        title: title.to_string(),
        items: shapes::group_keys(group).map(shape_item).collect(),
    })
    .collect()
}

/// A palette entry that adds a container element.
pub fn container_item(
    id: &str,
    name: &str,
    aliases: &[&str],
    syntax_hint: &str,
    element_kind: &str,
    props: Vec<(String, PropValue)>,
) -> PaletteItem {
    PaletteItem {
        id: id.to_string(),
        name: name.to_string(),
        aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
        syntax_hint: syntax_hint.to_string(),
        icon_shape: id.to_string(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(element_kind),
            props,
        },
    }
}

/// The edge styles of the palette, by id, in the order of `ids`; an empty `ids` returns all
/// twelve: `arrow`, `open`, `dotted-arrow`, `dotted`, `thick-arrow`, `thick`, `invisible`,
/// `circle-end`, `cross-end`, `bidirectional`, `bi-circle`, `bi-cross`.
pub fn edge_items(ids: &[&str]) -> Vec<PaletteItem> {
    let all = [
        edge_item("arrow", "Arrow", "-->", "solid", "none", "arrow"),
        edge_item("open", "Open line", "---", "solid", "none", "none"),
        edge_item(
            "dotted-arrow",
            "Dotted arrow",
            "-.->",
            "dotted",
            "none",
            "arrow",
        ),
        edge_item("dotted", "Dotted line", "-.-", "dotted", "none", "none"),
        edge_item(
            "thick-arrow",
            "Thick arrow",
            "==>",
            "thick",
            "none",
            "arrow",
        ),
        edge_item("thick", "Thick line", "===", "thick", "none", "none"),
        edge_item("invisible", "Invisible", "~~~", "invisible", "none", "none"),
        edge_item("circle-end", "Circle end", "--o", "solid", "none", "circle"),
        edge_item("cross-end", "Cross end", "--x", "solid", "none", "cross"),
        edge_item(
            "bidirectional",
            "Bidirectional arrow",
            "<-->",
            "solid",
            "arrow",
            "arrow",
        ),
        edge_item(
            "bi-circle",
            "Bidirectional circle",
            "o--o",
            "solid",
            "circle",
            "circle",
        ),
        edge_item(
            "bi-cross",
            "Bidirectional cross",
            "x--x",
            "solid",
            "cross",
            "cross",
        ),
    ];
    if ids.is_empty() {
        return all.into();
    }
    ids.iter()
        .filter_map(|id| all.iter().find(|i| i.id == format!("edge:{id}")).cloned())
        .collect()
}

/// An inspector field.
pub fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field {
        key: key.to_string(),
        label: label.to_string(),
        ty,
        help: None,
    }
}

/// An enum field type from `(value, label)` pairs.
pub fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(
        items
            .iter()
            .map(|(v, l)| ((*v).to_string(), (*l).to_string()))
            .collect(),
    )
}

/// An inspector section for the element kinds `kinds`.
pub fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_string(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

/// The fields of the "Node" inspector section: id, label, markdown, shape picker, classes.
pub fn node_fields() -> Vec<Field> {
    vec![
        field("id", "Id", FieldType::Identifier),
        field("label", "Label", FieldType::MultilineText),
        field("markdown", "Markdown label", FieldType::Bool),
        field("shape", "Shape", FieldType::ShapePicker),
        field("classes", "Classes", FieldType::Text),
    ]
}

/// The fields of the "Icon and image" section of a node.
pub fn icon_fields() -> Vec<Field> {
    vec![
        field("icon", "Icon", FieldType::Text),
        field(
            "form",
            "Icon form",
            choices(&[
                ("square", "Square"),
                ("circle", "Circle"),
                ("rounded", "Rounded"),
            ]),
        ),
        field("img", "Image URL", FieldType::Text),
        field(
            "pos",
            "Label position",
            choices(&[("t", "Top"), ("b", "Bottom")]),
        ),
        field("h", "Height", FieldType::Int { min: 8, max: 2000 }),
        field("w", "Width", FieldType::Int { min: 8, max: 2000 }),
        field(
            "constraint",
            "Keep aspect",
            choices(&[("on", "On"), ("off", "Off")]),
        ),
    ]
}

const END_MARKERS: &[(&str, &str)] = &[
    ("none", "None"),
    ("arrow", "Arrow"),
    ("circle", "Circle"),
    ("cross", "Cross"),
];

/// The fields of the "Edge" inspector section.
pub fn edge_fields() -> Vec<Field> {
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
        field("start_marker", "Start marker", choices(END_MARKERS)),
        field("end_marker", "End marker", choices(END_MARKERS)),
        field("min_len", "Length", FieldType::Int { min: 1, max: 5 }),
    ]
}

/// The fields of the "Animation" section of an edge.
pub fn animation_fields() -> Vec<Field> {
    vec![
        field("animate", "Animate", FieldType::Bool),
        field(
            "animation",
            "Speed",
            choices(&[("fast", "Fast"), ("slow", "Slow")]),
        ),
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
    ]
}

/// The fields of a container section (subgraph, lane, flow): id, title, markdown, direction,
/// collapsed.
pub fn container_fields() -> Vec<Field> {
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
    ]
}

/// The diagram-level "Direction" field.
pub fn direction_field() -> Field {
    field(
        "direction",
        "Direction",
        choices(&[
            ("TB", "Top to bottom"),
            ("TD", "Top-down"),
            ("BT", "Bottom to top"),
            ("LR", "Left to right"),
            ("RL", "Right to left"),
        ]),
    )
}

/// The section a diagram-level field list goes into (applies to no element).
pub fn diagram_section(title: &str, fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_string(),
        applies_to: Vec::new(),
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_sections_list_every_shape_once() {
        let n: usize = shape_sections(&[]).iter().map(|s| s.items.len()).sum();
        assert_eq!(n, shapes::SHAPES.len());
        assert_eq!(shape_sections(&["basic"]).len(), 1);
        assert_eq!(shape_sections(&["basic"])[0].title, "Basic");
    }

    #[test]
    fn edge_items_select_by_id() {
        assert_eq!(edge_items(&[]).len(), 12);
        let two = edge_items(&["dotted", "arrow", "nope"]);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].id, "edge:dotted");
    }

    #[test]
    fn field_builders_have_the_core_keys() {
        let keys = |f: Vec<Field>| f.into_iter().map(|f| f.key).collect::<Vec<_>>();
        assert!(keys(node_fields()).contains(&"shape".to_string()));
        assert!(keys(edge_fields()).contains(&"line".to_string()));
        assert!(keys(container_fields()).contains(&"collapsed".to_string()));
        assert!(keys(animation_fields()).contains(&"curve".to_string()));
        assert!(keys(icon_fields()).contains(&"icon".to_string()));
    }
}

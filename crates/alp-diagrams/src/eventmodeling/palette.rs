//! Palette, inspector schema, icons and starter templates for Event Modeling (spec §12.26, §7.4,
//! §7.5).

use super::syntax::{FrameType, DATA_TYPES};
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::edge::{self, Marker};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, RoundedRect, Shape, Vec2};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn add_item(
    id: &str,
    name: &str,
    aliases: &[&str],
    hint: &str,
    kind: &str,
    props: Vec<(&str, PropValue)>,
) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        },
    }
}

/// The Event Modeling palette: Frames, Flow, Data.
pub fn palette() -> Palette {
    let aliases: [&[&str]; 5] = [
        &["screen", "view"],
        &["automation", "policy"],
        &["action", "intent"],
        &["view", "projection", "query"],
        &["fact", "domain event"],
    ];
    let frames = PaletteSection {
        title: "Frames".to_owned(),
        items: FrameType::ALL
            .iter()
            .zip(aliases)
            .map(|(t, a)| {
                add_item(
                    &format!("frame:{}", t.compact()),
                    t.name(),
                    a,
                    &format!("tf nn {} Name", t.compact()),
                    "frame",
                    vec![("type", s(t.compact()))],
                )
            })
            .collect(),
    };
    let flow = PaletteSection {
        title: "Flow".to_owned(),
        items: vec![
            add_item(
                "frame:reset",
                "Reset frame",
                &["rf", "external"],
                "rf nn evt Name",
                "frame",
                vec![("type", s("evt")), ("reset", PropValue::Bool(true))],
            ),
            PaletteItem {
                id: "rel:relation".to_owned(),
                name: "Relation".to_owned(),
                aliases: vec!["->>".to_owned(), "source".to_owned()],
                syntax_hint: "tf nn cmd Name ->> nn".to_owned(),
                icon_shape: "rel:relation".to_owned(),
                action: PaletteAction::EdgeStyle { props: Vec::new() },
            },
        ],
    };
    let data = PaletteSection {
        title: "Data".to_owned(),
        items: vec![add_item(
            "data:block",
            "Data block",
            &["json", "payload"],
            "data Name { … }",
            "data",
            Vec::new(),
        )],
    };
    Palette {
        sections: vec![frames, flow, data],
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

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

fn data_types(none: bool) -> FieldType {
    let mut v: Vec<(String, String)> = Vec::new();
    if none {
        v.push((String::new(), "(none)".to_owned()));
    }
    v.extend(DATA_TYPES.iter().map(|t| ((*t).to_owned(), (*t).to_owned())));
    FieldType::Enum(v)
}

/// The inspector: frame, data block and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let types = FieldType::Enum(
        FrameType::ALL
            .iter()
            .map(|t| (t.compact().to_owned(), t.name().to_owned()))
            .collect(),
    );
    let frame = section(
        "Frame",
        &["frame"],
        vec![
            field(
                "number",
                "Number",
                FieldType::Text,
                Some("One to three digits, unique. Order on the timeline is the order of the lines."),
            ),
            field("type", "Type", types, None),
            field("namespace", "Namespace", FieldType::Text, Some("Puts the frame in a lane of its own.")),
            field("entity", "Entity", FieldType::Text, None),
            field("reset", "Reset frame", FieldType::Bool, Some("Stops the relation inferred from the previous frame.")),
            field("data", "Inline data", FieldType::Text, Some("`{ description: string }`, \"text\" or 'text', on one line.")),
            field("data_type", "Data type", data_types(true), None),
            field("data_ref", "Data block", FieldType::Text, Some("The name of a data block, shown as `[[name]]`.")),
        ],
    );
    let data = section(
        "Data block",
        &["data"],
        vec![
            field("name", "Name", FieldType::Text, None),
            field("data_type", "Data type", data_types(true), None),
            field(
                "body",
                "Data",
                FieldType::MultilineText,
                Some("A line must not start with `}`: it would end the block."),
            ),
        ],
    );
    let diagram = InspectorSection {
        title: "Event model".to_owned(),
        applies_to: Vec::new(),
        fields: vec![field(
            "notation",
            "Notation for new frames",
            FieldType::Enum(vec![
                ("compact".to_owned(), "Compact (tf, cmd, evt)".to_owned()),
                ("relaxed".to_owned(), "Relaxed (timeframe, command, event)".to_owned()),
            ]),
            Some("Changing it rewrites every frame."),
        )],
    };
    InspectorSchema {
        sections: vec![frame, data, diagram],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Shopping cart",
        source: "eventmodeling\n    tf 01 ui CartUI\n    tf 02 cmd AddItem [[AddItem01]]\n    tf 03 evt ItemAdded { description: string }\n    tf 04 rmo CartItems\n    tf 05 ui CartView\n    rf 06 evt External.InventoryChanged\n    tf 07 pcr InventoryProcessor\n    tf 08 cmd ChangeInventory\n    tf 09 evt Cart.InventoryChanged\n    data AddItem01 {\n  description: 'john'\n  price: 20.4\n}\n",
    },
    Template {
        name: "Relaxed notation",
        source: "eventmodeling\n    timeframe 01 ui OrderForm\n    timeframe 02 command PlaceOrder\n    timeframe 03 event OrderPlaced\n    timeframe 04 readmodel OrderStatus ->> 03\n    timeframe 05 ui OrderTracker ->> 04\n",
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

fn line(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

fn poly(pts: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        if i == 0 {
            p.move_to(Point::new(*x, *y));
        } else {
            p.line_to(Point::new(*x, *y));
        }
    }
    p
}

fn card(dash: Option<(f64, f64)>) -> Prim {
    path(RoundedRect::from_rect(Rect::new(4.0, 4.0, 52.0, 32.0), 3.0).to_path(0.1), dash)
}

/// The icon for a palette `icon_shape`: `frame:<type>`, `frame:reset`, `rel:relation` or
/// `data:block` (56 x 36 px).
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    match key {
        "frame:ui" => {
            scene.push(card(None));
            scene.push(path(line(Point::new(4.0, 11.0), Point::new(52.0, 11.0)), None));
            scene.push(path(line(Point::new(12.0, 21.0), Point::new(44.0, 21.0)), None));
        }
        "frame:pcr" => {
            scene.push(card(None));
            scene.push(path(poly(&[(16.0, 18.0), (24.0, 12.0), (24.0, 24.0), (16.0, 18.0)]), None));
            scene.push(path(poly(&[(30.0, 12.0), (40.0, 12.0), (40.0, 24.0), (30.0, 24.0), (30.0, 12.0)]), None));
        }
        "frame:cmd" => {
            scene.push(card(None));
            scene.push(path(poly(&[(18.0, 12.0), (28.0, 18.0), (18.0, 24.0)]), None));
            scene.push(path(line(Point::new(32.0, 24.0), Point::new(40.0, 24.0)), None));
        }
        "frame:rmo" => {
            scene.push(card(None));
            for y in [12.0, 18.0, 24.0] {
                scene.push(path(line(Point::new(14.0, y), Point::new(42.0, y)), None));
            }
        }
        "frame:evt" => {
            scene.push(card(None));
            scene.push(path(poly(&[(32.0, 9.0), (22.0, 19.0), (30.0, 19.0), (24.0, 28.0)]), None));
        }
        "frame:reset" => {
            scene.push(card(Some((4.0, 3.0))));
            scene.push(path(line(Point::new(10.0, 8.0), Point::new(10.0, 28.0)), None));
            scene.push(path(poly(&[(20.0, 18.0), (44.0, 18.0)]), None));
        }
        "rel:relation" => {
            let (a, b) = (Point::new(2.0, 18.0), Point::new(54.0, 18.0));
            scene.push(path(line(a, b), Some((5.0, 4.0))));
            let paper = theme_for("default", "classic").node_fill;
            for p in edge::marker_prims(Marker::Arrow, b, Vec2::new(1.0, 0.0), ink(), paper, 1.5) {
                scene.push(p);
            }
        }
        "data:block" => {
            scene.push(card(Some((3.0, 3.0))));
            scene.push(path(poly(&[(22.0, 10.0), (18.0, 12.0), (18.0, 16.0), (15.0, 18.0), (18.0, 20.0), (18.0, 24.0), (22.0, 26.0)]), None));
            scene.push(path(poly(&[(34.0, 10.0), (38.0, 12.0), (38.0, 16.0), (41.0, 18.0), (38.0, 20.0), (38.0, 24.0), (34.0, 26.0)]), None));
        }
        _ => return None,
    }
    Some(scene)
}

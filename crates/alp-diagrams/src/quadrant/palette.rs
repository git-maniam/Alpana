//! Palette, inspector schema, templates and palette icons for Quadrant Chart.

use super::model::nk;
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Rect, Shape};

/// Palette sections and items shown when Quadrant Chart is active.
pub fn palette() -> Palette {
    Palette {
        sections: vec![
            PaletteSection {
                title: "Points".to_owned(),
                items: vec![
                    PaletteItem {
                        id: "point".to_owned(),
                        name: "Dot".to_owned(),
                        aliases: vec!["dot".into(), "circle".into(), "item".into(), "point".into()],
                        syntax_hint: "Item: [0.50, 0.50]".to_owned(),
                        icon_shape: "point".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::POINT),
                            props: vec![],
                        },
                    },
                    PaletteItem {
                        id: "point:large".to_owned(),
                        name: "Large Dot".to_owned(),
                        aliases: vec!["big dot".into(), "large point".into(), "bubble".into()],
                        syntax_hint: "Item: [0.50, 0.50] radius: 12".to_owned(),
                        icon_shape: "point_large".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::POINT),
                            props: vec![("radius".to_owned(), PropValue::Int(12))],
                        },
                    },
                    PaletteItem {
                        id: "point:highlight".to_owned(),
                        name: "Highlighted Dot".to_owned(),
                        aliases: vec!["accent dot".into(), "colored dot".into(), "red dot".into()],
                        syntax_hint: "Item: [0.50, 0.50] radius: 9, color: #c8372d".to_owned(),
                        icon_shape: "point_highlight".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::POINT),
                            props: vec![
                                ("radius".to_owned(), PropValue::Int(9)),
                                ("color".to_owned(), PropValue::Str("#c8372d".to_owned())),
                            ],
                        },
                    },
                ],
            },
            PaletteSection {
                title: "Labels".to_owned(),
                items: vec![
                    PaletteItem {
                        id: "title".to_owned(),
                        name: "Title".to_owned(),
                        aliases: vec!["heading".into(), "chart title".into()],
                        syntax_hint: "title Chart Title".to_owned(),
                        icon_shape: "title".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::TITLE),
                            props: vec![("label".to_owned(), PropValue::Str("Quadrant Chart".to_owned()))],
                        },
                    },
                    PaletteItem {
                        id: "x_axis".to_owned(),
                        name: "X-Axis".to_owned(),
                        aliases: vec!["horizontal axis".into(), "x axis".into()],
                        syntax_hint: "x-axis Low --> High".to_owned(),
                        icon_shape: "x_axis".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::AXIS_LABEL),
                            props: vec![("axis".to_owned(), PropValue::Str("x".to_owned()))],
                        },
                    },
                    PaletteItem {
                        id: "y_axis".to_owned(),
                        name: "Y-Axis".to_owned(),
                        aliases: vec!["vertical axis".into(), "y axis".into()],
                        syntax_hint: "y-axis Low --> High".to_owned(),
                        icon_shape: "y_axis".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::AXIS_LABEL),
                            props: vec![("axis".to_owned(), PropValue::Str("y".to_owned()))],
                        },
                    },
                    PaletteItem {
                        id: "quadrant_label".to_owned(),
                        name: "Quadrant Label".to_owned(),
                        aliases: vec!["quadrant".into(), "section label".into()],
                        syntax_hint: "quadrant-1 Label".to_owned(),
                        icon_shape: "quadrant_label".to_owned(),
                        action: PaletteAction::AddElement {
                            kind: ElementKind::new(nk::QUADRANT_LABEL),
                            props: vec![],
                        },
                    },
                ],
            },
            PaletteSection {
                title: "Layout".to_owned(),
                items: vec![PaletteItem {
                    id: "grid".to_owned(),
                    name: "2×2 Grid".to_owned(),
                    aliases: vec!["square".into(), "quadrant grid".into(), "axes".into()],
                    syntax_hint: "x-axis / y-axis / quadrant-1..4".to_owned(),
                    icon_shape: "grid".to_owned(),
                    action: PaletteAction::AddElement {
                        kind: ElementKind::new("grid"),
                        props: vec![],
                    },
                }],
            },
        ],
    }
}

/// Inspector schema for points, labels, and diagram-wide quadrant properties.
pub fn inspector() -> InspectorSchema {
    InspectorSchema {
        sections: vec![
            InspectorSection {
                title: "Point".to_owned(),
                applies_to: vec![ElementKind::new(nk::POINT)],
                fields: vec![
                    Field {
                        key: "label".to_owned(),
                        label: "Name".to_owned(),
                        ty: FieldType::Text,
                        help: None,
                    },
                    Field {
                        key: "x".to_owned(),
                        label: "X (0–1)".to_owned(),
                        ty: FieldType::Text,
                        help: Some("Horizontal position between 0.0 and 1.0".to_owned()),
                    },
                    Field {
                        key: "y".to_owned(),
                        label: "Y (0–1)".to_owned(),
                        ty: FieldType::Text,
                        help: Some("Vertical position between 0.0 and 1.0".to_owned()),
                    },
                    Field {
                        key: "radius".to_owned(),
                        label: "Radius".to_owned(),
                        ty: FieldType::Int { min: 1, max: 100 },
                        help: None,
                    },
                    Field {
                        key: "color".to_owned(),
                        label: "Color".to_owned(),
                        ty: FieldType::Color,
                        help: None,
                    },
                    Field {
                        key: "stroke_color".to_owned(),
                        label: "Stroke Color".to_owned(),
                        ty: FieldType::Color,
                        help: None,
                    },
                    Field {
                        key: "stroke_width".to_owned(),
                        label: "Stroke Width".to_owned(),
                        ty: FieldType::Text,
                        help: Some("e.g. 2px".to_owned()),
                    },
                    Field {
                        key: "class".to_owned(),
                        label: "Class".to_owned(),
                        ty: FieldType::Identifier,
                        help: None,
                    },
                ],
            },
            InspectorSection {
                title: "Label".to_owned(),
                applies_to: vec![
                    ElementKind::new(nk::TITLE),
                    ElementKind::new(nk::AXIS_LABEL),
                    ElementKind::new(nk::QUADRANT_LABEL),
                ],
                fields: vec![Field {
                    key: "label".to_owned(),
                    label: "Text".to_owned(),
                    ty: FieldType::Text,
                    help: None,
                }],
            },
            InspectorSection {
                title: "Quadrant Chart".to_owned(),
                applies_to: vec![],
                fields: vec![
                    Field {
                        key: "title".to_owned(),
                        label: "Title".to_owned(),
                        ty: FieldType::Text,
                        help: None,
                    },
                    Field {
                        key: "x_axis_left".to_owned(),
                        label: "X Left".to_owned(),
                        ty: FieldType::Text,
                        help: None,
                    },
                    Field {
                        key: "x_axis_right".to_owned(),
                        label: "X Right".to_owned(),
                        ty: FieldType::Text,
                        help: None,
                    },
                    Field {
                        key: "y_axis_bottom".to_owned(),
                        label: "Y Bottom".to_owned(),
                        ty: FieldType::Text,
                        help: None,
                    },
                    Field {
                        key: "y_axis_top".to_owned(),
                        label: "Y Top".to_owned(),
                        ty: FieldType::Text,
                        help: None,
                    },
                    Field {
                        key: "quadrant_1".to_owned(),
                        label: "Quadrant 1".to_owned(),
                        ty: FieldType::Text,
                        help: Some("Top-right quadrant".to_owned()),
                    },
                    Field {
                        key: "quadrant_2".to_owned(),
                        label: "Quadrant 2".to_owned(),
                        ty: FieldType::Text,
                        help: Some("Top-left quadrant".to_owned()),
                    },
                    Field {
                        key: "quadrant_3".to_owned(),
                        label: "Quadrant 3".to_owned(),
                        ty: FieldType::Text,
                        help: Some("Bottom-left quadrant".to_owned()),
                    },
                    Field {
                        key: "quadrant_4".to_owned(),
                        label: "Quadrant 4".to_owned(),
                        ty: FieldType::Text,
                        help: Some("Bottom-right quadrant".to_owned()),
                    },
                ],
            },
        ],
    }
}

/// Starter templates in the New Diagram gallery.
pub fn templates() -> &'static [Template] {
    &[
        Template {
            name: "Starter 2×2 Grid",
            source: "quadrantChart\n    title Priority Matrix\n    x-axis Low Effort --> High Effort\n    y-axis Low Impact --> High Impact\n    quadrant-1 Major Projects\n    quadrant-2 Quick Wins\n    quadrant-3 Fill-ins\n    quadrant-4 Thankless Tasks\n    Item 1: [0.25, 0.78]\n    Item 2: [0.72, 0.65]\n",
        },
        Template {
            name: "Campaign Reach",
            source: "quadrantChart\n    title Reach and engagement of campaigns\n    x-axis Low Reach --> High Reach\n    y-axis Low Engagement --> High Engagement\n    quadrant-1 We should expand\n    quadrant-2 Need to promote\n    quadrant-3 Re-evaluate\n    quadrant-4 May be improved\n    Campaign A: [0.3, 0.6]\n    Campaign B: [0.45, 0.23]\n    Campaign C: [0.57, 0.69]\n    Campaign D: [0.78, 0.34]\n",
        },
        Template {
            name: "Blank Quadrant",
            source: "quadrantChart\n",
        },
    ]
}

/// Palette cell icons (painted in the palette's active glyph color).
pub fn icon(shape: &str) -> Option<Scene> {
    let mut s = Scene::new();
    let ink = Color(60, 56, 52, 255);
    let st = Stroke {
        color: ink,
        width: 1.5,
        dash: None,
    };
    match shape {
        "point" => {
            s.push(Prim::Path {
                path: Circle::new((0.0, 0.0), 4.0).to_path(0.05),
                fill: Some(ink),
                stroke: Some(st),
            });
            s.push(Prim::Path {
                path: Circle::new((0.0, 0.0), 1.5).to_path(0.05),
                fill: Some(ink),
                stroke: Some(st),
            });
        }
        "point_large" => {
            s.push(Prim::Path {
                path: Circle::new((0.0, 0.0), 7.5).to_path(0.05),
                fill: None,
                stroke: Some(st),
            });
        }
        "point_highlight" => {
            s.push(Prim::Path {
                path: Circle::new((0.0, 0.0), 5.0).to_path(0.05),
                fill: Some(ink),
                stroke: Some(st),
            });
            s.push(Prim::Path {
                path: Circle::new((0.0, 0.0), 8.5).to_path(0.05),
                fill: None,
                stroke: Some(Stroke {
                    color: ink,
                    width: 1.0,
                    dash: None,
                }),
            });
        }
        "title" => {
            let mut p = BezPath::new();
            p.move_to((-6.5, -6.5));
            p.line_to((6.5, -6.5));
            p.move_to((0.0, -6.5));
            p.line_to((0.0, 6.5));
            p.move_to((-3.0, 6.5));
            p.line_to((3.0, 6.5));
            s.push(Prim::Path {
                path: p,
                fill: None,
                stroke: Some(st),
            });
        }
        "x_axis" => {
            let mut p = BezPath::new();
            p.move_to((-9.0, 0.0));
            p.line_to((9.0, 0.0));
            p.move_to((5.0, -3.5));
            p.line_to((9.0, 0.0));
            p.line_to((5.0, 3.5));
            s.push(Prim::Path {
                path: p,
                fill: None,
                stroke: Some(st),
            });
        }
        "y_axis" => {
            let mut p = BezPath::new();
            p.move_to((0.0, 9.0));
            p.line_to((0.0, -9.0));
            p.move_to((-3.5, -5.0));
            p.line_to((0.0, -9.0));
            p.line_to((3.5, -5.0));
            s.push(Prim::Path {
                path: p,
                fill: None,
                stroke: Some(st),
            });
        }
        "quadrant_label" => {
            // Rounded label pill with a text line inside.
            let r = Rect::new(-8.5, -5.5, 8.5, 5.5);
            s.push(Prim::Path {
                path: r.to_path(0.05),
                fill: None,
                stroke: Some(st),
            });
            let mut line = BezPath::new();
            line.move_to((-5.0, 0.0));
            line.line_to((5.0, 0.0));
            s.push(Prim::Path {
                path: line,
                fill: None,
                stroke: Some(st),
            });
        }
        "grid" => {
            let r = Rect::new(-8.0, -8.0, 8.0, 8.0);
            s.push(Prim::Path {
                path: r.to_path(0.05),
                fill: None,
                stroke: Some(st),
            });
            let mut cross = BezPath::new();
            cross.move_to((0.0, -8.0));
            cross.line_to((0.0, 8.0));
            cross.move_to((-8.0, 0.0));
            cross.line_to((8.0, 0.0));
            s.push(Prim::Path {
                path: cross,
                fill: None,
                stroke: Some(Stroke {
                    color: ink,
                    width: 1.0,
                    dash: None,
                }),
            });
        }
        _ => return None,
    }
    Some(s)
}

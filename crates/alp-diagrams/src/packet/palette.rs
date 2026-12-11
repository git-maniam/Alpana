//! Palette, inspector schema, icons and starter templates for Packet diagrams (spec §12.22,
//! §7.4, §7.5).

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Rect, Shape};

/// The palette items: id suffix, name, bits.
const ITEMS: [(&str, &str, i64); 5] = [
    ("1", "Field (1 bit)", 1),
    ("8", "Field (8 bits)", 8),
    ("16", "Field (16 bits)", 16),
    ("32", "Field (32 bits)", 32),
    ("custom", "Field (custom)", 4),
];

/// The Packet palette: one section of fields.
pub fn palette() -> Palette {
    let items = ITEMS
        .iter()
        .map(|(id, name, bits)| PaletteItem {
            id: format!("field:{id}"),
            name: (*name).to_owned(),
            aliases: vec!["bits".to_owned(), "header field".to_owned()],
            syntax_hint: if *bits == 1 {
                "0: \"Name\"".to_owned()
            } else {
                format!("0-{}: \"Name\"", bits - 1)
            },
            icon_shape: format!("field:{id}"),
            action: PaletteAction::AddElement {
                kind: ElementKind::new("field"),
                props: vec![
                    ("label".to_owned(), PropValue::Str("Field".to_owned())),
                    ("bits".to_owned(), PropValue::Int(*bits)),
                ],
            },
        })
        .collect();
    Palette {
        sections: vec![PaletteSection {
            title: "Fields".to_owned(),
            items,
        }],
    }
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field {
        key: key.to_owned(),
        label: label.to_owned(),
        ty,
        help: None,
    }
}

fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(
        items
            .iter()
            .map(|(v, l)| ((*v).to_owned(), (*l).to_owned()))
            .collect(),
    )
}

/// The inspector: the field and the diagram's bit grid.
pub fn inspector_schema() -> InspectorSchema {
    let max = 65_536;
    let mut end = field("end", "End bit", FieldType::Int { min: 0, max });
    end.help = Some("The last bit. Later fields move with it.".to_owned());
    let field_section = InspectorSection {
        title: "Field".to_owned(),
        applies_to: vec![ElementKind::new("field")],
        fields: vec![
            field("label", "Name", FieldType::Text),
            field("bits", "Bits", FieldType::Int { min: 1, max }),
            end,
            field(
                "notation",
                "Notation",
                choices(&[("absolute", "Absolute (0-7)"), ("relative", "Relative (+8)")]),
            ),
        ],
    };
    let diagram = InspectorSection {
        title: "Packet diagram".to_owned(),
        applies_to: Vec::new(),
        fields: vec![
            field("bitsPerRow", "Bits per row", FieldType::Int { min: 1, max: 1024 }),
            field("showBits", "Show bit numbers", FieldType::Bool),
            field(
                "bitOrder",
                "Bit order",
                choices(&[("ascending", "Ascending"), ("descending", "Descending")]),
            ),
        ],
    };
    InspectorSchema {
        sections: vec![field_section, diagram],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "UDP header",
        source: "packet\n    title UDP Packet\n    +16: \"Source Port\"\n    +16: \"Destination Port\"\n    +16: \"Length\"\n    +16: \"Checksum\"\n    +32: \"Data (variable length)\"\n",
    },
    Template {
        name: "TCP header",
        source: "packet\n    title TCP Packet\n    0-15: \"Source Port\"\n    16-31: \"Destination Port\"\n    32-63: \"Sequence Number\"\n    64-95: \"Acknowledgment Number\"\n    96-99: \"Data Offset\"\n    100-105: \"Reserved\"\n    106: \"URG\"\n    107: \"ACK\"\n    108: \"PSH\"\n    109: \"RST\"\n    110: \"SYN\"\n    111: \"FIN\"\n    112-127: \"Window\"\n",
    },
    Template {
        name: "Flags byte",
        source: "---\nconfig:\n  packet:\n    bitsPerRow: 8\n---\npacket\n    title Status byte\n    0: \"EN\"\n    1-3: \"MODE\"\n    4-6: \"TYPE\"\n    7: \"P\"\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

/// The icon for a palette `icon_shape` (`field:<n>`, 56 x 36 px): a row track with a box of
/// the field's share of it.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let id = key.strip_prefix("field:")?;
    let bits = ITEMS.iter().find(|(i, _, _)| *i == id)?.2;
    let ink = theme_for("default", "classic").line;
    let stroke = |dash| Stroke {
        color: ink,
        width: 1.5,
        dash,
    };
    let mut scene = Scene::new();
    let track = Rect::new(2.0, 10.0, 54.0, 26.0);
    scene.push(Prim::Path {
        path: track.to_path(0.1),
        fill: None,
        stroke: Some(stroke(Some((3.0, 3.0)))),
    });
    let w = (52.0 * bits as f64 / 32.0).clamp(5.0, 52.0);
    let b = Rect::new(2.0, 10.0, 2.0 + w, 26.0);
    scene.push(Prim::Path {
        path: b.to_path(0.1),
        fill: None,
        stroke: Some(stroke(None)),
    });
    let mut tick = BezPath::new();
    tick.move_to((2.0, 6.0));
    tick.line_to((2.0 + w, 6.0));
    scene.push(Prim::Path {
        path: tick,
        fill: None,
        stroke: Some(stroke(None)),
    });
    Some(scene)
}

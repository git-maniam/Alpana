//! Palette, inspector schema, icons and starter templates for Sequence diagrams (spec §12.4,
//! §7.4, §7.5).

use super::layout::shape_of;
use super::model::Participant;
use super::model_impl::kinds;
use super::scene::marker_of;
use super::syntax::{ARROWS, FRAGMENTS, PTYPES};
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::edge;
use alp_render::lifeline::{fragment_prims, note_prims, participant_prims, Divider};
use alp_render::mermaid_theme::theme_for;
use alp_render::text::ApproxMeasurer;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn add(id: &str, name: &str, hint: &str, kind: &str, props: Vec<(&str, PropValue)>) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        },
    }
}

fn edge_style(id: &str, name: &str, token: &str) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: format!("A{token}B: text"),
        icon_shape: id.to_owned(),
        action: PaletteAction::EdgeStyle {
            props: vec![("arrow".to_owned(), s(token))],
        },
    }
}

/// The participant kinds of the palette: `(item, name, type value)`.
const PARTICIPANTS: [(&str, &str, &str); 8] = [
    ("participant", "Participant", "participant"),
    ("actor", "Actor", "actor"),
    ("boundary", "Boundary", "boundary"),
    ("control", "Control", "control"),
    ("entity", "Entity", "entity"),
    ("database", "Database", "database"),
    ("collections", "Collections", "collections"),
    ("queue", "Queue", "queue"),
];

/// The message arrows of the palette: `(item, name, token)`.
const MESSAGES: [(&str, &str, &str); 11] = [
    ("sync", "Sync", "->>"),
    ("reply", "Reply", "-->>"),
    ("async", "Async", "-)"),
    ("open", "Open line", "->"),
    ("dotted", "Dotted", "-->"),
    ("lost", "Lost (cross)", "-x"),
    ("both", "Bidirectional", "<<->>"),
    ("half-top", "Half arrow (top)", "-|\\"),
    ("half-bottom", "Half arrow (bottom)", "-|/"),
    ("stick-top", "Stick arrow (top)", "-\\\\"),
    ("stick-bottom", "Stick arrow (bottom)", "-//"),
];

/// Fragment items: `(item, name, keyword, default label)`.
const FRAGMENT_ITEMS: [(&str, &str, &str, &str); 7] = [
    ("loop", "Loop", "loop", "Repeat"),
    ("alt", "Alt", "alt", "Condition"),
    ("opt", "Opt", "opt", "Optional"),
    ("par", "Par", "par", "Parallel"),
    ("critical", "Critical", "critical", "Critical"),
    ("break", "Break", "break", "Failure"),
    ("rect", "Highlight", "rect", "rgb(191, 223, 255)"),
];

/// Statement items that are not elements: `(type, name, syntax hint)`.
const STATEMENT_ITEMS: [(&str, &str, &str); 5] = [
    ("autonumber", "Autonumber", "autonumber"),
    ("title", "Title", "title Text"),
    ("link", "Link", "link A: Label @ https://example.com"),
    ("create", "Create participant", "create participant B   (then a message to it)"),
    ("destroy", "Destroy participant", "destroy B   (then a message to it)"),
];

/// The Sequence palette: Participants, Messages, Fragments, Notes.
pub fn palette() -> Palette {
    let participants = PaletteSection {
        title: "Participants".to_owned(),
        items: PARTICIPANTS
            .iter()
            .map(|(id, name, ty)| {
                let hint = if *ty == "actor" || *ty == "participant" {
                    format!("{ty} A")
                } else {
                    format!("participant A@{{ \"type\": \"{ty}\" }}")
                };
                add(&format!("part:{id}"), name, &hint, kinds::PARTICIPANT, vec![("type", s(ty))])
            })
            .collect(),
    };
    let messages = PaletteSection {
        title: "Messages".to_owned(),
        items: MESSAGES
            .iter()
            .map(|(id, name, token)| edge_style(&format!("msg:{id}"), name, token))
            .collect(),
    };
    let mut frags: Vec<PaletteItem> = FRAGMENT_ITEMS
        .iter()
        .map(|(id, name, kw, label)| {
            add(
                &format!("frag:{id}"),
                name,
                &format!("{kw} {label}"),
                kinds::FRAGMENT,
                vec![("type", s(kw)), ("label", s(label))],
            )
        })
        .collect();
    for (id, name, word, owner) in [
        ("else", "Else branch", "else", "alt"),
        ("and", "And branch", "and", "par"),
        ("option", "Option branch", "option", "critical"),
    ] {
        frags.push(add(
            &format!("frag:{id}"),
            name,
            &format!("{word} text   (inside {owner})"),
            kinds::BRANCH,
            vec![("label", s("Other case"))],
        ));
    }
    let fragments = PaletteSection {
        title: "Fragments".to_owned(),
        items: frags,
    };
    let notes = PaletteSection {
        title: "Notes".to_owned(),
        items: [
            ("right", "Note right of", "right of"),
            ("left", "Note left of", "left of"),
            ("over", "Note over", "over"),
        ]
        .iter()
        .map(|(id, name, place)| {
            add(
                &format!("note:{id}"),
                name,
                &format!("Note {place} A: text"),
                kinds::NOTE,
                vec![("placement", s(place)), ("label", s("Note"))],
            )
        })
        .collect(),
    };
    let statements = PaletteSection {
        title: "Statements".to_owned(),
        items: STATEMENT_ITEMS
            .iter()
            .map(|(id, name, hint)| {
                add(
                    &format!("stmt:{id}"),
                    name,
                    hint,
                    kinds::STATEMENT,
                    vec![("type", s(id))],
                )
            })
            .collect(),
    };
    Palette {
        sections: vec![participants, messages, fragments, notes, statements],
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

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

/// The inspector: participant, message, note, fragment, branch and box sections.
pub fn inspector_schema() -> InspectorSchema {
    let mut types = vec![("participant", "Participant"), ("actor", "Actor")];
    types.extend(PTYPES.iter().map(|t| (*t, *t)));
    let arrows: Vec<(String, String)> = ARROWS
        .iter()
        .map(|a| (a.token.to_owned(), a.token.to_owned()))
        .collect();
    let fragment_types: Vec<(&str, &str)> = FRAGMENTS.iter().map(|k| (*k, *k)).collect();
    InspectorSchema {
        sections: vec![
            section(
                "Participant",
                &[kinds::PARTICIPANT],
                vec![
                    field("id", "Id", FieldType::Identifier),
                    field("label", "Name", FieldType::Text),
                    field("type", "Type", choices(&types)),
                ],
            ),
            section(
                "Message",
                &[kinds::MESSAGE],
                vec![
                    field("label", "Text", FieldType::Text),
                    field("arrow", "Arrow", FieldType::Enum(arrows)),
                    field(
                        "activate",
                        "Activation",
                        choices(&[("", "None"), ("+", "Activate receiver (+)"), ("-", "Deactivate sender (-)")]),
                    ),
                    field("from_central", "Central connection at the sender", FieldType::Bool),
                    field("to_central", "Central connection at the receiver", FieldType::Bool),
                    field("from", "From", FieldType::Text),
                    field("to", "To", FieldType::Text),
                ],
            ),
            section(
                "Note",
                &[kinds::NOTE],
                vec![
                    field("label", "Text", FieldType::MultilineText),
                    field(
                        "placement",
                        "Placement",
                        choices(&[("left of", "Left of"), ("right of", "Right of"), ("over", "Over")]),
                    ),
                    field("participant", "Participant", FieldType::Text),
                    field("participant2", "Second participant", FieldType::Text),
                ],
            ),
            section(
                "Fragment",
                &[kinds::FRAGMENT],
                vec![
                    field("label", "Label (colour for rect)", FieldType::Text),
                    field("type", "Type", choices(&fragment_types)),
                ],
            ),
            section("Branch", &[kinds::BRANCH], vec![field("label", "Label", FieldType::Text)]),
            section(
                "Box",
                &[kinds::BOX],
                vec![
                    field("label", "Label", FieldType::Text),
                    field("color", "Colour", FieldType::Text),
                ],
            ),
        ],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Checkout",
        source: "sequenceDiagram\n    actor Customer\n    participant Web as Web app\n    participant API as API gateway\n    participant Bank\n    Customer->>+Web: Place order\n    Web->>API: POST /orders\n    API->>Bank: Authorise payment\n    Bank-->>API: Approved\n    API-->>Web: 201 Created\n    Web-->>-Customer: Order confirmed\n    Note over Customer,Bank: One order, one transaction\n",
    },
    Template {
        name: "Login with alternatives",
        source: "sequenceDiagram\n    autonumber\n    actor U as User\n    participant API@{ \"type\": \"boundary\" } as Public API\n    participant DB@{ \"type\": \"database\" } as User DB\n    U->>+API: POST /login\n    API->>DB: Find user\n    alt credentials ok\n        DB-->>API: User\n        API-->>-U: 200 token\n    else wrong password\n        API--xU: 401\n    end\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

// ---- icons ------------------------------------------------------------------------------------

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn stroke(width: f64, dash: Option<(f64, f64)>) -> Stroke {
    Stroke {
        color: ink(),
        width,
        dash,
    }
}

/// The icon for a palette `icon_shape` (`part:*`, `msg:*`, `frag:*`, `note:*`, `stmt:*`), 56 x 36 px.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let theme = theme_for("default", "classic");
    let mut scene = Scene::new();
    if let Some(kind) = key.strip_prefix("part:") {
        let p = Participant {
            eid: alp_core::ElementId(0),
            id: String::new(),
            alias: None,
            actor: kind == "actor",
            ptype: PTYPES.contains(&kind).then(|| kind.to_owned()),
            created: false,
            box_idx: None,
            mention: 0..0,
        };
        if kind != "participant" && kind != "actor" && !PTYPES.contains(&kind) {
            return None;
        }
        let r = Rect::new(10.0, 2.0, 46.0, 34.0);
        for pr in participant_prims(shape_of(&p), r, "", &theme, 8.0) {
            scene.push(pr);
        }
        return Some(scene);
    }
    if let Some(id) = key.strip_prefix("msg:") {
        let token = MESSAGES.iter().find(|(i, _, _)| *i == id)?.2;
        let arrow = super::syntax::arrow_by_token(token)?;
        let (a, b) = (Point::new(4.0, 18.0), Point::new(52.0, 18.0));
        let paper = theme.background;
        let st = stroke(1.5, arrow.dotted.then_some((4.0, 3.0)));
        for p in edge::edge_prims(&[a, b], st, marker_of(arrow.start), marker_of(arrow.end), 0.0, paper) {
            scene.push(p);
        }
        return Some(scene);
    }
    if let Some(id) = key.strip_prefix("frag:") {
        let kw = FRAGMENT_ITEMS
            .iter()
            .find(|(i, _, _, _)| *i == id)
            .map(|(_, _, kw, _)| *kw)
            .or(match id {
                "else" => Some("else"),
                "and" => Some("and"),
                "option" => Some("option"),
                _ => None,
            })?;
        let r = Rect::new(4.0, 3.0, 52.0, 33.0);
        let is_branch = matches!(id, "else" | "and" | "option");
        let dividers = if is_branch { vec![Divider { y: 18.0, label: String::new() }] } else { Vec::new() };
        for p in fragment_prims(r, if is_branch { "" } else { &kw[..kw.len().min(4)] }, "", &dividers, &theme, 7.0, &ApproxMeasurer) {
            scene.push(p);
        }
        return Some(scene);
    }
    if let Some(id) = key.strip_prefix("stmt:") {
        let mut path = BezPath::new();
        let seg = |path: &mut BezPath, a: (f64, f64), b: (f64, f64)| {
            path.move_to(a);
            path.line_to(b);
        };
        match id {
            // Numbered lines.
            "autonumber" => {
                for y in [10.0, 18.0, 26.0] {
                    seg(&mut path, (10.0, y - 2.0), (10.0, y + 2.0));
                    seg(&mut path, (18.0, y), (46.0, y));
                }
            }
            // A heading over a body.
            "title" => {
                seg(&mut path, (12.0, 11.0), (44.0, 11.0));
                seg(&mut path, (12.0, 12.0), (44.0, 12.0));
                seg(&mut path, (12.0, 21.0), (40.0, 21.0));
                seg(&mut path, (12.0, 27.0), (34.0, 27.0));
            }
            // Two chain links.
            "link" => {
                for x in [14.0, 30.0] {
                    path.move_to((x, 13.0));
                    path.line_to((x + 14.0, 13.0));
                    path.line_to((x + 14.0, 23.0));
                    path.line_to((x, 23.0));
                    path.close_path();
                }
            }
            // A plus.
            "create" => {
                seg(&mut path, (28.0, 8.0), (28.0, 28.0));
                seg(&mut path, (18.0, 18.0), (38.0, 18.0));
            }
            // A cross.
            "destroy" => {
                seg(&mut path, (19.0, 9.0), (37.0, 27.0));
                seg(&mut path, (37.0, 9.0), (19.0, 27.0));
            }
            _ => return None,
        }
        scene.push(Prim::Path { path, fill: None, stroke: Some(stroke(1.5, None)) });
        return Some(scene);
    }
    if key.starts_with("note:") {
        for p in note_prims(Rect::new(8.0, 5.0, 48.0, 31.0), "", &theme, 8.0) {
            scene.push(p);
        }
        let mut lines = BezPath::new();
        for y in [13.0, 19.0, 25.0] {
            lines.move_to((14.0, y));
            lines.line_to((if y > 24.0 { 30.0 } else { 40.0 }, y));
        }
        scene.push(Prim::Path { path: lines, fill: None, stroke: Some(stroke(1.0, None)) });
        return Some(scene);
    }
    None
}

//! Palette, inspector schema, icons and starter templates for ZenUML diagrams (spec §12.18,
//! §7.4, §7.5).

use super::layout::shape_of;
use super::model::Participant;
use super::model_impl::kinds;
use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_render::edge::{self, Marker};
use alp_render::lifeline::{fragment_prims, participant_prims, Divider};
use alp_render::mermaid_theme::theme_for;
use alp_render::text::ApproxMeasurer;
use alp_render::{Color, Scene, Stroke};
use kurbo::{Point, Rect};

/// The note the spec (§12.18) asks the Diagram inspector to show.
pub const NOT_BUNDLED: &str = "ZenUML renders only where the ZenUML plug-in is registered (for example mermaid.live). GitHub and some other hosts may not render it.";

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

fn edge_style(id: &str, name: &str, hint: &str, ty: &str) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action: PaletteAction::EdgeStyle { props: vec![("type".to_owned(), s(ty))] },
    }
}

/// The participant items: `(item, name, annotator)`.
const PARTICIPANTS: [(&str, &str, &str); 7] = [
    ("participant", "Participant", ""),
    ("actor", "Actor", "Actor"),
    ("boundary", "Boundary", "Boundary"),
    ("control", "Control", "Control"),
    ("database", "Database", "Database"),
    ("entity", "Entity", "Entity"),
    ("queue", "Queue", "Queue"),
];

/// The block items: `(item, name, keyword, default condition)`.
const BLOCKS: [(&str, &str, &str, &str); 8] = [
    ("if", "If", "if", "condition"),
    ("while", "While", "while", "condition"),
    ("for", "For", "for", "condition"),
    ("foreach", "For each", "forEach", "item"),
    ("loop", "Loop", "loop", "condition"),
    ("opt", "Opt", "opt", ""),
    ("par", "Par", "par", ""),
    ("try", "Try", "try", ""),
];

/// The branch items: `(item, name, word, owner)`.
const BRANCHES: [(&str, &str, &str, &str); 4] = [
    ("elseif", "Else if", "else if", "if"),
    ("else", "Else", "else", "if"),
    ("catch", "Catch", "catch", "try"),
    ("finally", "Finally", "finally", "try"),
];

/// The ZenUML palette: Participants, Messages, Blocks.
pub fn palette() -> Palette {
    let participants = PaletteSection {
        title: "Participants".to_owned(),
        items: PARTICIPANTS
            .iter()
            .map(|(id, name, annot)| {
                let hint = if annot.is_empty() { "A".to_owned() } else { format!("@{annot} A") };
                add(&format!("part:{id}"), name, &hint, kinds::PARTICIPANT, vec![("type", s(annot))])
            })
            .collect(),
    };
    let mut messages = vec![
        edge_style("msg:sync", "Sync message", "A.method(args)", "sync"),
        edge_style("msg:async", "Async message", "A->B: text", "async"),
        edge_style("msg:create", "Create (new)", "new B(args)", "create"),
    ];
    messages.push(add(
        "stmt:return",
        "Return",
        "return result",
        kinds::MESSAGE,
        vec![("type", s("return")), ("label", s("result"))],
    ));
    let mut blocks: Vec<PaletteItem> = BLOCKS
        .iter()
        .map(|(id, name, kw, cond)| {
            let hint = if cond.is_empty() { format!("{kw} {{ }}") } else { format!("{kw}({cond}) {{ }}") };
            add(&format!("frag:{id}"), name, &hint, kinds::FRAGMENT, vec![("type", s(kw)), ("label", s(cond))])
        })
        .collect();
    for (id, name, word, owner) in BRANCHES {
        let label = if word == "else if" || word == "catch" { "condition" } else { "" };
        blocks.push(add(
            &format!("frag:{id}"),
            name,
            &format!("}} {word} {{ }}   (inside {owner})"),
            kinds::BRANCH,
            vec![("type", s(word)), ("label", s(label))],
        ));
    }
    Palette {
        sections: vec![
            participants,
            PaletteSection { title: "Messages".to_owned(), items: messages },
            PaletteSection { title: "Blocks".to_owned(), items: blocks },
        ],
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

fn section(title: &str, applies: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: applies.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

fn choices(items: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(items.iter().map(|(v, l)| ((*v).to_owned(), (*l).to_owned())).collect())
}

/// The inspector: participant, message, block, branch and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let mut annots = vec![("", "Participant")];
    annots.extend(PARTICIPANTS.iter().filter(|p| !p.2.is_empty()).map(|p| (p.2, p.1)));
    let blocks: Vec<(&str, &str)> = BLOCKS.iter().map(|b| (b.2, b.2)).collect();
    InspectorSchema {
        sections: vec![
            section(
                "Participant",
                &[kinds::PARTICIPANT],
                vec![
                    field("id", "Name", FieldType::Text, None),
                    field("label", "Alias", FieldType::Text, Some("Shown in the header instead of the name (`A as Alice`).")),
                    field("type", "Annotator", choices(&annots), Some("`@Actor`, `@Database` and so on; other annotators in the code are kept.")),
                    field("stereotype", "Stereotype", FieldType::Text, Some("Written as `<<text>>` before the name.")),
                    field("width", "Width", FieldType::Text, Some("Pixels; empty for the default.")),
                ],
            ),
            section(
                "Message",
                &[kinds::MESSAGE],
                vec![
                    field("label", "Text", FieldType::Text, Some("`method(args)` for a call, the text after the colon for an async message, the arguments of `new`, the value of `return`.")),
                    field("from", "From", FieldType::Text, Some("Empty: sent by the receiver of the block it is in.")),
                    field("to", "To", FieldType::Text, None),
                    field("assign", "Assigned variable", FieldType::Text, Some("`a = A.method()`.")),
                    field("assign_type", "Type of the variable", FieldType::Text, Some("`String a = A.method()`; needs a variable.")),
                ],
            ),
            section(
                "Block",
                &[kinds::FRAGMENT],
                vec![
                    field("label", "Condition", FieldType::Text, None),
                    field("type", "Type", choices(&blocks), None),
                ],
            ),
            section("Branch", &[kinds::BRANCH], vec![field("label", "Condition", FieldType::Text, None)]),
            InspectorSection {
                title: "ZenUML diagram".to_owned(),
                applies_to: Vec::new(),
                fields: vec![field(
                    "availability",
                    "Availability",
                    choices(&[("plugin", "External plug-in")]),
                    Some(NOT_BUNDLED),
                )],
            },
        ],
    }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Order flow",
        source: "zenuml\n    title Order flow\n    @Actor Client\n    @Boundary API\n    @Database DB\n    Client->API.placeOrder(cart) {\n        if(inStock) {\n            id = DB.insert(order)\n            return id\n        } else {\n            API->Client: out of stock\n        }\n    }\n",
    },
    Template {
        name: "Payment with retry",
        source: "zenuml\n    title Payment\n    @Actor User\n    Gateway\n    Bank\n    User->Gateway.pay(amount) {\n        try {\n            Bank.charge(amount)\n        } catch(e) {\n            Gateway->User: payment failed\n        } finally {\n            Gateway.log()\n        }\n    }\n",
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

/// The icon for a palette `icon_shape` (`part:*`, `msg:*`, `stmt:*`, `frag:*`), 56 x 36 px.
pub fn icon_scene(key: &str) -> Option<Scene> {
    let theme = theme_for("default", "classic");
    let mut scene = Scene::new();
    if let Some(kind) = key.strip_prefix("part:") {
        let annot = PARTICIPANTS.iter().find(|p| p.0 == kind)?.2;
        let p = Participant {
            eid: alp_core::ElementId(0),
            name: String::new(),
            annot: (!annot.is_empty()).then(|| annot.to_owned()),
            alias: None,
            declared: true,
            mention: 0..0,
        };
        let r = Rect::new(10.0, 2.0, 46.0, 34.0);
        for pr in participant_prims(shape_of(&p), r, "", &theme, 8.0) {
            scene.push(pr);
        }
        return Some(scene);
    }
    let arrow = |dotted: bool, end: Marker| {
        let st = Stroke { color: ink(), width: 1.5, dash: dotted.then_some((4.0, 3.0)) };
        edge::edge_prims(&[Point::new(4.0, 18.0), Point::new(52.0, 18.0)], st, Marker::None, end, 0.0, theme.background)
    };
    let prims = match key {
        "msg:sync" | "msg:create" => arrow(false, Marker::Arrow),
        "msg:async" => arrow(false, Marker::OpenArrow),
        "stmt:return" => arrow(true, Marker::OpenArrow),
        _ => {
            let id = key.strip_prefix("frag:")?;
            let kw = BLOCKS
                .iter()
                .find(|b| b.0 == id)
                .map(|b| b.2)
                .or_else(|| BRANCHES.iter().find(|b| b.0 == id).map(|_| ""))?;
            let r = Rect::new(4.0, 3.0, 52.0, 33.0);
            let is_branch = kw.is_empty();
            let dividers = if is_branch { vec![Divider { y: 18.0, label: String::new() }] } else { Vec::new() };
            let name = &kw[..kw.len().min(4)];
            fragment_prims(r, name, "", &dividers, &theme, 7.0, &ApproxMeasurer)
        }
    };
    for p in prims {
        scene.push(p);
    }
    Some(scene)
}

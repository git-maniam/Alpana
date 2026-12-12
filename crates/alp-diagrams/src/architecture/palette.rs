//! Palette, tile icons and inspector schema of the Architecture diagram (spec
//! `docs/ENTERPRISE_HLD_SPEC.md` §8).
//!
//! Sections: Basic (a service, a group, a junction and the `shape:` shapes), one "common" section
//! per vendor preset, then one section per vendor category for the whole icon set. The palette is
//! built once; the UI keeps all but the first sections collapsed and builds the tiles of an open
//! section only.

use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection,
};
use alp_icons::registry;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{Circle, Rect, Shape};
use std::sync::OnceLock;

/// Tile artwork is drawn on a square of this size.
const TILE: f64 = 64.0;

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn add(kind: &str, props: Vec<(String, PropValue)>) -> PaletteAction {
    PaletteAction::AddElement { kind: ElementKind::new(kind), props }
}

fn item(id: &str, name: &str, hint: &str, icon: &str, aliases: Vec<String>, action: PaletteAction) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases,
        syntax_hint: hint.to_owned(),
        icon_shape: icon.to_owned(),
        action,
    }
}

/// The vendor prefixes a tile drops: the section already says whose icons these are, and a
/// narrow palette cannot hold "Amazon Elastic Container Service for Kubernetes".
const VENDOR_PREFIXES: [&str; 6] = ["Amazon ", "AWS ", "Azure ", "Microsoft ", "Google Cloud ", "Google "];

/// The short display name of a service: the vendor prefix is dropped (when something is left).
fn short_name(name: &str) -> String {
    for p in VENDOR_PREFIXES {
        if let Some(rest) = name.strip_prefix(p) {
            if rest.chars().count() >= 2 {
                return rest.to_owned();
            }
        }
    }
    name.to_owned()
}

/// A service tile for an icon code, named `full` (shown without its vendor prefix).
fn service_item(code: &str, full: &str) -> PaletteItem {
    let name = short_name(full);
    let props = vec![("icon".to_owned(), s(code)), ("label".to_owned(), s(&name))];
    // The code and the full name are searchable ("ec2", "arch-amazon-ec2", "amazon ec2").
    let mut aliases = vec![code.to_owned()];
    if name != full {
        aliases.push(full.to_owned());
    }
    item(code, &name, &format!("service x({code})[{name}]"), code, aliases, add("service", props))
}

/// A group tile for a group-frame icon code (AWS Region, VPC, …).
fn group_item(code: &str, full: &str) -> PaletteItem {
    let name = short_name(full);
    let name = name.as_str();
    let props = vec![("icon".to_owned(), s(code)), ("label".to_owned(), s(name))];
    let id = format!("group:{code}");
    item(&id, name, &format!("group g({code})[{name}]"), code, vec![code.to_owned()], add("group", props))
}

fn basic() -> PaletteSection {
    let mut items = vec![
        item(
            "basic:service",
            "Service",
            "service x(server)[Service]",
            "server",
            vec!["box".to_owned(), "node".to_owned()],
            add("service", vec![("icon".to_owned(), s("server")), ("label".to_owned(), s("Service"))]),
        ),
        item(
            "basic:group",
            "Group",
            "group g(cloud)[Group]",
            "cloud",
            vec!["container".to_owned(), "boundary".to_owned()],
            add("group", vec![("icon".to_owned(), s("cloud")), ("label".to_owned(), s("Group"))]),
        ),
        item(
            "basic:junction",
            "Junction",
            "junction j",
            "junction",
            vec!["join".to_owned(), "split".to_owned()],
            add("junction", Vec::new()),
        ),
    ];
    for code in registry().names("shape") {
        let code = format!("shape:{code}");
        let name = registry().meta(&code).map_or(code.as_str(), |m| m.name.as_str());
        let mut name = name.to_owned();
        if let Some(c) = name.get_mut(..1) {
            c.make_ascii_uppercase();
        }
        items.push(service_item(&code, &name));
    }
    PaletteSection { title: "Basic".to_owned(), items }
}

fn titled(prefix_name: &str, cat: &str) -> String {
    let mut c = cat.to_owned();
    if c.is_empty() || c == prefix_name {
        c = "All".to_owned();
    }
    if let Some(first) = c.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    format!("{} · {c}", short_vendor(prefix_name))
}

/// The vendor as a section heading.
fn short_vendor(name: &str) -> &str {
    match name {
        "Amazon Web Services" => "AWS",
        "Microsoft Azure" => "Azure",
        other => other,
    }
}

/// The palette: Basic, the vendors' common services, then every vendor category.
pub fn palette() -> Palette {
    static P: OnceLock<Palette> = OnceLock::new();
    P.get_or_init(build_palette).clone()
}

fn build_palette() -> Palette {
    let reg = registry();
    let mut sections = vec![basic()];
    let presets = alp_icons::presets();
    for p in presets {
        let items = p
            .common
            .iter()
            .filter_map(|c| reg.meta(c).map(|m| service_item(c, &m.name)))
            .collect();
        sections.push(PaletteSection { title: format!("{} · Common", short_vendor(&p.name)), items });
    }
    for p in presets {
        for (cat, codes) in reg.categories(&p.prefix) {
            // Icons of one source set go together; group frames become group tiles.
            let mut by_set: Vec<(String, Vec<PaletteItem>)> = Vec::new();
            for code in codes {
                let Some(m) = reg.meta(&code) else { continue };
                let it = if m.set == "Group" { group_item(&code, &m.name) } else { service_item(&code, &m.name) };
                match by_set.iter_mut().find(|(set, _)| *set == m.set) {
                    Some((_, v)) => v.push(it),
                    None => by_set.push((m.set.clone(), vec![it])),
                }
            }
            for (set, items) in by_set {
                let mut title = titled(&p.name, &cat);
                match set.as_str() {
                    "Service" | "Product" => {}
                    "Group" => title = format!("{} · Group frames", short_vendor(&p.name)),
                    "Category" => title = format!("{} · Category icons", short_vendor(&p.name)),
                    other => title = format!("{} ({})", title, other.to_lowercase()),
                }
                match sections.iter_mut().find(|sec| sec.title == title) {
                    Some(sec) => sec.items.extend(items),
                    None => sections.push(PaletteSection { title, items }),
                }
            }
        }
    }
    Palette { sections }
}

/// The artwork of a tile: the icon alone on a square (the UI draws it in its own colours).
pub fn icon_scene(icon_shape: &str) -> Option<Scene> {
    if icon_shape.is_empty() {
        return None;
    }
    let mut scene = Scene::new();
    if icon_shape == "junction" {
        let ink = Color(0x80, 0x80, 0x80, 0xff);
        scene.push(Prim::Path {
            path: Circle::new((TILE / 2.0, TILE / 2.0), TILE * 0.18).to_path(0.1),
            fill: None,
            stroke: Some(Stroke { color: ink, width: 4.0, dash: None }),
        });
        return Some(scene);
    }
    scene.push(Prim::Icon {
        code: icon_shape.to_owned(),
        rect: Rect::new(0.0, 0.0, TILE, TILE),
        dark: false,
        tint: Color(0x80, 0x80, 0x80, 0xff),
        plate: Color(0xff, 0xff, 0xff, 0xff),
    });
    Some(scene)
}

fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field { key: key.to_owned(), label: label.to_owned(), ty, help: None }
}

fn choice(pairs: &[(&str, &str)]) -> FieldType {
    FieldType::Enum(pairs.iter().map(|(v, l)| ((*v).to_owned(), (*l).to_owned())).collect())
}

fn kinds(k: &[&str]) -> Vec<ElementKind> {
    k.iter().map(|x| ElementKind::new(x)).collect()
}

/// The inspector: names and icons of nodes, ports and arrows of connections, and the canvas-only
/// `style.*` fields (kept in the layout block, not in the Mermaid text).
pub fn inspector_schema() -> InspectorSchema {
    let ports = || choice(&[("L", "Left"), ("R", "Right"), ("T", "Top"), ("B", "Bottom")]);
    let mut icon = field("icon", "Icon", FieldType::Text);
    icon.help = Some("A code such as aws:arch-amazon-ec2, or \"text\" for a text icon.".to_owned());
    InspectorSchema {
        sections: vec![
            InspectorSection {
                title: "Node".to_owned(),
                applies_to: kinds(&["service", "group"]),
                fields: vec![field("label", "Label", FieldType::Text), icon],
            },
            InspectorSection {
                title: "Connection".to_owned(),
                applies_to: kinds(&["edge"]),
                fields: vec![
                    field("label", "Label", FieldType::Text),
                    field("from_port", "From side", ports()),
                    field("to_port", "To side", ports()),
                    field("from_arrow", "Arrow at start", FieldType::Bool),
                    field("to_arrow", "Arrow at end", FieldType::Bool),
                ],
            },
            InspectorSection {
                title: "Line style".to_owned(),
                applies_to: kinds(&["edge"]),
                fields: vec![
                    field("style.line", "Line", choice(&[("solid", "Solid"), ("dashed", "Dashed"), ("dotted", "Dotted")])),
                    field("style.curve", "Path", choice(&[("orthogonal", "Orthogonal"), ("straight", "Straight"), ("curved", "Curved")])),
                    field("style.width", "Width", FieldType::Int { min: 1, max: 8 }),
                    field("style.color", "Colour", FieldType::Color),
                ],
            },
            InspectorSection {
                title: "Frame style".to_owned(),
                applies_to: kinds(&["group"]),
                fields: vec![
                    field("style.frame.dash", "Frame line", choice(&[("dashed", "Dashed"), ("solid", "Solid")])),
                    field("style.frame.stroke", "Frame colour", FieldType::Color),
                    field("style.frame.fill", "Fill", FieldType::Color),
                ],
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_has_basic_common_and_category_sections() {
        let p = palette();
        assert_eq!(p.sections[0].title, "Basic");
        assert!(p.sections.iter().any(|x| x.title == "AWS · Common"));
        assert!(p.sections.len() > 40, "{}", p.sections.len());
        let ids: std::collections::HashSet<&str> =
            p.sections.iter().flat_map(|x| x.items.iter().map(|i| i.id.as_str())).collect();
        let total: usize = p.sections.iter().map(|x| x.items.len()).sum();
        // Common services appear twice (common + category) under different sections but with one id.
        assert!(ids.len() >= 1600, "{} unique of {total}", ids.len());
    }

    #[test]
    fn items_are_found_by_service_name_and_code() {
        let p = palette();
        let ec2 = p.sections.iter().flat_map(|x| &x.items).find(|i| i.id == "aws:arch-amazon-ec2").unwrap();
        assert_eq!(ec2.name, "EC2");
        assert!(ec2.aliases.iter().any(|a| a == "Amazon EC2"));
        assert!(ec2.aliases.iter().any(|a| a == "aws:arch-amazon-ec2"));
        match &ec2.action {
            PaletteAction::AddElement { kind, props } => {
                assert_eq!(kind.0, "service");
                assert!(props.iter().any(|(k, v)| k == "icon" && v == &s("aws:arch-amazon-ec2")));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn group_frames_make_groups() {
        let p = palette();
        let g = p.sections.iter().flat_map(|x| &x.items).find(|i| i.id.starts_with("group:aws:")).expect("a group tile");
        assert!(matches!(&g.action, PaletteAction::AddElement { kind, .. } if kind.0 == "group"));
    }

    #[test]
    fn every_tile_has_artwork() {
        for sec in palette().sections {
            for it in sec.items {
                let sc = icon_scene(&it.icon_shape).unwrap_or_else(|| panic!("{} has none", it.id));
                assert!(!sc.prims.is_empty());
            }
        }
    }

    #[test]
    fn style_fields_are_prefixed() {
        let schema = inspector_schema();
        let keys: Vec<&str> = schema.sections.iter().flat_map(|x| x.fields.iter().map(|f| f.key.as_str())).collect();
        for k in ["label", "icon", "from_port", "style.line", "style.curve", "style.frame.stroke"] {
            assert!(keys.contains(&k), "{k}");
        }
    }
}

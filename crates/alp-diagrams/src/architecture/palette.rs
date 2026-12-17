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
use super::model::{Architecture, Icon};
use alp_icons::{registry, Preset};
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

/// The connector styles of the Basic section. The same ones draw the arrows of AWS, Azure and
/// Google Cloud reference diagrams, so no other diagram type is needed. `from_arrow` and
/// `to_arrow` are part of the Mermaid text; the `style.*` properties are canvas-only and go to the
/// layout block.
/// `(id, name, syntax hint, search aliases, properties)` of one connector tile.
type ConnectorSpec<'a> = (&'a str, &'a str, &'a str, &'a [&'a str], Vec<(&'a str, PropValue)>);

fn connectors() -> Vec<PaletteItem> {
    let b = PropValue::Bool;
    let spec: [ConnectorSpec; 7] = [
        ("line", "Line", "a:R -- L:b", &["connector", "link", "plain"], vec![("from_arrow", b(false)), ("to_arrow", b(false))]),
        ("arrow", "Arrow", "a:R --> L:b", &["connector", "directed", "flow"], vec![("from_arrow", b(false)), ("to_arrow", b(true))]),
        ("both", "Two-way arrow", "a:R <--> L:b", &["connector", "bidirectional", "both"], vec![("from_arrow", b(true)), ("to_arrow", b(true))]),
        ("dashed", "Dashed arrow", "a:R --> L:b", &["connector", "dashed", "optional", "async"], vec![("from_arrow", b(false)), ("to_arrow", b(true)), ("style.line", s("dashed"))]),
        ("dotted", "Dotted line", "a:R -- L:b", &["connector", "dotted"], vec![("from_arrow", b(false)), ("to_arrow", b(false)), ("style.line", s("dotted"))]),
        ("curved", "Curved arrow", "a:R --> L:b", &["connector", "curve", "curved"], vec![("from_arrow", b(false)), ("to_arrow", b(true)), ("style.curve", s("curved"))]),
        ("straight", "Straight arrow", "a:R --> L:b", &["connector", "diagonal", "straight"], vec![("from_arrow", b(false)), ("to_arrow", b(true)), ("style.curve", s("straight"))]),
    ];
    spec.into_iter()
        .map(|(id, name, hint, aliases, props)| {
            let props = props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
            item(
                &format!("edge:{id}"),
                name,
                hint,
                &format!("edge:{id}"),
                aliases.iter().map(|a| (*a).to_owned()).collect(),
                PaletteAction::EdgeStyle { props },
            )
        })
        .collect()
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
    items.extend(connectors());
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
    format!("{} › {c}", short_vendor(prefix_name))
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

/// Display order of the source sets of a category: services first, so that a resource icon with
/// the same name as a service icon is the one dropped.
fn set_rank(set: &str) -> u8 {
    match set {
        "Service" | "Product" => 0,
        "Resource" => 1,
        _ => 2,
    }
}

fn cloud_container(code: &str) -> bool {
    matches!(code,
        "azure:10007-icon-service-resource-groups" |
        "azure:10061-icon-service-virtual-networks" |
        "azure:02742-icon-service-subnet" |
        "gcp:virtual-private-cloud")
}

fn build_palette() -> Palette {
    let reg = registry();
    let mut sections = vec![basic()];
    for p in alp_icons::presets() {
        let vendor = short_vendor(&p.name);
        let mut common: Vec<PaletteItem> = p
            .common
            .iter()
            .filter_map(|c| reg.meta(c).map(|m| if cloud_container(c) { group_item(c, &m.name) } else { service_item(c, &m.name) }))
            .collect();
        if p.prefix == "gcp" { common.push(group_item("gcp:cloud-network", "Subnet")); }
        sections.push(PaletteSection { title: format!("{vendor}{SEP}Common"), items: common });
        for (cat, codes) in reg.categories(&p.prefix) {
            // Services and resources of one category share a section (resources only add what
            // the services lack, by name); group frames and category icons stay apart.
            let mut metas: Vec<_> = codes.iter().filter_map(|c| reg.meta(c).map(|m| (c.clone(), m))).collect();
            metas.sort_by_key(|(_, m)| set_rank(&m.set));
            for (code, m) in metas {
                let title = match m.set.as_str() {
                    "Group" => format!("{vendor}{SEP}Group frames"),
                    "Category" => format!("{vendor}{SEP}Category icons"),
                    _ => titled(&p.name, &cat),
                };
                let it = if m.set == "Group" || cloud_container(&code) { group_item(&code, &m.name) } else { service_item(&code, &m.name) };
                match sections.iter_mut().find(|sec| sec.title == title) {
                    Some(sec) => {
                        let key = it.name.to_lowercase();
                        if !sec.items.iter().any(|x| x.name.to_lowercase() == key) {
                            sec.items.push(it);
                        }
                    }
                    None => sections.push(PaletteSection { title, items: vec![it] }),
                }
            }
        }
    }
    Palette { sections }
}

use alp_core::PARENT_SEP as SEP;

/// The preset the document works in: the one stored in the layout block, else that of the vendor
/// whose icons it uses most (ties go to the earlier preset). `None` without vendor icons.
pub fn preset_of(m: &Architecture, preset: Option<&str>) -> Option<&'static Preset> {
    let presets = alp_icons::presets();
    if let Some(p) = preset.and_then(|id| presets.iter().find(|p| p.id == id)) {
        return Some(p);
    }
    let mut counts = vec![0usize; presets.len()];
    let service_codes = m.services.iter().filter_map(|x| match x.icon.as_ref()? {
        Icon::Code(c) => Some(c.as_str()),
        Icon::Text(_) => None,
    });
    let group_codes = m.groups.iter().filter_map(|x| x.icon.as_deref());
    for code in service_codes.chain(group_codes) {
        if let Some((prefix, _)) = code.split_once(':') {
            if let Some(i) = presets.iter().position(|p| p.prefix == prefix) {
                counts[i] += 1;
            }
        }
    }
    let (best, n) = counts
        .iter()
        .enumerate()
        .max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i)))?;
    (*n > 0).then(|| &presets[best])
}

/// The vendor ("AWS", "Azure", "Google Cloud") of [`preset_of`]. `None` shows every vendor.
pub fn scope_of(m: &Architecture, preset: Option<&str>) -> Option<String> {
    preset_of(m, preset).map(|p| short_vendor(&p.name).to_owned())
}

/// The artwork of a tile: the icon alone on a square (the UI draws it in its own colours).
pub fn icon_scene(icon_shape: &str) -> Option<Scene> {
    if icon_shape.is_empty() {
        return None;
    }
    let mut scene = Scene::new();
    if let Some(style) = icon_shape.strip_prefix("edge:") {
        return Some(edge_icon(style));
    }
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

/// A connector tile: a short line of the style, with an arrowhead where the style has one.
fn edge_icon(style: &str) -> Scene {
    use kurbo::{BezPath, Point};
    let ink = Color(0x80, 0x80, 0x80, 0xff);
    let (y, x0, x1) = (TILE / 2.0, TILE * 0.14, TILE * 0.86);
    let mut scene = Scene::new();
    let mut line = BezPath::new();
    match style {
        "curved" => {
            line.move_to(Point::new(x0, TILE * 0.72));
            line.curve_to(Point::new(TILE * 0.45, TILE * 0.72), Point::new(TILE * 0.55, TILE * 0.28), Point::new(x1 - 4.0, TILE * 0.28));
        }
        "straight" => {
            line.move_to(Point::new(x0, TILE * 0.72));
            line.line_to(Point::new(x1 - 3.0, TILE * 0.3));
        }
        _ => {
            line.move_to(Point::new(x0, y));
            line.line_to(Point::new(x1, y));
        }
    }
    let dash = match style {
        "dashed" => Some((6.0, 5.0)),
        "dotted" => Some((1.5, 5.0)),
        _ => None,
    };
    scene.push(Prim::Path { path: line, fill: None, stroke: Some(Stroke { color: ink, width: 3.0, dash }) });
    let head = |tip: Point, dir: f64| {
        let mut h = BezPath::new();
        let (dx, dy) = (dir.cos(), dir.sin());
        let back = |l: f64, w: f64| Point::new(tip.x - dx * l - dy * w, tip.y - dy * l + dx * w);
        h.move_to(tip);
        h.line_to(back(11.0, 6.0));
        h.line_to(back(11.0, -6.0));
        h.close_path();
        Prim::Path { path: h, fill: Some(ink), stroke: None }
    };
    match style {
        "arrow" | "dashed" => scene.push(head(Point::new(x1, y), 0.0)),
        "both" => {
            scene.push(head(Point::new(x1, y), 0.0));
            scene.push(head(Point::new(x0, y), std::f64::consts::PI));
        }
        "curved" => scene.push(head(Point::new(x1, TILE * 0.28), 0.0)),
        "straight" => scene.push(head(Point::new(x1, TILE * 0.28 - 1.0), -(0.42f64).atan2(1.0) - 0.05)),
        _ => {}
    }
    scene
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
        assert!(p.sections.iter().any(|x| x.title == "AWS › Common"));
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

    #[test]
    fn resources_merge_into_their_category_without_duplicates() {
        let p = palette();
        assert!(p.sections.iter().all(|x| !x.title.contains("(resource)")), "no separate resource sections");
        for sec in &p.sections {
            let mut names: Vec<String> = sec.items.iter().map(|i| i.name.to_lowercase()).collect();
            let n = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), n, "duplicate names in {}", sec.title);
        }
        assert!(p.sections.iter().any(|x| x.title == "AWS › Security Identity"));
    }

    #[test]
    fn vendor_sections_nest_under_their_vendor_and_basic_has_connectors() {
        let p = palette();
        for x in &p.sections[1..] {
            assert!(x.title.contains(alp_core::PARENT_SEP), "{}", x.title);
        }
        let basic = &p.sections[0];
        for id in ["edge:line", "edge:arrow", "edge:curved", "edge:dashed"] {
            let it = basic.items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id}"));
            assert!(matches!(it.action, PaletteAction::EdgeStyle { .. }));
            assert!(icon_scene(&it.icon_shape).is_some());
        }
    }

    #[test]
    fn the_scope_is_the_vendor_the_document_uses() {
        use super::super::tests_support::parse_model;
        let m = parse_model("architecture-beta\n    service a(azure:10035-icon-service-app-services)[A]\n    service b(azure:03565-icon-service-sql-database-fleet-manager)[B]\n    service c(aws:arch-amazon-ec2)[C]\n");
        assert_eq!(scope_of(&m, None).as_deref(), Some("Azure"));
        assert_eq!(scope_of(&m, Some("gcp")).as_deref(), Some("Google Cloud"));
        let plain = parse_model("architecture-beta\n    service a(server)[A]\n");
        assert_eq!(scope_of(&plain, None), None);
    }
}

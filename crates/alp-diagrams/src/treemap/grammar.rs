//! Statements of a Treemap: sections, valued leaves and `classDef` lines.

use crate::linedoc::tree::drop_command;
use crate::linedoc::ui::{as_num, as_text, branch_item, field, item, num_text, palette, section};
use crate::linedoc::{Entry, Grammar, LineItem, LineModel, LineParse};
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::schema::{FieldType, InspectorSchema, Palette};
use alp_core::{EditingParadigm, ElementId, GalleryCategory, Since, SyntaxStatus};
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};

/// Element kinds.
pub(super) mod nk {
    /// A section (has children, no value).
    pub const SECTION: &str = "section";
    /// A leaf with a value.
    pub const LEAF: &str = "leaf";
}

/// A statement of a treemap.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TreemapItem {
    /// `treemap-beta`.
    Header(String),
    /// `"Name"` or `"Name":::class`.
    Section {
        /// Name without quotes.
        name: String,
        /// `:::class` as written, or empty.
        tail: String,
    },
    /// `"Name": 12` with an optional `:::class`.
    Leaf {
        /// Name without quotes.
        name: String,
        /// The value.
        value: f64,
        /// `:::class` as written, or empty.
        tail: String,
    },
    /// `classDef name …` (kept as written).
    ClassDef(String),
}

fn class_of(tail: &str) -> String {
    tail.strip_prefix(":::").unwrap_or("").to_owned()
}

impl LineItem for TreemapItem {
    fn kind(&self) -> &'static str {
        match self {
            TreemapItem::Header(_) => "header",
            TreemapItem::Section { .. } => nk::SECTION,
            TreemapItem::Leaf { .. } => nk::LEAF,
            TreemapItem::ClassDef(_) => "raw",
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, TreemapItem::Header(_))
    }
    fn label(&self) -> String {
        match self {
            TreemapItem::Section { name, .. } | TreemapItem::Leaf { name, .. } => name.clone(),
            _ => String::new(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (TreemapItem::Section { .. } | TreemapItem::Leaf { .. }, "label") => {
                Some(PropValue::Str(self.label()))
            }
            (
                TreemapItem::Section { tail, .. } | TreemapItem::Leaf { tail, .. },
                "class",
            ) => Some(PropValue::Str(class_of(tail))),
            (TreemapItem::Leaf { value, .. }, "value") => Some(PropValue::Num(*value)),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        match (self, key) {
            (
                TreemapItem::Section { name, .. } | TreemapItem::Leaf { name, .. },
                "label",
            ) => {
                let t = as_text(v).unwrap_or_default().trim().to_owned();
                if t.is_empty() || t.contains(['"', '\n']) {
                    return Err("a name needs text without quotes".to_owned());
                }
                *name = t;
                Ok(())
            }
            (
                TreemapItem::Section { tail, .. } | TreemapItem::Leaf { tail, .. },
                "class",
            ) => {
                let c = as_text(v).unwrap_or_default().trim().to_owned();
                if c.contains(char::is_whitespace) || c.contains(':') {
                    return Err("a class name is one word".to_owned());
                }
                *tail = if c.is_empty() { String::new() } else { format!(":::{c}") };
                Ok(())
            }
            (TreemapItem::Leaf { value, .. }, "value") => {
                let n = as_num(v).ok_or("the value must be a number")?;
                if n < 0.0 {
                    return Err("a treemap value cannot be negative".to_owned());
                }
                *value = n;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            TreemapItem::Header(h) => h.clone(),
            TreemapItem::Section { name, tail } => format!("\"{name}\"{tail}"),
            TreemapItem::Leaf { name, value, tail } => {
                format!("\"{name}\": {}{tail}", num_text(*value))
            }
            TreemapItem::ClassDef(s) => s.clone(),
        }
    }
}

/// The Treemap grammar.
pub(crate) struct Treemap;

fn parse_statement(line: &str) -> Result<TreemapItem, String> {
    if line.starts_with("classDef ") || line == "classDef" {
        return Ok(TreemapItem::ClassDef(line.to_owned()));
    }
    let rest = line
        .strip_prefix('"')
        .ok_or("Expected a quoted name like \"Section\" or \"Leaf\": 10.")?;
    let close = rest
        .find('"')
        .ok_or("The name is missing its closing quote.")?;
    let name = rest[..close].to_owned();
    let after = rest[close + 1..].trim_start();
    if after.is_empty() || after.starts_with(":::") {
        return Ok(TreemapItem::Section {
            name,
            tail: after.to_owned(),
        });
    }
    let Some(v) = after.strip_prefix(':') else {
        return Err("Expected `: value` or `:::class` after the name.".to_owned());
    };
    let v = v.trim_start();
    let (num, tail) = match v.find(":::") {
        Some(p) => (v[..p].trim(), v[p..].trim().to_owned()),
        None => (v.trim(), String::new()),
    };
    let value: f64 = num
        .replace(',', "")
        .parse()
        .map_err(|_| "The value must be a number.".to_owned())?;
    if !value.is_finite() || value < 0.0 {
        return Err("The value must be zero or positive.".to_owned());
    }
    Ok(TreemapItem::Leaf { name, value, tail })
}

impl Grammar for Treemap {
    type Item = TreemapItem;

    fn id() -> &'static str {
        "treemap"
    }

    fn display_name() -> &'static str {
        "Treemap"
    }

    fn category() -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }

    fn status() -> SyntaxStatus {
        SyntaxStatus::Beta
    }

    fn paradigm() -> EditingParadigm {
        EditingParadigm::Hierarchy
    }

    fn header_keywords() -> &'static [&'static str] {
        &["treemap-beta", "treemap"]
    }

    fn keywords() -> &'static [&'static str] {
        &["classDef"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["tree map", "hierarchy", "nested boxes"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "treemap",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::UNSPECIFIED
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/treemap.html"
    }

    fn gallery_art(dark: bool) -> Option<alp_render::Scene> {
        Some(super::art::scene(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Product mix",
                source: "treemap-beta\n    \"Products\"\n        \"Electronics\"\n            \"Phones\": 50\n            \"Computers\": 30\n        \"Clothing\"\n            \"Men's\": 40\n            \"Women's\": 40\n",
            },
            alp_core::kind::Template {
                name: "Blank Treemap",
                source: "treemap-beta\n    \"Section\"\n        \"Leaf\": 10\n",
            },
        ]
    }

    fn branches() -> bool {
        true
    }

    fn can_branch(doc: &LineModel<Self>, parent: usize, _child: usize) -> Result<(), String> {
        if is_section(&doc.entries[parent]) {
            Ok(())
        } else {
            Err("a leaf cannot hold other tiles".to_owned())
        }
    }

    fn palette() -> Palette {
        palette(vec![
            (
            "Tiles",
            vec![
                item(
                    "leaf",
                    "Leaf",
                    &["tile", "value", "item"],
                    "\"Leaf\": 10",
                    nk::LEAF,
                    vec![],
                ),
                item(
                    "section",
                    "Section",
                    &["group", "category", "folder"],
                    "\"Section\"",
                    nk::SECTION,
                    vec![],
                ),
            ],
            ),
            (
                "Edges",
                vec![branch_item("branch", "Branch", "indent under the parent")],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section(
                    "Leaf",
                    &[nk::LEAF],
                    vec![
                        field("label", "Name", FieldType::Text),
                        field("value", "Value", FieldType::Text),
                        field("class", "Class", FieldType::Identifier),
                    ],
                ),
                section(
                    "Section",
                    &[nk::SECTION],
                    vec![
                        field("label", "Name", FieldType::Text),
                        field("class", "Class", FieldType::Identifier),
                    ],
                ),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<TreemapItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| TreemapItem::Header(line.to_owned()))
    }

    fn empty_header() -> TreemapItem {
        TreemapItem::Header("treemap-beta".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<TreemapItem>]) -> LineParse<TreemapItem> {
        match parse_statement(line) {
            Ok(i) => LineParse::Item(i),
            Err(e) => LineParse::Error(e),
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(TreemapItem, usize), String> {
        let mut it = match kind {
            nk::LEAF => TreemapItem::Leaf {
                name: "Leaf".to_owned(),
                value: 10.0,
                tail: String::new(),
            },
            nk::SECTION => TreemapItem::Section {
                name: "Section".to_owned(),
                tail: String::new(),
            },
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            it.set(k, v)?;
        }
        let depth = match parent {
            Some(p) => {
                if doc.entries[p].item.kind() != nk::SECTION {
                    return Err("only a section can hold tiles".to_owned());
                }
                doc.entries[p].depth + 1
            }
            None => 0,
        };
        Ok((it, depth))
    }

    fn insert_index(doc: &LineModel<Self>, _item: &TreemapItem, parent: Option<usize>) -> usize {
        match parent {
            Some(p) => doc.subtree_end(p),
            // Before the trailing `classDef` lines.
            None => doc
                .entries
                .iter()
                .rposition(|e| e.item.kind() != "raw")
                .map_or(1, |i| i + 1),
        }
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        for (i, e) in doc.entries.iter().enumerate().skip(1) {
            if e.item.kind() == nk::LEAF && doc.subtree_end(i) > i + 1 {
                return Err("a leaf cannot hold other tiles".to_owned());
            }
        }
        Ok(())
    }

    fn auto_layout(doc: &LineModel<Self>, opts: &LayoutOptions<'_>) -> Geometry {
        super::scene::layout(doc, opts)
    }

    fn build_scene(doc: &LineModel<Self>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
        super::scene::build_scene(doc, geo, cx)
    }

    fn element_behaviour(doc: &LineModel<Self>, id: ElementId) -> ElementBehaviour {
        use alp_core::layout::{DragAxis, ResizeEdges};
        let leaf = doc.entry(id).is_some_and(|e| e.item.kind() == nk::LEAF);
        ElementBehaviour {
            drag: DragAxis::Free,
            resize: if leaf { ResizeEdges::ALL } else { ResizeEdges::NONE },
        }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        let &(id, rect) = moved.first()?;
        let old = geometry.rects.get(&id)?;
        // A resize rescales the value: the area is proportional to it.
        let (a_old, a_new) = (old.area(), rect.area());
        let resized = (rect.width() - old.width()).abs() > 1.0 || (rect.height() - old.height()).abs() > 1.0;
        if resized && a_old > 1.0 {
            let v = doc.entry(id)?.item.get("value").and_then(|v| as_num(&v))?;
            let n = ((v * a_new / a_old) * 100.0).round() / 100.0;
            if (n - v).abs() < 0.005 {
                return None;
            }
            return Some(ModelCommand::SetProperty {
                ids: vec![id],
                key: "value".to_owned(),
                value: PropValue::Num(n.max(0.0)),
            });
        }
        drop_command(doc, &geometry.rects, id, rect.center(), is_section)
    }

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        let ModelCommand::AddElement { kind, id_hint, props, .. } = cmd else {
            return None;
        };
        // The innermost section under the drop point.
        let target = doc
            .statements()
            .filter(|e| e.item.kind() == nk::SECTION)
            .filter(|e| geometry.rects.get(&e.id).is_some_and(|r| r.contains(at)))
            .max_by_key(|e| e.depth)?;
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: props.clone(),
            parent: Some(target.id),
        })
    }
}

/// Whether a tile can hold other tiles: only a section can.
fn is_section(e: &Entry<TreemapItem>) -> bool {
    e.item.kind() == nk::SECTION
}

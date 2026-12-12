//! Statements of a Pie chart: the header, `title` and `"label" : value` slices.

use crate::linedoc::ui::{as_num, as_text, field, item, num_text, palette, section};
use crate::linedoc::{Entry, Grammar, LineItem, LineModel, LineParse};
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::schema::{FieldType, InspectorSchema, Palette};
use alp_core::{
    ElementId, EditingParadigm, GalleryCategory, SyntaxStatus,
};
use alp_core::kind::Template;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::Rect;

/// Element kinds.
pub(super) mod nk {
    /// A slice (`"Dogs" : 386`).
    pub const SLICE: &str = "slice";
    /// A `title` statement.
    pub const TITLE: &str = "title";
}

/// A statement of a pie chart.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PieItem {
    /// `pie [showData] [title text]`.
    Header {
        /// `showData` was given.
        show_data: bool,
        /// A title written on the header line.
        title: Option<String>,
    },
    /// `title text`.
    Title(String),
    /// `"label" : value`.
    Slice {
        /// The label.
        label: String,
        /// The value (never negative).
        value: f64,
    },
}

impl LineItem for PieItem {
    fn kind(&self) -> &'static str {
        match self {
            PieItem::Header { .. } => "header",
            PieItem::Title(_) => nk::TITLE,
            PieItem::Slice { .. } => nk::SLICE,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, PieItem::Header { .. })
    }
    fn label(&self) -> String {
        match self {
            PieItem::Header { title, .. } => title.clone().unwrap_or_default(),
            PieItem::Title(t) => t.clone(),
            PieItem::Slice { label, .. } => label.clone(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (PieItem::Header { title, .. }, "title") => {
                Some(PropValue::Str(title.clone().unwrap_or_default()))
            }
            (PieItem::Header { show_data, .. }, "showData") => Some(PropValue::Bool(*show_data)),
            (_, "label") => Some(PropValue::Str(self.label())),
            (PieItem::Slice { value, .. }, "value") => Some(PropValue::Num(*value)),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        match (self, key) {
            (PieItem::Header { title, .. }, "title") => {
                let t = as_text(v).unwrap_or_default();
                *title = (!t.trim().is_empty()).then(|| t.trim().to_owned());
                Ok(())
            }
            (PieItem::Header { show_data, .. }, "showData") => {
                *show_data = matches!(v, PropValue::Bool(true));
                Ok(())
            }
            (PieItem::Title(t), "label") => {
                *t = as_text(v).unwrap_or_default().trim().to_owned();
                Ok(())
            }
            (PieItem::Slice { label, .. }, "label") => {
                let l = as_text(v).unwrap_or_default();
                if l.contains(['"', '\n']) {
                    return Err("a slice label cannot contain a double quote or a line break".to_owned());
                }
                *label = l;
                Ok(())
            }
            (PieItem::Slice { value, .. }, "value") => {
                let n = as_num(v).ok_or("the value must be a number")?;
                if n < 0.0 {
                    return Err("a pie slice cannot be negative".to_owned());
                }
                *value = n;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            PieItem::Header { show_data, title } => {
                let mut s = "pie".to_owned();
                if *show_data {
                    s.push_str(" showData");
                }
                if let Some(t) = title {
                    s.push_str(" title ");
                    s.push_str(t);
                }
                s
            }
            PieItem::Title(t) => format!("title {t}"),
            PieItem::Slice { label, value } => format!("\"{label}\" : {}", num_text(*value)),
        }
    }
}

/// The Pie grammar.
pub(crate) struct Pie;

fn parse_slice(line: &str) -> Option<PieItem> {
    let rest = line.strip_prefix('"')?;
    let close = rest.find('"')?;
    let label = &rest[..close];
    let after = rest[close + 1..].trim_start().strip_prefix(':')?;
    let value: f64 = after.trim().parse().ok()?;
    (value.is_finite() && value >= 0.0).then(|| PieItem::Slice {
        label: label.to_owned(),
        value,
    })
}

impl Grammar for Pie {
    type Item = PieItem;

    fn id() -> &'static str {
        "pie"
    }
    fn display_name() -> &'static str {
        "Pie"
    }
    fn category() -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }
    fn status() -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm() -> EditingParadigm {
        EditingParadigm::DataChart
    }
    fn header_keywords() -> &'static [&'static str] {
        &["pie"]
    }
    fn keywords() -> &'static [&'static str] {
        &["showData", "title"]
    }
    fn synonyms() -> &'static [&'static str] {
        &["pie chart", "donut", "share"]
    }
    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "pie",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/pie.html"
    }
    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::art::scene(dark))
    }
    fn templates() -> &'static [Template] {
        &[
            Template {
                name: "Pets adopted",
                source: "pie showData title Pets adopted by volunteers\n    \"Dogs\" : 386\n    \"Cats\" : 85\n    \"Rats\" : 15\n",
            },
            Template {
                name: "Blank Pie",
                source: "pie\n",
            },
        ]
    }

    fn palette() -> Palette {
        palette(vec![
            (
                "Chart",
                vec![
                    item(
                        "slice",
                        "Slice",
                        &["wedge", "segment", "share", "value"],
                        "\"Label\" : 10",
                        nk::SLICE,
                        vec![],
                    ),
                    item(
                        "title",
                        "Title",
                        &["heading", "chart title"],
                        "title Chart Title",
                        nk::TITLE,
                        vec![("label", PropValue::Str("Pie Chart".to_owned()))],
                    ),
                ],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section(
                    "Slice",
                    &[nk::SLICE],
                    vec![
                        field("label", "Label", FieldType::Text),
                        field("value", "Value", FieldType::Text),
                    ],
                ),
                section(
                    "Title",
                    &[nk::TITLE],
                    vec![field("label", "Text", FieldType::Text)],
                ),
                section(
                    "Pie",
                    &[],
                    vec![
                        field("title", "Title", FieldType::Text),
                        field("showData", "Show values", FieldType::Bool),
                    ],
                ),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<PieItem> {
        let mut words = line.split_whitespace();
        if words.next()? != "pie" {
            return None;
        }
        let rest = line.trim_start()[3..].trim_start();
        let (show_data, rest) = match rest.strip_prefix("showData") {
            Some(r) if r.is_empty() || r.starts_with(char::is_whitespace) => (true, r.trim_start()),
            _ => (false, rest),
        };
        let title = match rest.strip_prefix("title") {
            Some(r) if r.is_empty() || r.starts_with(char::is_whitespace) => {
                Some(r.trim().to_owned()).filter(|t| !t.is_empty())
            }
            _ if rest.is_empty() => None,
            _ => return None,
        };
        Some(PieItem::Header { show_data, title })
    }

    fn empty_header() -> PieItem {
        PieItem::Header {
            show_data: false,
            title: None,
        }
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<PieItem>]) -> LineParse<PieItem> {
        if let Some(t) = line.strip_prefix("title") {
            if t.is_empty() || t.starts_with(char::is_whitespace) {
                return LineParse::Item(PieItem::Title(t.trim().to_owned()));
            }
        }
        match parse_slice(line) {
            Some(s) => LineParse::Item(s),
            None => LineParse::Error(
                "Expected a slice like \"Dogs\" : 386 (a quoted label, a colon and a number)."
                    .to_owned(),
            ),
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        _parent: Option<usize>,
    ) -> Result<(PieItem, usize), String> {
        let prop = |k: &str| props.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        match kind {
            nk::SLICE => {
                let n = doc.statements().filter(|e| e.item.kind() == nk::SLICE).count();
                let label = prop("label")
                    .and_then(as_text)
                    .unwrap_or_else(|| format!("Slice {}", n + 1));
                let mut item = PieItem::Slice {
                    label: String::new(),
                    value: 10.0,
                };
                item.set("label", &PropValue::Str(label))?;
                if let Some(v) = prop("value") {
                    item.set("value", v)?;
                }
                Ok((item, 0))
            }
            nk::TITLE => {
                if doc.statements().any(|e| e.item.kind() == nk::TITLE) {
                    return Err("this chart already has a title".to_owned());
                }
                let t = prop("label").and_then(as_text).unwrap_or_default();
                Ok((PieItem::Title(t), 0))
            }
            _ => Err("unknown element".to_owned()),
        }
    }

    fn insert_index(doc: &LineModel<Self>, item: &PieItem, _parent: Option<usize>) -> usize {
        match item {
            // A title goes right under the header.
            PieItem::Title(_) => 1,
            _ => doc.entries.len(),
        }
    }

    fn auto_layout(doc: &LineModel<Self>, opts: &LayoutOptions<'_>) -> Geometry {
        super::scene::layout(doc, opts)
    }

    fn build_scene(doc: &LineModel<Self>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
        super::scene::build_scene(doc, geo, cx)
    }

    fn element_behaviour(doc: &LineModel<Self>, id: ElementId) -> ElementBehaviour {
        use alp_core::layout::{DragAxis, ResizeEdges};
        match doc.entry(id).map(|e| e.item.kind()) {
            Some(nk::SLICE) => ElementBehaviour {
                drag: DragAxis::Free,
                resize: ResizeEdges::NONE,
            },
            _ => ElementBehaviour {
                drag: DragAxis::Locked,
                resize: ResizeEdges::NONE,
            },
        }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        super::scene::placement_command(doc, geometry, moved)
    }
}

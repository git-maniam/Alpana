//! Statements of a Radar chart: title, axes, curves and options.

use crate::linedoc::ui::{
    as_num, as_text, field, item, num_text, palette, section, split_top, unquote,
};
use crate::linedoc::{Entry, Grammar, LineItem, LineModel, LineParse, PartInfo};
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::schema::{FieldType, InspectorSchema, Palette};
use alp_core::{EditingParadigm, ElementId, GalleryCategory, Since, SyntaxStatus};
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::Rect;

/// Element kinds.
pub(super) mod nk {
    /// `title`.
    pub const TITLE: &str = "title";
    /// An `axis` statement.
    pub const AXES: &str = "axes";
    /// One axis of an `axis` statement.
    pub const AXIS: &str = "axis";
    /// A `curve`.
    pub const CURVE: &str = "curve";
    /// One value of a curve.
    pub const VALUE: &str = "value";
    /// `max`, `min`, `ticks`, `graticule`, `showLegend`.
    pub const OPTION: &str = "option";
}

/// One axis: identifier and optional label.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AxisDef {
    /// Identifier.
    pub id: String,
    /// Label (without quotes).
    pub label: Option<String>,
}

/// The values of a curve.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Vals {
    /// `{1, 2, 3}`: in axis order.
    List(Vec<f64>),
    /// `{ a: 1, b: 2 }`: by axis id.
    Keyed(Vec<(String, f64)>),
}

/// A statement of a radar chart.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RadarItem {
    /// `radar-beta`.
    Header(String),
    /// `title text`.
    Title(String),
    /// `axis a["A"], b["B"]`.
    Axes(Vec<AxisDef>),
    /// `curve c["C"]{…}`.
    Curve {
        /// Identifier.
        id: String,
        /// Label (without quotes).
        label: Option<String>,
        /// Values.
        vals: Vals,
    },
    /// `max 100`, `graticule polygon`, …
    Option {
        /// Keyword.
        key: String,
        /// Value text.
        val: String,
    },
}

pub(crate) const OPTIONS: [&str; 5] = ["max", "min", "ticks", "graticule", "showLegend"];

fn axis_text(a: &AxisDef) -> String {
    match &a.label {
        Some(l) => format!("{}[\"{l}\"]", a.id),
        None => a.id.clone(),
    }
}

impl LineItem for RadarItem {
    fn kind(&self) -> &'static str {
        match self {
            RadarItem::Header(_) => "header",
            RadarItem::Title(_) => nk::TITLE,
            RadarItem::Axes(_) => nk::AXES,
            RadarItem::Curve { .. } => nk::CURVE,
            RadarItem::Option { .. } => nk::OPTION,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, RadarItem::Header(_))
    }
    fn label(&self) -> String {
        match self {
            RadarItem::Title(t) => unquote(t).to_owned(),
            RadarItem::Axes(a) => a.iter().map(|x| x.label.clone().unwrap_or_else(|| x.id.clone())).collect::<Vec<_>>().join(", "),
            RadarItem::Curve { id, label, .. } => label.clone().unwrap_or_else(|| id.clone()),
            RadarItem::Option { key, val } => format!("{key} {val}"),
            RadarItem::Header(_) => String::new(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (RadarItem::Title(t), "label") => Some(PropValue::Str(unquote(t).to_owned())),
            (RadarItem::Curve { label, id, .. }, "label") => {
                Some(PropValue::Str(label.clone().unwrap_or_else(|| id.clone())))
            }
            (RadarItem::Option { val, .. }, "value") => Some(PropValue::Str(val.clone())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let text = || as_text(v).unwrap_or_default().trim().to_owned();
        match (self, key) {
            (RadarItem::Title(t), "label") => {
                let s = text();
                if s.is_empty() || s.contains('\n') {
                    return Err("a title needs one line of text".to_owned());
                }
                *t = s;
                Ok(())
            }
            (RadarItem::Curve { label, .. }, "label") => {
                let s = text();
                if s.contains(['"', '\n']) {
                    return Err("a name cannot contain quotes".to_owned());
                }
                *label = (!s.is_empty()).then_some(s);
                Ok(())
            }
            (RadarItem::Option { key: k, val }, "value") => {
                let s = text();
                let ok = match k.as_str() {
                    "max" | "min" | "ticks" => s.parse::<f64>().is_ok_and(f64::is_finite),
                    "graticule" => matches!(s.as_str(), "circle" | "polygon"),
                    "showLegend" => matches!(s.as_str(), "true" | "false"),
                    _ => false,
                };
                if !ok {
                    return Err("this value is not valid for this option".to_owned());
                }
                *val = s;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            RadarItem::Header(h) => h.clone(),
            RadarItem::Title(t) => format!("title {t}"),
            RadarItem::Axes(a) => format!("axis {}", a.iter().map(axis_text).collect::<Vec<_>>().join(", ")),
            RadarItem::Curve { id, label, vals } => {
                let head = match label {
                    Some(l) => format!("{id}[\"{l}\"]"),
                    None => id.clone(),
                };
                let body = match vals {
                    Vals::List(v) => v.iter().map(|x| num_text(*x)).collect::<Vec<_>>().join(", "),
                    Vals::Keyed(v) => v.iter().map(|(k, x)| format!("{k}: {}", num_text(*x))).collect::<Vec<_>>().join(", "),
                };
                format!("curve {head}{{{body}}}")
            }
            RadarItem::Option { key, val } => format!("{key} {val}"),
        }
    }
    fn parts(&self) -> Vec<PartInfo> {
        match self {
            RadarItem::Axes(a) => a
                .iter()
                .map(|x| PartInfo { kind: nk::AXIS, label: x.label.clone().unwrap_or_else(|| x.id.clone()) })
                .collect(),
            RadarItem::Curve { vals, .. } => {
                let n = match vals {
                    Vals::List(v) => v.len(),
                    Vals::Keyed(v) => v.len(),
                };
                (0..n).map(|_| PartInfo { kind: nk::VALUE, label: String::new() }).collect()
            }
            _ => Vec::new(),
        }
    }
    fn get_part(&self, k: usize, key: &str) -> Option<PropValue> {
        match (self, key) {
            (RadarItem::Axes(a), "label") => {
                let x = a.get(k)?;
                Some(PropValue::Str(x.label.clone().unwrap_or_else(|| x.id.clone())))
            }
            (RadarItem::Curve { vals, .. }, "value") => Some(PropValue::Num(match vals {
                Vals::List(v) => *v.get(k)?,
                Vals::Keyed(v) => v.get(k)?.1,
            })),
            _ => None,
        }
    }
    fn set_part(&mut self, k: usize, key: &str, v: &PropValue) -> Result<(), String> {
        match (self, key) {
            (RadarItem::Axes(a), "label") => {
                let s = as_text(v).unwrap_or_default().trim().to_owned();
                if s.contains(['"', '\n', '[', ']']) {
                    return Err("a label cannot contain quotes, brackets or line breaks".to_owned());
                }
                a.get_mut(k).ok_or("no such axis")?.label = (!s.is_empty()).then_some(s);
                Ok(())
            }
            (RadarItem::Curve { vals, .. }, "value") => {
                let n = as_num(v).ok_or("the value must be a number")?;
                match vals {
                    Vals::List(l) => *l.get_mut(k).ok_or("no such value")? = n,
                    Vals::Keyed(l) => l.get_mut(k).ok_or("no such value")?.1 = n,
                }
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn remove_part(&mut self, _k: usize) -> Result<(), String> {
        Err("remove an axis in the code: every curve has a value for it".to_owned())
    }
}

/// The Radar grammar.
pub(crate) struct Radar;

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// `id` or `id["Label"]` / `id[Label]`.
fn parse_axis(tok: &str) -> Result<AxisDef, String> {
    match tok.find('[') {
        None => {
            if is_id(tok) {
                Ok(AxisDef { id: tok.to_owned(), label: None })
            } else {
                Err(format!("`{tok}` is not an axis id."))
            }
        }
        Some(p) => {
            let id = &tok[..p];
            let inner = tok[p + 1..].strip_suffix(']').ok_or("Expected `]`.")?;
            if !is_id(id) {
                return Err(format!("`{id}` is not an axis id."));
            }
            Ok(AxisDef { id: id.to_owned(), label: Some(unquote(inner.trim()).to_owned()) })
        }
    }
}

fn parse_statement(line: &str) -> Result<RadarItem, String> {
    let word_end = line.find(char::is_whitespace).unwrap_or(line.len());
    let (word, rest) = (&line[..word_end], line[word_end..].trim());
    match word {
        "title" => Ok(RadarItem::Title(rest.to_owned())),
        "axis" => {
            let axes = split_top(rest)
                .iter()
                .map(|t| parse_axis(t))
                .collect::<Result<Vec<_>, _>>()?;
            if axes.is_empty() {
                return Err("Expected at least one axis.".to_owned());
            }
            Ok(RadarItem::Axes(axes))
        }
        "curve" => {
            let open = rest.find('{').ok_or("Expected `{values}`.")?;
            let body = rest[open + 1..].strip_suffix('}').ok_or("Expected `}` at the end.")?;
            let head = parse_axis(rest[..open].trim())?;
            let vals = if body.contains(':') {
                Vals::Keyed(
                    split_top(body)
                        .iter()
                        .filter(|s| !s.is_empty())
                        .map(|s| {
                            let (k, v) = s.split_once(':').ok_or("Expected `axis: value`.")?;
                            let n: f64 = v.trim().parse().map_err(|_| format!("`{}` is not a number.", v.trim()))?;
                            Ok((k.trim().to_owned(), n))
                        })
                        .collect::<Result<Vec<_>, String>>()?,
                )
            } else {
                Vals::List(
                    split_top(body)
                        .iter()
                        .filter(|s| !s.is_empty())
                        .map(|s| s.parse::<f64>().map_err(|_| format!("`{s}` is not a number.")))
                        .collect::<Result<Vec<_>, _>>()?,
                )
            };
            Ok(RadarItem::Curve { id: head.id, label: head.label, vals })
        }
        k if OPTIONS.contains(&k) => Ok(RadarItem::Option { key: k.to_owned(), val: rest.to_owned() }),
        _ => Err("Expected title, axis, curve, max, min, ticks, graticule or showLegend.".to_owned()),
    }
}

/// Number of axes declared.
pub(super) fn axis_count(doc: &LineModel<Radar>) -> usize {
    doc.statements()
        .map(|e| match &e.item {
            RadarItem::Axes(a) => a.len(),
            _ => 0,
        })
        .sum()
}

impl Grammar for Radar {
    type Item = RadarItem;

    fn id() -> &'static str {
        "radar"
    }

    fn display_name() -> &'static str {
        "Radar"
    }

    fn category() -> GalleryCategory {
        GalleryCategory::DataAndCharts
    }

    fn status() -> SyntaxStatus {
        SyntaxStatus::Beta
    }

    fn paradigm() -> EditingParadigm {
        EditingParadigm::DataChart
    }

    fn header_keywords() -> &'static [&'static str] {
        &["radar-beta"]
    }

    fn keywords() -> &'static [&'static str] {
        &["axis", "curve", "max", "min", "showLegend", "ticks", "graticule", "title"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["spider", "web chart", "star chart"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "radar",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(11, 6, 0)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/radar.html"
    }

    fn gallery_art(dark: bool) -> Option<alp_render::Scene> {
        Some(super::art::scene(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Restaurant comparison",
                source: "radar-beta\n    title Restaurant Comparison\n    axis food[\"Food Quality\"], service[\"Service\"], price[\"Price\"], ambiance[\"Ambiance\"]\n    curve a[\"Restaurant A\"]{4, 3, 2, 4}\n    curve b[\"Restaurant B\"]{3, 4, 3, 3}\n    max 5\n",
            },
            alp_core::kind::Template {
                name: "Blank Radar",
                source: "radar-beta\n    axis a[\"A\"], b[\"B\"], c[\"C\"]\n    curve c1[\"Series\"]{1, 2, 3}\n",
            },
        ]
    }

    fn palette() -> Palette {
        palette(vec![
            (
                "Chart",
                vec![
                    item("curve", "Curve", &["series", "polygon"], "curve c[\"C\"]{1, 2, 3}", nk::CURVE, vec![]),
                    item("axis", "Axis", &["spoke", "dimension"], "axis a[\"A\"]", nk::AXES, vec![]),
                    item("title", "Title", &["heading"], "title Radar", nk::TITLE, vec![("label", PropValue::Str("Radar".to_owned()))]),
                ],
            ),
            (
                "Options",
                OPTIONS
                    .iter()
                    .map(|k| item(&format!("opt:{k}"), k, &["setting", "option"], k, nk::OPTION, vec![("key", PropValue::Str((*k).to_owned()))]))
                    .collect(),
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section("Curve", &[nk::CURVE], vec![field("label", "Name", FieldType::Text)]),
                section("Value", &[nk::VALUE], vec![field("value", "Value", FieldType::Text)]),
                section("Axis", &[nk::AXIS], vec![field("label", "Label", FieldType::Text)]),
                section("Title", &[nk::TITLE], vec![field("label", "Text", FieldType::Text)]),
                section("Option", &[nk::OPTION], vec![field("value", "Value", FieldType::Text)]),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<RadarItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| RadarItem::Header(line.to_owned()))
    }

    fn empty_header() -> RadarItem {
        RadarItem::Header("radar-beta".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<RadarItem>]) -> LineParse<RadarItem> {
        match parse_statement(line) {
            Ok(i) => LineParse::Item(i),
            Err(e) => LineParse::Error(e),
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        _parent: Option<usize>,
    ) -> Result<(RadarItem, usize), String> {
        let n_axes = axis_count(doc);
        let prop = |k: &str| props.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let used = |pred: &dyn Fn(&RadarItem) -> bool| doc.statements().any(|e| pred(&e.item));
        let mut it = match kind {
            nk::TITLE => {
                if used(&|i| matches!(i, RadarItem::Title(_))) {
                    return Err("this chart already has a title".to_owned());
                }
                RadarItem::Title("Radar".to_owned())
            }
            nk::AXES | nk::AXIS => {
                let id = (1..).map(|i| format!("ax{i}")).find(|id| {
                    !used(&|i| matches!(i, RadarItem::Axes(a) if a.iter().any(|x| &x.id == id)))
                });
                let id = id.unwrap_or_else(|| "ax".to_owned());
                RadarItem::Axes(vec![AxisDef { label: Some(format!("Axis {}", n_axes + 1)), id }])
            }
            nk::CURVE => {
                let id = (1..).map(|i| format!("c{i}")).find(|id| {
                    !used(&|i| matches!(i, RadarItem::Curve { id: x, .. } if x == id))
                });
                RadarItem::Curve {
                    id: id.unwrap_or_else(|| "c".to_owned()),
                    label: Some("Series".to_owned()),
                    vals: Vals::List(vec![0.0; n_axes.max(1)]),
                }
            }
            nk::OPTION => {
                let key = prop("key").and_then(as_text).ok_or("an option needs a name")?;
                if !OPTIONS.contains(&key.as_str()) {
                    return Err("unknown option".to_owned());
                }
                if used(&|i| matches!(i, RadarItem::Option { key: k, .. } if *k == key)) {
                    return Err(format!("`{key}` is already set"));
                }
                let val = match key.as_str() {
                    "max" => "100",
                    "min" => "0",
                    "ticks" => "5",
                    "graticule" => "polygon",
                    _ => "true",
                };
                RadarItem::Option { key, val: val.to_owned() }
            }
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            if k != "key" {
                it.set(k, v)?;
            }
        }
        Ok((it, 0))
    }

    fn insert_index(doc: &LineModel<Self>, item: &RadarItem, _parent: Option<usize>) -> usize {
        match item {
            RadarItem::Title(_) => 1,
            // Axes go after the last axis line (or the title), before the curves.
            RadarItem::Axes(_) => doc
                .entries
                .iter()
                .rposition(|e| matches!(e.item, RadarItem::Axes(_) | RadarItem::Title(_) | RadarItem::Header(_)))
                .map_or(1, |i| i + 1),
            RadarItem::Curve { .. } => doc
                .entries
                .iter()
                .rposition(|e| matches!(e.item, RadarItem::Curve { .. } | RadarItem::Axes(_) | RadarItem::Title(_) | RadarItem::Header(_)))
                .map_or(1, |i| i + 1),
            _ => doc.entries.len(),
        }
    }

    fn normalize(doc: &mut LineModel<Self>) {
        let n = axis_count(doc);
        for e in &mut doc.entries {
            if let RadarItem::Curve { vals: Vals::List(v), .. } = &mut e.item {
                while v.len() < n {
                    v.push(0.0);
                }
            }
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
        let value = matches!(doc.locate(id), Some((i, Some(_))) if matches!(doc.entries[i].item, RadarItem::Curve { .. }));
        ElementBehaviour {
            drag: if value { DragAxis::Free } else { DragAxis::Locked },
            resize: ResizeEdges::NONE,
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

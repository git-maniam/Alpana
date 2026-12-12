//! Statements of an XY chart: title, axes and `bar` / `line` series.

use crate::linedoc::ui::{
    as_num, as_text, field, item, num_text, palette, quote_if_needed, section, split_top, unquote,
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
    /// `x-axis`.
    pub const X_AXIS: &str = "x_axis";
    /// `y-axis`.
    pub const Y_AXIS: &str = "y_axis";
    /// A `bar` or `line` series.
    pub const SERIES: &str = "series";
    /// One value of a series.
    pub const POINT: &str = "point";
}

/// One value of a series, with an optional text label (line charts).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pt {
    /// The value.
    pub v: f64,
    /// `"label"` after the value, without quotes.
    pub label: Option<String>,
}

/// A statement of an XY chart.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum XyItem {
    /// `xychart[-beta] [horizontal]`.
    Header {
        /// The keyword as written.
        keyword: String,
        /// `horizontal`.
        horizontal: bool,
    },
    /// `title text` (the text as written, quotes included).
    Title(String),
    /// `x-axis [title] [cat, …]` or `x-axis [title] min --> max`.
    XAxis {
        /// Title as written.
        title: Option<String>,
        /// Categories as written.
        cats: Option<Vec<String>>,
        /// Numeric range.
        range: Option<(f64, f64)>,
    },
    /// `y-axis [title] [min --> max]`.
    YAxis {
        /// Title as written.
        title: Option<String>,
        /// Range.
        range: Option<(f64, f64)>,
    },
    /// `bar` or `line`.
    Series {
        /// True for `bar`.
        bar: bool,
        /// The name, without quotes.
        name: Option<String>,
        /// The values.
        points: Vec<Pt>,
    },
}

fn range_text(r: (f64, f64)) -> String {
    format!("{} --> {}", num_text(r.0), num_text(r.1))
}

fn parse_range(s: &str) -> Option<(f64, f64)> {
    let (a, b) = s.split_once("-->")?;
    let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (f64::is_finite(a) && f64::is_finite(b)).then_some((a, b))
}

/// Splits a leading title (quoted, or one bare word) off `rest`.
fn split_title(rest: &str) -> (Option<String>, &str) {
    let rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix('"') {
        if let Some(end) = r.find('"') {
            return (Some(format!("\"{}\"", &r[..end])), r[end + 1..].trim_start());
        }
    }
    let word_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let word = &rest[..word_end];
    if !word.is_empty() && !word.starts_with('[') && word.parse::<f64>().is_err() {
        return (Some(word.to_owned()), rest[word_end..].trim_start());
    }
    (None, rest)
}

impl LineItem for XyItem {
    fn kind(&self) -> &'static str {
        match self {
            XyItem::Header { .. } => "header",
            XyItem::Title(_) => nk::TITLE,
            XyItem::XAxis { .. } => nk::X_AXIS,
            XyItem::YAxis { .. } => nk::Y_AXIS,
            XyItem::Series { .. } => nk::SERIES,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, XyItem::Header { .. })
    }
    fn label(&self) -> String {
        match self {
            XyItem::Title(t) => unquote(t).to_owned(),
            XyItem::XAxis { title, .. } | XyItem::YAxis { title, .. } => {
                title.as_deref().map_or(String::new(), |t| unquote(t).to_owned())
            }
            XyItem::Series { bar, name, .. } => name
                .clone()
                .unwrap_or_else(|| if *bar { "bar" } else { "line" }.to_owned()),
            XyItem::Header { .. } => String::new(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (XyItem::Header { horizontal, .. }, "horizontal") => {
                Some(PropValue::Bool(*horizontal))
            }
            (XyItem::Title(_) | XyItem::XAxis { .. } | XyItem::YAxis { .. }, "label") => {
                Some(PropValue::Str(self.label()))
            }
            (XyItem::Series { name, .. }, "label") => {
                Some(PropValue::Str(name.clone().unwrap_or_default()))
            }
            (XyItem::XAxis { cats, .. }, "categories") => Some(PropValue::Str(
                cats.as_ref().map_or(String::new(), |c| {
                    c.iter().map(|s| unquote(s)).collect::<Vec<_>>().join(", ")
                }),
            )),
            (XyItem::XAxis { range, .. } | XyItem::YAxis { range, .. }, "min") => {
                range.map(|r| PropValue::Num(r.0))
            }
            (XyItem::XAxis { range, .. } | XyItem::YAxis { range, .. }, "max") => {
                range.map(|r| PropValue::Num(r.1))
            }
            (XyItem::Series { bar, .. }, "type") => {
                Some(PropValue::Str(if *bar { "bar" } else { "line" }.to_owned()))
            }
            (XyItem::Series { points, .. }, "values") => Some(PropValue::Str(
                points.iter().map(|p| num_text(p.v)).collect::<Vec<_>>().join(", "),
            )),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let text = || as_text(v).unwrap_or_default().trim().to_owned();
        match (self, key) {
            (XyItem::Header { horizontal, .. }, "horizontal") => {
                *horizontal = matches!(v, PropValue::Bool(true));
                Ok(())
            }
            (XyItem::Title(t), "label") => {
                let s = text();
                if s.is_empty() || s.contains(['\n', '"']) {
                    return Err("a title needs text without quotes".to_owned());
                }
                *t = format!("\"{s}\"");
                Ok(())
            }
            (
                XyItem::XAxis { title, .. } | XyItem::YAxis { title, .. },
                "label",
            ) => {
                let s = text();
                if s.contains(['\n', '"']) {
                    return Err("a title cannot contain quotes".to_owned());
                }
                *title = (!s.is_empty()).then(|| format!("\"{s}\""));
                Ok(())
            }
            (XyItem::Series { name, .. }, "label") => {
                let s = text();
                if s.contains(['\n', '"']) {
                    return Err("a name cannot contain quotes".to_owned());
                }
                *name = (!s.is_empty()).then_some(s);
                Ok(())
            }
            (XyItem::XAxis { cats, range, .. }, "categories") => {
                let list: Vec<String> = split_top(&text())
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| quote_if_needed(unquote(&s)))
                    .collect();
                if list.is_empty() {
                    *cats = None;
                } else {
                    *cats = Some(list);
                    *range = None;
                }
                Ok(())
            }
            (XyItem::XAxis { range, cats, .. }, "min" | "max") => {
                let n = as_num(v).ok_or("the bound must be a number")?;
                let cur = range.unwrap_or((0.0, 10.0));
                *range = Some(if key == "min" { (n, cur.1) } else { (cur.0, n) });
                *cats = None;
                Ok(())
            }
            (XyItem::YAxis { range, .. }, "min" | "max") => {
                let n = as_num(v).ok_or("the bound must be a number")?;
                let cur = range.unwrap_or((0.0, 100.0));
                *range = Some(if key == "min" { (n, cur.1) } else { (cur.0, n) });
                Ok(())
            }
            (XyItem::Series { points, .. }, "values") => {
                let vals: Result<Vec<f64>, _> = split_top(&text())
                    .iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.parse::<f64>())
                    .collect();
                let vals = vals.map_err(|_| "values are numbers separated by commas")?;
                if vals.iter().any(|x| !x.is_finite()) {
                    return Err("values must be finite".to_owned());
                }
                *points = vals.into_iter().map(|v| Pt { v, label: None }).collect();
                Ok(())
            }
            (XyItem::Series { bar, .. }, "type") => {
                *bar = text() == "bar";
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            XyItem::Header { keyword, horizontal } => {
                if *horizontal {
                    format!("{keyword} horizontal")
                } else {
                    keyword.clone()
                }
            }
            XyItem::Title(t) => format!("title {t}"),
            XyItem::XAxis { title, cats, range } => {
                let mut s = "x-axis".to_owned();
                if let Some(t) = title {
                    s.push(' ');
                    s.push_str(t);
                }
                if let Some(c) = cats {
                    s.push_str(&format!(" [{}]", c.join(", ")));
                } else if let Some(r) = range {
                    s.push(' ');
                    s.push_str(&range_text(*r));
                }
                s
            }
            XyItem::YAxis { title, range } => {
                let mut s = "y-axis".to_owned();
                if let Some(t) = title {
                    s.push(' ');
                    s.push_str(t);
                }
                if let Some(r) = range {
                    s.push(' ');
                    s.push_str(&range_text(*r));
                }
                s
            }
            XyItem::Series { bar, name, points } => {
                let mut s = if *bar { "bar" } else { "line" }.to_owned();
                if let Some(n) = name {
                    s.push_str(&format!(" \"{n}\""));
                }
                let pts: Vec<String> = points
                    .iter()
                    .map(|p| match &p.label {
                        Some(l) => format!("{} \"{l}\"", num_text(p.v)),
                        None => num_text(p.v),
                    })
                    .collect();
                s.push_str(&format!(" [{}]", pts.join(", ")));
                s
            }
        }
    }
    fn parts(&self) -> Vec<PartInfo> {
        match self {
            XyItem::Series { points, .. } => points
                .iter()
                .map(|p| PartInfo {
                    kind: nk::POINT,
                    label: num_text(p.v),
                })
                .collect(),
            _ => Vec::new(),
        }
    }
    fn get_part(&self, k: usize, key: &str) -> Option<PropValue> {
        let XyItem::Series { points, .. } = self else {
            return None;
        };
        let p = points.get(k)?;
        match key {
            "value" => Some(PropValue::Num(p.v)),
            "label" => Some(PropValue::Str(p.label.clone().unwrap_or_default())),
            _ => None,
        }
    }
    fn set_part(&mut self, k: usize, key: &str, v: &PropValue) -> Result<(), String> {
        let XyItem::Series { points, .. } = self else {
            return Err("this property does not apply here".to_owned());
        };
        let p = points.get_mut(k).ok_or("no such value")?;
        match key {
            "value" => {
                p.v = as_num(v).ok_or("the value must be a number")?;
                Ok(())
            }
            "label" => {
                let s = as_text(v).unwrap_or_default().trim().to_owned();
                if s.contains(['"', '\n']) {
                    return Err("a label cannot contain quotes".to_owned());
                }
                p.label = (!s.is_empty()).then_some(s);
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn remove_part(&mut self, k: usize) -> Result<(), String> {
        let XyItem::Series { points, .. } = self else {
            return Err("this part cannot be removed".to_owned());
        };
        if k < points.len() {
            points.remove(k);
            Ok(())
        } else {
            Err("no such value".to_owned())
        }
    }
    fn add_part(&mut self, kind: &str, props: &[(String, PropValue)]) -> Result<bool, String> {
        let XyItem::Series { points, .. } = self else {
            return Ok(false);
        };
        if kind != nk::POINT {
            return Ok(false);
        }
        let v = props
            .iter()
            .find(|(k, _)| k == "value")
            .and_then(|(_, v)| as_num(v))
            .unwrap_or_else(|| points.last().map_or(0.0, |p| p.v));
        points.push(Pt { v, label: None });
        Ok(true)
    }
}

/// The XY chart grammar.
pub(crate) struct Xychart;

fn parse_points(inner: &str) -> Result<Vec<Pt>, String> {
    split_top(inner)
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|tok| {
            let (num, label) = match tok.find(char::is_whitespace) {
                Some(p) => (tok[..p].to_owned(), Some(tok[p..].trim())),
                None => (tok.clone(), None),
            };
            let v: f64 = num.parse().map_err(|_| format!("`{num}` is not a number."))?;
            if !v.is_finite() {
                return Err("values must be finite".to_owned());
            }
            let label = match label {
                Some(l) => {
                    let u = unquote(l);
                    if u.len() + 2 != l.len() {
                        return Err("a point label is written in double quotes.".to_owned());
                    }
                    Some(u.to_owned())
                }
                None => None,
            };
            Ok(Pt { v, label })
        })
        .collect()
}

fn parse_statement(line: &str) -> Result<XyItem, String> {
    let word_end = line.find(char::is_whitespace).unwrap_or(line.len());
    let (word, rest) = (&line[..word_end], line[word_end..].trim());
    match word {
        "title" => Ok(XyItem::Title(rest.to_owned())),
        "x-axis" | "y-axis" => {
            let (title, rest) = split_title(rest);
            let (cats, range) = if let Some(inner) = rest.strip_prefix('[') {
                let inner = inner.strip_suffix(']').ok_or("Expected `]`.")?;
                (
                    Some(split_top(inner).into_iter().filter(|s| !s.is_empty()).collect()),
                    None,
                )
            } else if rest.is_empty() {
                (None, None)
            } else {
                (
                    None,
                    Some(parse_range(rest).ok_or("Expected a range like `0 --> 100`.")?),
                )
            };
            if word == "x-axis" {
                Ok(XyItem::XAxis { title, cats, range })
            } else if cats.is_some() {
                Err("The y-axis takes a range, not categories.".to_owned())
            } else {
                Ok(XyItem::YAxis { title, range })
            }
        }
        "bar" | "line" => {
            let mut r = rest;
            let mut name = None;
            if let Some(q) = r.strip_prefix('"') {
                let end = q.find('"').ok_or("The series name is missing its closing quote.")?;
                name = Some(q[..end].to_owned());
                r = q[end + 1..].trim_start();
            }
            let inner = r
                .strip_prefix('[')
                .and_then(|x| x.strip_suffix(']'))
                .ok_or("Expected the values in brackets, like [1, 2, 3].")?;
            Ok(XyItem::Series {
                bar: word == "bar",
                name,
                points: parse_points(inner)?,
            })
        }
        _ => Err("Expected title, x-axis, y-axis, bar or line.".to_owned()),
    }
}

impl Grammar for Xychart {
    type Item = XyItem;

    fn id() -> &'static str {
        "xychart"
    }

    fn display_name() -> &'static str {
        "XY Chart"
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
        &["xychart", "xychart-beta"]
    }

    fn keywords() -> &'static [&'static str] {
        &["title", "x-axis", "y-axis", "line", "bar"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["xy", "bar chart", "line chart", "plot"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "xyChart",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::UNSPECIFIED
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/xyChart.html"
    }

    fn gallery_art(dark: bool) -> Option<alp_render::Scene> {
        Some(super::art::scene(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Sales revenue",
                source: "xychart-beta\n    title \"Sales Revenue\"\n    x-axis [jan, feb, mar, apr, may, jun]\n    y-axis \"Revenue (in $)\" 4000 --> 11000\n    bar [5000, 6000, 7500, 8200, 9500, 10500]\n    line [5000, 6000, 7500, 8200, 9500, 10500]\n",
            },
            alp_core::kind::Template {
                name: "Blank XY chart",
                source: "xychart-beta\n    x-axis [a, b, c]\n    y-axis 0 --> 10\n    bar [3, 5, 4]\n",
            },
        ]
    }

    fn palette() -> Palette {
        palette(vec![
            (
                "Series",
                vec![
                    item("bar", "Bar series", &["column", "histogram"], "bar [1, 2, 3]", nk::SERIES, vec![("type", PropValue::Str("bar".to_owned()))]),
                    item("line", "Line series", &["trend", "curve"], "line [1, 2, 3]", nk::SERIES, vec![("type", PropValue::Str("line".to_owned()))]),
                    item("point", "Value", &["point", "data", "column"], "one more value", nk::POINT, vec![]),
                ],
            ),
            (
                "Chart",
                vec![
                    item("title", "Title", &["heading"], "title \"Chart\"", nk::TITLE, vec![("label", PropValue::Str("Chart".to_owned()))]),
                    item("x_axis", "X axis", &["categories"], "x-axis [a, b, c]", nk::X_AXIS, vec![]),
                    item("y_axis", "Y axis", &["range"], "y-axis 0 --> 10", nk::Y_AXIS, vec![]),
                ],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section(
                    "Series",
                    &[nk::SERIES],
                    vec![
                        field("label", "Name", FieldType::Text),
                        field("values", "Values", FieldType::Text),
                        field("type", "Type", FieldType::Enum(vec![("bar".into(), "Bar".into()), ("line".into(), "Line".into())])),
                    ],
                ),
                section(
                    "Value",
                    &[nk::POINT],
                    vec![
                        field("value", "Value", FieldType::Text),
                        field("label", "Label", FieldType::Text),
                    ],
                ),
                section(
                    "X axis",
                    &[nk::X_AXIS],
                    vec![
                        field("label", "Title", FieldType::Text),
                        field("categories", "Categories", FieldType::Text),
                        field("min", "Min", FieldType::Text),
                        field("max", "Max", FieldType::Text),
                    ],
                ),
                section(
                    "Y axis",
                    &[nk::Y_AXIS],
                    vec![
                        field("label", "Title", FieldType::Text),
                        field("min", "Min", FieldType::Text),
                        field("max", "Max", FieldType::Text),
                    ],
                ),
                section("Title", &[nk::TITLE], vec![field("label", "Text", FieldType::Text)]),
                section("XY chart", &[], vec![field("horizontal", "Horizontal", FieldType::Bool)]),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<XyItem> {
        let mut it = line.split_whitespace();
        let kw = it.next()?;
        if !Self::header_keywords().contains(&kw) {
            return None;
        }
        let horizontal = match it.next() {
            None => false,
            Some("horizontal") => true,
            Some(_) => return None,
        };
        it.next().is_none().then(|| XyItem::Header {
            keyword: kw.to_owned(),
            horizontal,
        })
    }

    fn empty_header() -> XyItem {
        XyItem::Header {
            keyword: "xychart-beta".to_owned(),
            horizontal: false,
        }
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<XyItem>]) -> LineParse<XyItem> {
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
    ) -> Result<(XyItem, usize), String> {
        let has = |k: &str| doc.statements().any(|e| e.item.kind() == k);
        let n_cats = doc
            .statements()
            .find_map(|e| match &e.item {
                XyItem::XAxis { cats: Some(c), .. } => Some(c.len()),
                _ => None,
            })
            .unwrap_or(3);
        let mut it = match kind {
            nk::TITLE if has(nk::TITLE) => return Err("this chart already has a title".to_owned()),
            nk::X_AXIS if has(nk::X_AXIS) => return Err("this chart already has an x-axis".to_owned()),
            nk::Y_AXIS if has(nk::Y_AXIS) => return Err("this chart already has a y-axis".to_owned()),
            nk::TITLE => XyItem::Title("\"Chart\"".to_owned()),
            nk::X_AXIS => XyItem::XAxis {
                title: None,
                cats: Some((1..=n_cats).map(|i| format!("c{i}")).collect()),
                range: None,
            },
            nk::Y_AXIS => XyItem::YAxis {
                title: None,
                range: Some((0.0, 10.0)),
            },
            nk::SERIES => XyItem::Series {
                bar: true,
                name: None,
                points: (0..n_cats).map(|i| Pt { v: (i as f64 + 1.0) * 2.0, label: None }).collect(),
            },
            nk::POINT => return Err("select a series to add a value to it".to_owned()),
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, 0))
    }

    fn insert_index(doc: &LineModel<Self>, item: &XyItem, _parent: Option<usize>) -> usize {
        let after = |pred: &dyn Fn(&XyItem) -> bool| {
            doc.entries.iter().rposition(|e| pred(&e.item)).map(|i| i + 1)
        };
        match item {
            XyItem::Title(_) => 1,
            XyItem::XAxis { .. } => after(&|i| matches!(i, XyItem::Title(_) | XyItem::Header { .. })).unwrap_or(1),
            XyItem::YAxis { .. } => after(&|i| matches!(i, XyItem::Title(_) | XyItem::XAxis { .. } | XyItem::Header { .. })).unwrap_or(1),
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
        let Some((i, Some(_))) = doc.locate(id) else {
            return ElementBehaviour {
                drag: DragAxis::Locked,
                resize: ResizeEdges::NONE,
            };
        };
        let bar = matches!(doc.entries[i].item, XyItem::Series { bar: true, .. });
        ElementBehaviour {
            drag: DragAxis::Vertical,
            resize: if bar { ResizeEdges::N } else { ResizeEdges::NONE },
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

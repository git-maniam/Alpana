//! Data model for Quadrant Chart (`quadrantChart`, spec §12.11).

use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// Element kind identifiers.
pub mod nk {
    /// A plotted data point (`Name: [x, y]`).
    pub const POINT: &str = "point";
    /// A quadrant label (`quadrant-1`..`quadrant-4`).
    pub const QUADRANT_LABEL: &str = "quadrant_label";
    /// An axis endpoint label (`x-axis` / `y-axis`).
    pub const AXIS_LABEL: &str = "axis_label";
    /// The chart title (`title ...`).
    pub const TITLE: &str = "title";
}

/// An axis definition (`x-axis left --> right` or `y-axis bottom --> top`).
#[derive(Debug, Clone, PartialEq)]
pub struct AxisDef {
    /// Left (x) or bottom (y) label.
    pub first: String,
    /// Optional right (x) or top (y) label.
    pub second: Option<String>,
    /// Element id for the first label.
    pub first_id: ElementId,
    /// Element id for the second label (if present).
    pub second_id: Option<ElementId>,
    /// Full statement span (including leading/trailing line).
    pub stmt_span: Span,
    /// Span of the first label text in source.
    pub first_span: Span,
    /// Span of the second label text in source (if present).
    pub second_span: Option<Span>,
}

/// A quadrant label (`quadrant-1`..`quadrant-4`).
#[derive(Debug, Clone, PartialEq)]
pub struct QuadrantLabel {
    /// Quadrant number 1..=4.
    pub index: usize,
    /// Label text.
    pub text: String,
    /// Element id.
    pub id: ElementId,
    /// Full statement span.
    pub stmt_span: Span,
    /// Span of the label text.
    pub text_span: Span,
}

/// A chart title (`title ...`).
#[derive(Debug, Clone, PartialEq)]
pub struct TitleDef {
    /// Title text.
    pub text: String,
    /// Element id.
    pub id: ElementId,
    /// Full statement span.
    pub stmt_span: Span,
    /// Span of the title text.
    pub text_span: Span,
}

/// A plotted data point (`Name: [x, y] ...`).
#[derive(Debug, Clone, PartialEq)]
pub struct PointDef {
    /// Element id.
    pub id: ElementId,
    /// Point display name.
    pub name: String,
    /// Whether the name was quoted in source.
    pub quoted: bool,
    /// Optional `:::className`.
    pub class_name: Option<String>,
    /// Normalized X coordinate in `0.0..=1.0`.
    pub x: f64,
    /// Normalized Y coordinate in `0.0..=1.0`.
    pub y: f64,
    /// Optional point radius override (`radius: N`).
    pub radius: Option<f64>,
    /// Optional fill color override (`color: #hex`).
    pub color: Option<String>,
    /// Optional stroke color override (`stroke-color: #hex`).
    pub stroke_color: Option<String>,
    /// Optional stroke width override (`stroke-width: Npx`).
    pub stroke_width: Option<String>,
    /// Full statement span.
    pub stmt_span: Span,
    /// Span of the name (including quotes if any).
    pub name_span: Span,
    /// Span of the `[x, y]` coordinate bracket.
    pub coords_span: Span,
    /// Span of the trailing style attributes (after `]`), if any.
    pub style_span: Option<Span>,
}

/// A `classDef name attr: val, ...` statement.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassDef {
    /// Class name.
    pub name: String,
    /// Optional radius.
    pub radius: Option<f64>,
    /// Optional fill color.
    pub color: Option<String>,
    /// Optional stroke color.
    pub stroke_color: Option<String>,
    /// Optional stroke width.
    pub stroke_width: Option<String>,
    /// Raw attributes string for lossless serialization.
    pub raw_attrs: String,
    /// Full statement span.
    pub stmt_span: Span,
}

/// The Quadrant Chart semantic model.
#[derive(Debug, Clone, PartialEq)]
pub struct QuadrantChart {
    /// Header keyword as written (usually `"quadrantChart"`).
    pub header: String,
    /// Header statement span.
    pub header_span: Span,
    /// Optional chart title.
    pub title: Option<TitleDef>,
    /// Optional X-axis definition.
    pub x_axis: Option<AxisDef>,
    /// Optional Y-axis definition.
    pub y_axis: Option<AxisDef>,
    /// Quadrant labels `quadrant-1`..`quadrant-4` (indices 0..4).
    pub quadrants: [Option<QuadrantLabel>; 4],
    /// Plotted points in source order.
    pub points: Vec<PointDef>,
    /// `classDef` definitions in source order.
    pub class_defs: Vec<ClassDef>,
    /// Effective config values read at parse time.
    pub chart_width: f64,
    /// Effective chart height.
    pub chart_height: f64,
    /// Default point radius from config.
    pub default_point_radius: f64,
    /// Next element id counter.
    next_id: u64,
    /// Cached span map for `DiagramModel::source_spans`.
    pub span_map: SpanMap,
}

impl QuadrantChart {
    /// Creates an empty `QuadrantChart`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            header: "quadrantChart".to_owned(),
            header_span: 0..0,
            title: None,
            x_axis: None,
            y_axis: None,
            quadrants: [None, None, None, None],
            points: Vec::new(),
            class_defs: Vec::new(),
            chart_width: 500.0,
            chart_height: 500.0,
            default_point_radius: 5.0,
            next_id: 1,
            span_map: SpanMap::default(),
        }
    }

    /// Allocates a fresh `ElementId`.
    pub fn alloc_id(&mut self) -> ElementId {
        let id = ElementId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Assigns deterministic `ElementId`s to all elements after parsing.
    pub fn assign_ids(&mut self) {
        self.next_id = 1;
        if let Some(t) = &mut self.title {
            t.id = ElementId(self.next_id);
            self.next_id += 1;
        }
        if let Some(ax) = &mut self.x_axis {
            ax.first_id = ElementId(self.next_id);
            self.next_id += 1;
            if ax.second.is_some() {
                ax.second_id = Some(ElementId(self.next_id));
                self.next_id += 1;
            }
        }
        if let Some(ay) = &mut self.y_axis {
            ay.first_id = ElementId(self.next_id);
            self.next_id += 1;
            if ay.second.is_some() {
                ay.second_id = Some(ElementId(self.next_id));
                self.next_id += 1;
            }
        }
        for ql in self.quadrants.iter_mut().flatten() {
            ql.id = ElementId(self.next_id);
            self.next_id += 1;
        }
        for p in &mut self.points {
            p.id = ElementId(self.next_id);
            self.next_id += 1;
        }
        self.rebuild_span_map();
    }

    /// Rebuilds `span_map` from current element spans.
    pub fn rebuild_span_map(&mut self) {
        let mut spans = HashMap::new();
        if let Some(t) = &self.title {
            spans.insert(t.id, t.stmt_span.clone());
        }
        if let Some(ax) = &self.x_axis {
            spans.insert(ax.first_id, ax.stmt_span.clone());
            if let Some(sid) = ax.second_id {
                spans.insert(sid, ax.stmt_span.clone());
            }
        }
        if let Some(ay) = &self.y_axis {
            spans.insert(ay.first_id, ay.stmt_span.clone());
            if let Some(sid) = ay.second_id {
                spans.insert(sid, ay.stmt_span.clone());
            }
        }
        for ql in self.quadrants.iter().flatten() {
            spans.insert(ql.id, ql.stmt_span.clone());
        }
        for p in &self.points {
            spans.insert(p.id, p.stmt_span.clone());
        }
        self.span_map = SpanMap { spans };
    }

    /// Looks up a `classDef` by name.
    pub fn class_def(&self, name: &str) -> Option<&ClassDef> {
        self.class_defs.iter().find(|c| c.name == name)
    }

    /// Identifies what kind of element `id` refers to.
    pub fn locate(&self, id: ElementId) -> Option<Located> {
        if let Some(t) = &self.title {
            if t.id == id {
                return Some(Located::Title);
            }
        }
        if let Some(ax) = &self.x_axis {
            if ax.first_id == id {
                return Some(Located::XFirst);
            }
            if ax.second_id == Some(id) {
                return Some(Located::XSecond);
            }
        }
        if let Some(ay) = &self.y_axis {
            if ay.first_id == id {
                return Some(Located::YFirst);
            }
            if ay.second_id == Some(id) {
                return Some(Located::YSecond);
            }
        }
        for (i, q) in self.quadrants.iter().enumerate() {
            if let Some(ql) = q {
                if ql.id == id {
                    return Some(Located::Quadrant(i));
                }
            }
        }
        if let Some(idx) = self.points.iter().position(|p| p.id == id) {
            return Some(Located::Point(idx));
        }
        None
    }

    /// Resolved radius of a point (direct > classDef > config default).
    pub fn effective_radius(&self, p: &PointDef) -> f64 {
        p.radius
            .or_else(|| {
                p.class_name
                    .as_deref()
                    .and_then(|c| self.class_def(c))
                    .and_then(|cd| cd.radius)
            })
            .unwrap_or(self.default_point_radius)
    }

    /// Resolved fill color string of a point (direct > classDef).
    pub fn effective_color<'a>(&'a self, p: &'a PointDef) -> Option<&'a str> {
        p.color.as_deref().or_else(|| {
            p.class_name
                .as_deref()
                .and_then(|c| self.class_def(c))
                .and_then(|cd| cd.color.as_deref())
        })
    }

    /// Resolved stroke color string of a point (direct > classDef).
    pub fn effective_stroke_color<'a>(&'a self, p: &'a PointDef) -> Option<&'a str> {
        p.stroke_color.as_deref().or_else(|| {
            p.class_name
                .as_deref()
                .and_then(|c| self.class_def(c))
                .and_then(|cd| cd.stroke_color.as_deref())
        })
    }

    /// Resolved stroke width of a point in px (direct > classDef).
    pub fn effective_stroke_width(&self, p: &PointDef) -> Option<f64> {
        let raw = p.stroke_width.as_deref().or_else(|| {
            p.class_name
                .as_deref()
                .and_then(|c| self.class_def(c))
                .and_then(|cd| cd.stroke_width.as_deref())
        })?;
        raw.trim().trim_end_matches("px").trim().parse::<f64>().ok()
    }
}

impl Default for QuadrantChart {
    fn default() -> Self {
        Self::new()
    }
}

/// Which element an `ElementId` refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Located {
    Title,
    XFirst,
    XSecond,
    YFirst,
    YSecond,
    Quadrant(usize),
    Point(usize),
}

impl DiagramModel for QuadrantChart {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("quadrant")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out = Vec::new();
        let mut ord = 0u32;
        if let Some(t) = &self.title {
            out.push(ElementRef {
                id: t.id,
                kind: ElementKind::new(nk::TITLE),
                mermaid_id: Some("title".to_owned()),
                label: t.text.clone(),
                layout_key: "title".to_owned(),
                parent: None,
                ends: None,
                ordinal: ord,
                is_container: false,
            });
            ord += 1;
        }
        if let Some(ax) = &self.x_axis {
            out.push(ElementRef {
                id: ax.first_id,
                kind: ElementKind::new(nk::AXIS_LABEL),
                mermaid_id: Some("x-axis-left".to_owned()),
                label: ax.first.clone(),
                layout_key: "x-axis-left".to_owned(),
                parent: None,
                ends: None,
                ordinal: ord,
                is_container: false,
            });
            ord += 1;
            if let (Some(sid), Some(sec)) = (ax.second_id, &ax.second) {
                out.push(ElementRef {
                    id: sid,
                    kind: ElementKind::new(nk::AXIS_LABEL),
                    mermaid_id: Some("x-axis-right".to_owned()),
                    label: sec.clone(),
                    layout_key: "x-axis-right".to_owned(),
                    parent: None,
                    ends: None,
                    ordinal: ord,
                    is_container: false,
                });
                ord += 1;
            }
        }
        if let Some(ay) = &self.y_axis {
            out.push(ElementRef {
                id: ay.first_id,
                kind: ElementKind::new(nk::AXIS_LABEL),
                mermaid_id: Some("y-axis-bottom".to_owned()),
                label: ay.first.clone(),
                layout_key: "y-axis-bottom".to_owned(),
                parent: None,
                ends: None,
                ordinal: ord,
                is_container: false,
            });
            ord += 1;
            if let (Some(sid), Some(sec)) = (ay.second_id, &ay.second) {
                out.push(ElementRef {
                    id: sid,
                    kind: ElementKind::new(nk::AXIS_LABEL),
                    mermaid_id: Some("y-axis-top".to_owned()),
                    label: sec.clone(),
                    layout_key: "y-axis-top".to_owned(),
                    parent: None,
                    ends: None,
                    ordinal: ord,
                    is_container: false,
                });
                ord += 1;
            }
        }
        for (i, q) in self.quadrants.iter().enumerate() {
            if let Some(ql) = q {
                let key = format!("quadrant-{}", i + 1);
                out.push(ElementRef {
                    id: ql.id,
                    kind: ElementKind::new(nk::QUADRANT_LABEL),
                    mermaid_id: Some(key.clone()),
                    label: ql.text.clone(),
                    layout_key: key,
                    parent: None,
                    ends: None,
                    ordinal: ord,
                    is_container: false,
                });
                ord += 1;
            }
        }
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (p_ord, p) in self.points.iter().enumerate() {
            let occ = counts.entry(p.name.as_str()).or_insert(0);
            let layout_key = format!("point:{}#{}", p.name, *occ);
            *occ += 1;
            out.push(ElementRef {
                id: p.id,
                kind: ElementKind::new(nk::POINT),
                mermaid_id: None,
                label: p.name.clone(),
                layout_key,
                parent: None,
                ends: None,
                ordinal: p_ord as u32,
                is_container: false,
            });
        }
        let _ = ord;
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        match self.locate(id)? {
            Located::Title => match key {
                "label" => self.title.as_ref().map(|t| PropValue::Str(t.text.clone())),
                _ => None,
            },
            Located::XFirst => match key {
                "label" => self.x_axis.as_ref().map(|a| PropValue::Str(a.first.clone())),
                _ => None,
            },
            Located::XSecond => match key {
                "label" => self
                    .x_axis
                    .as_ref()
                    .and_then(|a| a.second.as_ref())
                    .map(|s| PropValue::Str(s.clone())),
                _ => None,
            },
            Located::YFirst => match key {
                "label" => self.y_axis.as_ref().map(|a| PropValue::Str(a.first.clone())),
                _ => None,
            },
            Located::YSecond => match key {
                "label" => self
                    .y_axis
                    .as_ref()
                    .and_then(|a| a.second.as_ref())
                    .map(|s| PropValue::Str(s.clone())),
                _ => None,
            },
            Located::Quadrant(i) => match key {
                "label" => self.quadrants[i]
                    .as_ref()
                    .map(|q| PropValue::Str(q.text.clone())),
                _ => None,
            },
            Located::Point(idx) => {
                let p = &self.points[idx];
                match key {
                    "label" => Some(PropValue::Str(p.name.clone())),
                    "x" => Some(PropValue::Num(p.x)),
                    "y" => Some(PropValue::Num(p.y)),
                    "radius" => Some(PropValue::Int(self.effective_radius(p).round() as i64)),
                    "color" => Some(PropValue::Str(p.color.clone().unwrap_or_default())),
                    "stroke_color" => {
                        Some(PropValue::Str(p.stroke_color.clone().unwrap_or_default()))
                    }
                    "stroke_width" => {
                        Some(PropValue::Str(p.stroke_width.clone().unwrap_or_default()))
                    }
                    "class" => Some(PropValue::Str(p.class_name.clone().unwrap_or_default())),
                    _ => None,
                }
            }
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "title" => Some(PropValue::Str(
                self.title.as_ref().map_or(String::new(), |t| t.text.clone()),
            )),
            "x_axis_left" => Some(PropValue::Str(
                self.x_axis.as_ref().map_or(String::new(), |a| a.first.clone()),
            )),
            "x_axis_right" => Some(PropValue::Str(
                self.x_axis
                    .as_ref()
                    .and_then(|a| a.second.clone())
                    .unwrap_or_default(),
            )),
            "y_axis_bottom" => Some(PropValue::Str(
                self.y_axis.as_ref().map_or(String::new(), |a| a.first.clone()),
            )),
            "y_axis_top" => Some(PropValue::Str(
                self.y_axis
                    .as_ref()
                    .and_then(|a| a.second.clone())
                    .unwrap_or_default(),
            )),
            "quadrant_1" => Some(PropValue::Str(
                self.quadrants[0]
                    .as_ref()
                    .map_or(String::new(), |q| q.text.clone()),
            )),
            "quadrant_2" => Some(PropValue::Str(
                self.quadrants[1]
                    .as_ref()
                    .map_or(String::new(), |q| q.text.clone()),
            )),
            "quadrant_3" => Some(PropValue::Str(
                self.quadrants[2]
                    .as_ref()
                    .map_or(String::new(), |q| q.text.clone()),
            )),
            "quadrant_4" => Some(PropValue::Str(
                self.quadrants[3]
                    .as_ref()
                    .map_or(String::new(), |q| q.text.clone()),
            )),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        if let Some(t) = &mut self.title {
            if let Some(&id) = map.get(&t.id) {
                t.id = id;
            }
        }
        if let Some(ax) = &mut self.x_axis {
            if let Some(&id) = map.get(&ax.first_id) {
                ax.first_id = id;
            }
            if let Some(sid) = ax.second_id {
                if let Some(&id) = map.get(&sid) {
                    ax.second_id = Some(id);
                }
            }
        }
        if let Some(ay) = &mut self.y_axis {
            if let Some(&id) = map.get(&ay.first_id) {
                ay.first_id = id;
            }
            if let Some(sid) = ay.second_id {
                if let Some(&id) = map.get(&sid) {
                    ay.second_id = Some(id);
                }
            }
        }
        for q in self.quadrants.iter_mut().flatten() {
            if let Some(&id) = map.get(&q.id) {
                q.id = id;
            }
        }
        for p in &mut self.points {
            if let Some(&id) = map.get(&p.id) {
                p.id = id;
            }
        }
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)?;
        self.rebuild_span_map();
        Ok(())
    }
}

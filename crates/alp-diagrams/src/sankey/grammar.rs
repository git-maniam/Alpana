//! Statements of a Sankey diagram: CSV rows `source,target,value`.

use crate::linedoc::ui::{as_num, as_text, field, item, num_text, palette, section};
use crate::linedoc::{Entry, Grammar, LineItem, LineModel, LineParse, PartInfo};
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::schema::{FieldType, InspectorSchema, Palette};
use alp_core::{EditingParadigm, ElementId, GalleryCategory, Since, SyntaxStatus};
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};

/// Element kinds.
pub(super) mod nk {
    /// A flow row.
    pub const LINK: &str = "link";
    /// A node (an end of a row; a name shared by several rows is several parts).
    pub const NODE: &str = "node";
}

/// A statement of a Sankey diagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SankeyItem {
    /// `sankey` or `sankey-beta`.
    Header(String),
    /// `source,target,value`.
    Link {
        /// Source node name.
        source: String,
        /// Target node name.
        target: String,
        /// Flow size.
        value: f64,
    },
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) || s != s.trim() {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Splits one CSV record (RFC 4180 quoting, `""` for a quote).
fn parse_csv(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    let mut was_quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = false;
                }
            }
            '"' if cur.trim().is_empty() && !was_quoted => {
                cur.clear();
                quoted = true;
                was_quoted = true;
            }
            ',' if !quoted => {
                out.push(if was_quoted { cur.clone() } else { cur.trim().to_owned() });
                cur.clear();
                was_quoted = false;
            }
            _ => cur.push(c),
        }
    }
    if quoted {
        return Err("A quoted field is missing its closing quote.".to_owned());
    }
    out.push(if was_quoted { cur } else { cur.trim().to_owned() });
    Ok(out)
}

impl LineItem for SankeyItem {
    fn kind(&self) -> &'static str {
        match self {
            SankeyItem::Header(_) => "header",
            SankeyItem::Link { .. } => nk::LINK,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, SankeyItem::Header(_))
    }
    fn label(&self) -> String {
        match self {
            SankeyItem::Link { source, target, .. } => format!("{source} → {target}"),
            SankeyItem::Header(_) => String::new(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (SankeyItem::Link { source, .. }, "source") => Some(PropValue::Str(source.clone())),
            (SankeyItem::Link { target, .. }, "target") => Some(PropValue::Str(target.clone())),
            (SankeyItem::Link { value, .. }, "value") => Some(PropValue::Num(*value)),
            (SankeyItem::Link { .. }, "label") => Some(PropValue::Str(self.label())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let SankeyItem::Link { source, target, value } = self else {
            return Err("this property does not apply here".to_owned());
        };
        match key {
            // The label of a flow reads `From → To`; editing it re-points this row only.
            "label" => {
                let t = as_text(v).unwrap_or_default();
                let (a, b) = t
                    .split_once('→')
                    .or_else(|| t.split_once("-->"))
                    .or_else(|| t.split_once("->"))
                    .ok_or("write the flow as `From → To`")?;
                let (a, b) = (a.trim(), b.trim());
                if a.is_empty() || b.is_empty() || t.contains('\n') {
                    return Err("a flow needs two one-line node names".to_owned());
                }
                *source = a.to_owned();
                *target = b.to_owned();
                Ok(())
            }
            "source" | "target" => {
                let s = as_text(v).unwrap_or_default().trim().to_owned();
                if s.is_empty() || s.contains('\n') {
                    return Err("a node needs a one-line name".to_owned());
                }
                if key == "source" { *source = s } else { *target = s }
                Ok(())
            }
            "value" => {
                let n = as_num(v).ok_or("the value must be a number")?;
                if n < 0.0 {
                    return Err("a flow cannot be negative".to_owned());
                }
                *value = n;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            SankeyItem::Header(h) => h.clone(),
            SankeyItem::Link { source, target, value } => {
                format!("{},{},{}", csv_field(source), csv_field(target), num_text(*value))
            }
        }
    }
    fn parts(&self) -> Vec<PartInfo> {
        match self {
            SankeyItem::Link { source, target, .. } => vec![
                PartInfo { kind: nk::NODE, label: source.clone() },
                PartInfo { kind: nk::NODE, label: target.clone() },
            ],
            SankeyItem::Header(_) => Vec::new(),
        }
    }
    fn get_part(&self, k: usize, key: &str) -> Option<PropValue> {
        let SankeyItem::Link { source, target, .. } = self else { return None };
        match (k, key) {
            (0, "label") => Some(PropValue::Str(source.clone())),
            (1, "label") => Some(PropValue::Str(target.clone())),
            _ => None,
        }
    }
    fn set_part(&mut self, k: usize, key: &str, v: &PropValue) -> Result<(), String> {
        if key != "label" {
            return Err("this property does not apply here".to_owned());
        }
        self.set(if k == 0 { "source" } else { "target" }, v)
    }
}

/// The Sankey grammar.
pub(crate) struct Sankey;

impl Grammar for Sankey {
    type Item = SankeyItem;

    fn id() -> &'static str {
        "sankey"
    }

    fn display_name() -> &'static str {
        "Sankey"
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
        &["sankey", "sankey-beta"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["flow", "flows"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "sankey",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(10, 3, 0)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/sankey.html"
    }

    fn gallery_art(dark: bool) -> Option<alp_render::Scene> {
        Some(super::art::scene(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Energy flows",
                source: "sankey\n\nCoal,Electricity,60\nGas,Electricity,40\nElectricity,Homes,70\nElectricity,Industry,25\nElectricity,Losses,5\n",
            },
            alp_core::kind::Template {
                name: "Blank Sankey",
                source: "sankey\n\nSource,Target,10\n",
            },
        ]
    }

    fn palette() -> Palette {
        palette(vec![(
            "Flows",
            vec![item(
                "link",
                "Flow",
                &["link", "ribbon", "stream", "connection"],
                "Source,Target,10",
                nk::LINK,
                vec![],
            )],
        )])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section(
                    "Flow",
                    &[nk::LINK],
                    vec![
                        field("source", "From", FieldType::Text),
                        field("target", "To", FieldType::Text),
                        field("value", "Value", FieldType::Text),
                    ],
                ),
                section(
                    "Node",
                    &[nk::NODE],
                    vec![field("label", "Name", FieldType::Text)],
                ),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<SankeyItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| SankeyItem::Header(line.to_owned()))
    }

    fn empty_header() -> SankeyItem {
        SankeyItem::Header("sankey".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<SankeyItem>]) -> LineParse<SankeyItem> {
        let f = match parse_csv(line) {
            Ok(f) => f,
            Err(e) => return LineParse::Error(e),
        };
        if f.len() != 3 {
            return LineParse::Error("Expected three columns: source,target,value.".to_owned());
        }
        let Ok(value) = f[2].parse::<f64>() else {
            return LineParse::Error(format!("`{}` is not a number.", f[2]));
        };
        if !value.is_finite() || value < 0.0 {
            return LineParse::Error("The value must be zero or positive.".to_owned());
        }
        if f[0].is_empty() || f[1].is_empty() {
            return LineParse::Error("A node needs a name.".to_owned());
        }
        LineParse::Item(SankeyItem::Link {
            source: f[0].clone(),
            target: f[1].clone(),
            value,
        })
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        _doc: &LineModel<Self>,
        _parent: Option<usize>,
    ) -> Result<(SankeyItem, usize), String> {
        if kind != nk::LINK {
            return Err("unknown element".to_owned());
        }
        let mut it = SankeyItem::Link {
            source: "Source".to_owned(),
            target: "Target".to_owned(),
            value: 10.0,
        };
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, 0))
    }

    fn connect(
        doc: &LineModel<Self>,
        from: (usize, Option<usize>),
        to: (usize, Option<usize>),
        props: &[(String, PropValue)],
    ) -> Result<(SankeyItem, usize), String> {
        let name = |(i, p): (usize, Option<usize>)| -> Option<String> {
            match p {
                Some(k) => doc.entries[i].item.get_part(k, "label").and_then(|v| as_text(&v)),
                None => None,
            }
        };
        let (s, t) = (name(from).ok_or("start from a node")?, name(to).ok_or("end on a node")?);
        if s == t {
            return Err("a flow needs two different nodes".to_owned());
        }
        let mut it = SankeyItem::Link { source: s, target: t, value: 10.0 };
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, 0))
    }

    fn set_part_hook(
        doc: &mut LineModel<Self>,
        entry: usize,
        part: usize,
        key: &str,
        value: &PropValue,
    ) -> Option<Result<(), String>> {
        if key != "label" {
            return None;
        }
        let old = doc.entries[entry].item.get_part(part, "label").and_then(|v| as_text(&v))?;
        let new = as_text(value)?.trim().to_owned();
        if new.is_empty() || new.contains('\n') {
            return Some(Err("a node needs a one-line name".to_owned()));
        }
        for e in &mut doc.entries {
            if let SankeyItem::Link { source, target, .. } = &mut e.item {
                if *source == old {
                    source.clone_from(&new);
                }
                if *target == old {
                    target.clone_from(&new);
                }
            }
        }
        Some(Ok(()))
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        for e in doc.statements() {
            if let SankeyItem::Link { source, target, .. } = &e.item {
                if source == target {
                    return Err("a flow needs two different nodes".to_owned());
                }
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
        let is_link = matches!(doc.locate(id), Some((_, None)));
        ElementBehaviour {
            drag: DragAxis::Locked,
            resize: if is_link { ResizeEdges::N | ResizeEdges::S } else { ResizeEdges::NONE },
        }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        super::scene::placement_command(doc, geometry, moved)
    }

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        // A flow dropped on a node starts there.
        let ModelCommand::AddElement { kind, id_hint, props, .. } = cmd else { return None };
        let hit = doc.entries.iter().skip(1).find_map(|e| {
            e.parts
                .iter()
                .enumerate()
                .find(|(_, p)| geometry.rects.get(p).is_some_and(|r| r.contains(at)))
                .and_then(|(k, _)| e.item.get_part(k, "label"))
        })?;
        let mut props = props.clone();
        props.push(("source".to_owned(), hit));
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props,
            parent: None,
        })
    }
}

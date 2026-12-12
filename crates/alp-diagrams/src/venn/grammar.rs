//! Statements of a Venn diagram: sets, unions, text nodes and styles.

use crate::linedoc::ui::{as_num, as_text, field, item, num_text, palette, section, unquote};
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
    /// `title`.
    pub const TITLE: &str = "title";
    /// `set`.
    pub const SET: &str = "set";
    /// `union`.
    pub const UNION: &str = "union";
    /// `text`.
    pub const TEXT: &str = "text";
}

/// A statement of a Venn diagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum VennItem {
    /// `venn-beta`.
    Header(String),
    /// `title text` (as written).
    Title(String),
    /// `set A["Alpha"]:20`.
    Set {
        /// Identifier.
        id: String,
        /// Label (without quotes).
        label: Option<String>,
        /// Relative size.
        size: Option<f64>,
    },
    /// `union A,B["AB"]:3`.
    Union {
        /// The sets it overlaps.
        ids: Vec<String>,
        /// Label (without quotes).
        label: Option<String>,
        /// Relative size.
        size: Option<f64>,
    },
    /// `text A1["React"]`, under a set or union.
    Text {
        /// Identifier.
        id: String,
        /// Label (without quotes).
        label: Option<String>,
    },
    /// `style A fill:#f00` (kept as written).
    Style(String),
}

fn tail(label: &Option<String>, size: &Option<f64>) -> String {
    let mut s = String::new();
    if let Some(l) = label {
        s.push_str(&format!("[\"{l}\"]"));
    }
    if let Some(z) = size {
        s.push_str(&format!(":{}", num_text(*z)));
    }
    s
}

impl LineItem for VennItem {
    fn kind(&self) -> &'static str {
        match self {
            VennItem::Header(_) => "header",
            VennItem::Title(_) => nk::TITLE,
            VennItem::Set { .. } => nk::SET,
            VennItem::Union { .. } => nk::UNION,
            VennItem::Text { .. } => nk::TEXT,
            VennItem::Style(_) => "raw",
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, VennItem::Header(_))
    }
    fn label(&self) -> String {
        match self {
            VennItem::Title(t) => unquote(t).to_owned(),
            VennItem::Set { id, label, .. } | VennItem::Text { id, label } => {
                label.clone().unwrap_or_else(|| id.clone())
            }
            VennItem::Union { ids, label, .. } => label.clone().unwrap_or_else(|| ids.join(" ∩ ")),
            _ => String::new(),
        }
    }
    fn mermaid_id(&self) -> Option<String> {
        match self {
            VennItem::Set { id, .. } | VennItem::Text { id, .. } => Some(id.clone()),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (VennItem::Title(_) | VennItem::Set { .. } | VennItem::Union { .. } | VennItem::Text { .. }, "label") => {
                Some(PropValue::Str(self.label()))
            }
            (VennItem::Set { size, .. } | VennItem::Union { size, .. }, "size") => {
                size.map(PropValue::Num)
            }
            (VennItem::Set { id, .. } | VennItem::Text { id, .. }, "id") => Some(PropValue::Str(id.clone())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let text = || as_text(v).unwrap_or_default().trim().to_owned();
        match (self, key) {
            (VennItem::Title(t), "label") => {
                let s = text();
                if s.is_empty() || s.contains('\n') {
                    return Err("a title needs one line of text".to_owned());
                }
                *t = s;
                Ok(())
            }
            (
                VennItem::Set { label, .. } | VennItem::Union { label, .. } | VennItem::Text { label, .. },
                "label",
            ) => {
                let s = text();
                if s.contains(['"', '\n', '[', ']']) {
                    return Err("a label cannot contain quotes, brackets or line breaks".to_owned());
                }
                *label = (!s.is_empty()).then_some(s);
                Ok(())
            }
            (VennItem::Set { size, .. } | VennItem::Union { size, .. }, "size") => {
                *size = match v {
                    PropValue::None => None,
                    PropValue::Str(s) if s.trim().is_empty() => None,
                    _ => {
                        let n = as_num(v).ok_or("the size must be a number")?;
                        if n <= 0.0 {
                            return Err("the size must be positive".to_owned());
                        }
                        Some(n)
                    }
                };
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            VennItem::Header(h) => h.clone(),
            VennItem::Title(t) => format!("title {t}"),
            VennItem::Set { id, label, size } => format!("set {id}{}", tail(label, size)),
            VennItem::Union { ids, label, size } => format!("union {}{}", ids.join(","), tail(label, size)),
            VennItem::Text { id, label } => format!("text {id}{}", tail(label, &None)),
            VennItem::Style(s) => s.clone(),
        }
    }
}

/// The Venn grammar.
pub(crate) struct Venn;

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// `["Label"]:size` after the identifiers.
fn parse_tail(rest: &str) -> Result<(Option<String>, Option<f64>), String> {
    let mut r = rest.trim();
    let mut label = None;
    if let Some(inner) = r.strip_prefix('[') {
        let end = inner.find(']').ok_or("Expected `]`.")?;
        label = Some(unquote(inner[..end].trim()).to_owned());
        r = inner[end + 1..].trim();
    }
    let size = if let Some(z) = r.strip_prefix(':') {
        let n: f64 = z.trim().parse().map_err(|_| format!("`{}` is not a number.", z.trim()))?;
        if !n.is_finite() || n <= 0.0 {
            return Err("The size must be positive.".to_owned());
        }
        r = "";
        Some(n)
    } else {
        None
    };
    if !r.is_empty() {
        return Err(format!("Unexpected `{r}`."));
    }
    Ok((label, size))
}

fn parse_statement(line: &str) -> Result<VennItem, String> {
    let word_end = line.find(char::is_whitespace).unwrap_or(line.len());
    let (word, rest) = (&line[..word_end], line[word_end..].trim());
    match word {
        "title" => Ok(VennItem::Title(rest.to_owned())),
        "style" => Ok(VennItem::Style(line.to_owned())),
        "set" | "union" | "text" => {
            let ids_end = rest.find(['[', ':']).unwrap_or(rest.len());
            let ids: Vec<String> = rest[..ids_end].split(',').map(|s| s.trim().to_owned()).collect();
            if ids.iter().any(|i| !is_id(i)) {
                return Err("Expected identifiers (letters, digits, `_`, `-`).".to_owned());
            }
            let (label, size) = parse_tail(&rest[ids_end..])?;
            match word {
                "set" if ids.len() == 1 => Ok(VennItem::Set { id: ids[0].clone(), label, size }),
                "text" if ids.len() == 1 && size.is_none() => Ok(VennItem::Text { id: ids[0].clone(), label }),
                "union" if ids.len() >= 2 => Ok(VennItem::Union { ids, label, size }),
                "union" => Err("A union needs at least two sets.".to_owned()),
                _ => Err(format!("Unexpected arguments for `{word}`.")),
            }
        }
        _ => Err("Expected title, set, union, text or style.".to_owned()),
    }
}

impl Grammar for Venn {
    type Item = VennItem;

    fn id() -> &'static str {
        "venn"
    }

    fn display_name() -> &'static str {
        "Venn"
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
        &["venn-beta"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["sets", "overlap", "intersection"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "venn",
            theme: "redux-color",
            look: "neo",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(11, 12, 3)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/venn.html"
    }

    fn gallery_art(dark: bool) -> Option<alp_render::Scene> {
        Some(super::art::scene(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Good feature",
                source: "venn-beta\n    title What makes a good feature\n    set Desirable\n    set Feasible\n    set Viable\n    union Desirable,Feasible[\"Buildable\"]\n    union Feasible,Viable[\"Sustainable\"]\n    union Desirable,Viable[\"Marketable\"]\n    union Desirable,Feasible,Viable[\"Ship it\"]\n",
            },
            alp_core::kind::Template {
                name: "Blank Venn",
                source: "venn-beta\n    set A[\"Alpha\"]\n    set B[\"Beta\"]\n    union A,B[\"Both\"]\n",
            },
        ]
    }

    fn palette() -> Palette {
        palette(vec![(
            "Venn",
            vec![
                item("set", "Set", &["circle", "group"], "set A[\"Alpha\"]", nk::SET, vec![]),
                item("union", "Overlap", &["union", "intersection"], "union A,B[\"Both\"]", nk::UNION, vec![]),
                item("text", "Text", &["item", "note"], "text A1[\"Item\"]", nk::TEXT, vec![]),
                item("title", "Title", &["heading"], "title Venn", nk::TITLE, vec![("label", PropValue::Str("Venn".to_owned()))]),
            ],
        )])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section(
                    "Set",
                    &[nk::SET],
                    vec![field("label", "Label", FieldType::Text), field("size", "Size", FieldType::Text)],
                ),
                section(
                    "Overlap",
                    &[nk::UNION],
                    vec![field("label", "Label", FieldType::Text), field("size", "Size", FieldType::Text)],
                ),
                section("Text", &[nk::TEXT], vec![field("label", "Text", FieldType::Text)]),
                section("Title", &[nk::TITLE], vec![field("label", "Text", FieldType::Text)]),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<VennItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| VennItem::Header(line.to_owned()))
    }

    fn empty_header() -> VennItem {
        VennItem::Header("venn-beta".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<VennItem>]) -> LineParse<VennItem> {
        match parse_statement(line) {
            Ok(i) => LineParse::Item(i),
            Err(e) => LineParse::Error(e),
        }
    }

    fn normalize_depth(item: &VennItem, raw: usize, prev: &[Entry<VennItem>]) -> usize {
        // A text node belongs to the set or union above it; everything else is top level.
        match item {
            VennItem::Text { .. } if prev.iter().any(|e| matches!(e.item, VennItem::Set { .. } | VennItem::Union { .. })) => 1,
            _ => {
                let _ = raw;
                0
            }
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(VennItem, usize), String> {
        let ids: Vec<String> = doc
            .statements()
            .filter_map(|e| e.item.mermaid_id())
            .collect();
        let fresh = |prefix: &str| {
            (1..)
                .map(|i| format!("{prefix}{i}"))
                .find(|c| !ids.contains(c))
                .unwrap_or_default()
        };
        let sets: Vec<String> = doc
            .statements()
            .filter_map(|e| match &e.item {
                VennItem::Set { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        let (mut it, depth) = match kind {
            nk::SET => (VennItem::Set { id: fresh("S"), label: None, size: None }, 0),
            nk::UNION => {
                if sets.len() < 2 {
                    return Err("add two sets first".to_owned());
                }
                (VennItem::Union { ids: sets[..2].to_vec(), label: Some("Overlap".to_owned()), size: None }, 0)
            }
            nk::TEXT => {
                let p = parent
                    .filter(|p| matches!(doc.entries[*p].item, VennItem::Set { .. } | VennItem::Union { .. }))
                    .ok_or("drop the text onto a set or an overlap")?;
                let _ = p;
                (VennItem::Text { id: fresh("T"), label: Some("Item".to_owned()) }, 1)
            }
            nk::TITLE => {
                if doc.statements().any(|e| matches!(e.item, VennItem::Title(_))) {
                    return Err("this diagram already has a title".to_owned());
                }
                (VennItem::Title("Venn".to_owned()), 0)
            }
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, depth))
    }

    fn insert_index(doc: &LineModel<Self>, item: &VennItem, parent: Option<usize>) -> usize {
        match item {
            VennItem::Title(_) => 1,
            VennItem::Text { .. } => parent.map_or(doc.entries.len(), |p| doc.subtree_end(p)),
            VennItem::Set { .. } => doc
                .entries
                .iter()
                .enumerate()
                .rposition(|(i, e)| matches!(e.item, VennItem::Set { .. }) || (e.depth > 0 && doc.parent_of(i).is_some_and(|p| matches!(doc.entries[p].item, VennItem::Set { .. }))))
                .map_or_else(
                    || {
                        doc.entries
                            .iter()
                            .rposition(|e| matches!(e.item, VennItem::Title(_) | VennItem::Header(_)))
                            .map_or(1, |i| i + 1)
                    },
                    |i| i + 1,
                ),
            _ => doc
                .entries
                .iter()
                .position(|e| matches!(e.item, VennItem::Style(_)))
                .unwrap_or(doc.entries.len()),
        }
    }

    fn normalize(doc: &mut LineModel<Self>) {
        // A union whose set is gone goes with it.
        let sets: Vec<String> = doc
            .statements()
            .filter_map(|e| match &e.item {
                VennItem::Set { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        let mut i = 1;
        while i < doc.entries.len() {
            let drop_it = matches!(&doc.entries[i].item, VennItem::Union { ids, .. } if ids.iter().any(|x| !sets.contains(x)));
            if drop_it {
                let end = doc.subtree_end(i);
                doc.entries.drain(i..end);
            } else {
                i += 1;
            }
        }
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        let mut seen: Vec<String> = Vec::new();
        for e in doc.statements() {
            if let Some(id) = e.item.mermaid_id() {
                if seen.contains(&id) {
                    return Err(format!("`{id}` is used twice"));
                }
                seen.push(id);
            }
        }
        for (i, e) in doc.entries.iter().enumerate().skip(1) {
            if matches!(e.item, VennItem::Text { .. }) && e.depth > 0 {
                let ok = doc.parent_of(i).is_some_and(|p| matches!(doc.entries[p].item, VennItem::Set { .. } | VennItem::Union { .. }));
                if !ok {
                    return Err("a text node belongs under a set or an overlap".to_owned());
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
        match doc.entry(id).map(|e| &e.item) {
            Some(VennItem::Set { .. } | VennItem::Union { .. }) => ElementBehaviour {
                drag: DragAxis::Locked,
                resize: ResizeEdges::ALL,
            },
            Some(VennItem::Text { .. }) => ElementBehaviour {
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

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        let ModelCommand::AddElement { kind, id_hint, props, .. } = cmd else { return None };
        if kind.0 != nk::TEXT {
            return None;
        }
        let target = doc
            .statements()
            .filter(|e| matches!(e.item, VennItem::Set { .. } | VennItem::Union { .. }))
            .filter(|e| geometry.rects.get(&e.id).is_some_and(|r| r.contains(at)))
            .min_by(|a, b| {
                let area = |e: &Entry<VennItem>| geometry.rects.get(&e.id).map_or(f64::MAX, Rect::area);
                area(a).total_cmp(&area(b))
            })?;
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: props.clone(),
            parent: Some(target.id),
        })
    }
}

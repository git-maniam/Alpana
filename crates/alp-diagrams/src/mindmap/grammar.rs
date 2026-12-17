//! Statements of a Mindmap: the header, nodes (a tree by indentation) and decorations.

use crate::linedoc::ui::{as_text, branch_item, field, item, palette, section};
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
    /// A node.
    pub const NODE: &str = "node";
}

/// How a node is drawn, from the brackets around its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// No brackets: the whole line is the text.
    Plain,
    /// `id[text]`.
    Square,
    /// `id(text)`.
    Rounded,
    /// `id((text))`.
    Circle,
    /// `id))text((`.
    Bang,
    /// `id)text(`.
    Cloud,
    /// `id{{text}}`.
    Hexagon,
}

impl Shape {
    const ALL: [(Shape, &'static str, &'static str, &'static str); 7] = [
        (Shape::Plain, "plain", "", ""),
        (Shape::Square, "square", "[", "]"),
        (Shape::Rounded, "rounded", "(", ")"),
        (Shape::Circle, "circle", "((", "))"),
        (Shape::Bang, "bang", "))", "(("),
        (Shape::Cloud, "cloud", ")", "("),
        (Shape::Hexagon, "hexagon", "{{", "}}"),
    ];

    fn brackets(self) -> (&'static str, &'static str) {
        Self::ALL
            .iter()
            .find(|s| s.0 == self)
            .map_or(("", ""), |s| (s.2, s.3))
    }

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|s| s.0 == self).map_or("plain", |s| s.1)
    }

    fn from_name(n: &str) -> Option<Self> {
        Self::ALL.iter().find(|s| s.1 == n).map(|s| s.0)
    }
}

/// A statement of a mindmap.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MindItem {
    /// `mindmap`.
    Header,
    /// A node.
    Node {
        /// Text before the opening bracket, kept as written (may be empty).
        id: String,
        /// Bracket style.
        shape: Shape,
        /// The label.
        text: String,
        /// What follows the closing bracket (`:::cls`).
        tail: String,
    },
    /// `::icon(...)` or `:::classes` on its own line; belongs to the node above.
    Decor(String),
}

impl LineItem for MindItem {
    fn kind(&self) -> &'static str {
        match self {
            MindItem::Header => "header",
            MindItem::Node { .. } => nk::NODE,
            MindItem::Decor(_) => "raw",
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, MindItem::Header)
    }
    fn label(&self) -> String {
        match self {
            MindItem::Node { text, .. } => text.clone(),
            _ => String::new(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (MindItem::Node { text, .. }, "label") => Some(PropValue::Str(text.clone())),
            (MindItem::Node { shape, .. }, "shape") => {
                Some(PropValue::Str(shape.name().to_owned()))
            }
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let MindItem::Node {
            id,
            shape,
            text,
            tail,
        } = self
        else {
            return Err("this property does not apply here".to_owned());
        };
        match key {
            "label" => {
                let t = as_text(v).unwrap_or_default().trim().to_owned();
                if t.is_empty() {
                    return Err("a node needs text".to_owned());
                }
                if t.contains('\n') && !t.contains("\"`") {
                    return Err("a node's text is one line (use a markdown string for more)".to_owned());
                }
                let (_, close) = shape.brackets();
                let bad = if *shape == Shape::Plain {
                    t.contains(['[', ']', '(', ')', '{', '}'])
                } else {
                    t.contains(close)
                };
                if bad {
                    return Err("the text contains brackets that would end the node".to_owned());
                }
                *text = t;
                Ok(())
            }
            "shape" => {
                let n = as_text(v).unwrap_or_default();
                let new = Shape::from_name(&n).ok_or("unknown shape")?;
                if new == *shape {
                    return Ok(());
                }
                if new == Shape::Plain {
                    if text.contains(['[', ']', '(', ')', '{', '}']) {
                        return Err("the text contains brackets, so it needs a shape".to_owned());
                    }
                    id.clear();
                } else {
                    let (_, close) = new.brackets();
                    if text.contains(close) {
                        return Err("the text contains this shape's closing bracket".to_owned());
                    }
                    if id.is_empty() {
                        *id = "n".to_owned();
                    }
                }
                let _ = tail;
                *shape = new;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            MindItem::Header => "mindmap".to_owned(),
            MindItem::Decor(s) => s.clone(),
            MindItem::Node {
                id,
                shape,
                text,
                tail,
            } => {
                if *shape == Shape::Plain {
                    text.clone()
                } else {
                    let (o, c) = shape.brackets();
                    format!("{id}{o}{text}{c}{tail}")
                }
            }
        }
    }
}

/// The Mindmap grammar.
pub(crate) struct Mindmap;

fn parse_node(line: &str) -> Result<MindItem, String> {
    const OPENERS: [(&str, Shape); 6] = [
        ("((", Shape::Circle),
        ("))", Shape::Bang),
        ("{{", Shape::Hexagon),
        ("[", Shape::Square),
        ("(", Shape::Rounded),
        (")", Shape::Cloud),
    ];
    let mut best: Option<(usize, &str, Shape)> = None;
    for (o, s) in OPENERS {
        if let Some(p) = line.find(o) {
            if best.is_none_or(|b| p < b.0) {
                best = Some((p, o, s));
            }
        }
    }
    let Some((p, open, shape)) = best else {
        return Ok(MindItem::Node {
            id: String::new(),
            shape: Shape::Plain,
            text: line.to_owned(),
            tail: String::new(),
        });
    };
    let (_, close) = shape.brackets();
    let rest = &line[p + open.len()..];
    let Some(q) = rest.find(close) else {
        return Err(format!("Expected `{close}` to close the node text."));
    };
    Ok(MindItem::Node {
        id: line[..p].to_owned(),
        shape,
        text: rest[..q].to_owned(),
        tail: rest[q + close.len()..].to_owned(),
    })
}

/// True while a backtick markdown string opened in `text` is not closed yet.
fn open_markdown(text: &str) -> bool {
    text.matches("\"`").count() > text.matches("`\"").count()
}

impl Grammar for Mindmap {
    type Item = MindItem;

    fn id() -> &'static str {
        "mindmap"
    }

    fn display_name() -> &'static str {
        "Mindmap"
    }

    fn category() -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }

    fn status() -> SyntaxStatus {
        SyntaxStatus::Stable
    }

    fn paradigm() -> EditingParadigm {
        EditingParadigm::Hierarchy
    }

    fn python_target() -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }

    fn import_graph(graph: &alp_core::ImportGraph) -> Option<String> {
        Some(super::import::mindmap_text(graph))
    }

    fn header_keywords() -> &'static [&'static str] {
        &["mindmap"]
    }


    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "mindmap",
            theme: "default",
            look: "classic",
            layout: "cose-bilkent",
        }
    }

    fn since() -> Since {
        Since::UNSPECIFIED
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/mindmap.html"
    }

    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::illustration(dark))
    }

    fn synonyms() -> &'static [&'static str] {
        &["mind map", "brainstorm", "outline"]
    }
    fn grid_capable() -> bool {
        true
    }
    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Brainstorm",
                source: "mindmap\n    root((Project))\n        Goals\n            Ship v1\n        Risks\n            Time\n            Budget\n",
            },
            alp_core::kind::Template {
                name: "Blank Mindmap",
                source: "mindmap\n    root((Idea))\n",
            },
        ]
    }

    fn branches() -> bool {
        true
    }

    fn palette() -> Palette {
        let node = |id: &str, name: &str, shape: &str, hint: &str| {
            item(
                id,
                name,
                &["topic", "branch", "idea", shape],
                hint,
                nk::NODE,
                vec![
                    ("label", PropValue::Str("Node".to_owned())),
                    ("shape", PropValue::Str(shape.to_owned())),
                ],
            )
        };
        palette(vec![
            ("Nodes", vec![
                node("node", "Node", "plain", "Text"),
                node("node:square", "Square", "square", "id[Text]"),
                node("node:rounded", "Rounded", "rounded", "id(Text)"),
                node("node:circle", "Circle", "circle", "id((Text))"),
                node("node:bang", "Bang", "bang", "id))Text(("),
                node("node:cloud", "Cloud", "cloud", "id)Text("),
                node("node:hexagon", "Hexagon", "hexagon", "id{{Text}}"),
            ]),
            (
                "Edges",
                vec![branch_item("branch", "Branch", "indent under the parent")],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![section(
                "Node",
                &[nk::NODE],
                vec![
                    field("label", "Text", FieldType::Text),
                    field(
                        "shape",
                        "Shape",
                        FieldType::Enum(
                            Shape::ALL
                                .iter()
                                .map(|s| (s.1.to_owned(), s.1.to_owned()))
                                .collect(),
                        ),
                    ),
                ],
            )],
        }
    }

    fn parse_header(line: &str) -> Option<MindItem> {
        (line == "mindmap").then_some(MindItem::Header)
    }

    fn empty_header() -> MindItem {
        MindItem::Header
    }

    fn needs_more(text: &str) -> bool {
        open_markdown(text)
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<MindItem>]) -> LineParse<MindItem> {
        if line.starts_with("::icon(") || line.starts_with(":::") {
            return LineParse::Item(MindItem::Decor(line.to_owned()));
        }
        match parse_node(line) {
            Ok(n) => LineParse::Item(n),
            Err(e) => LineParse::Error(e),
        }
    }

    fn normalize_depth(item: &MindItem, raw: usize, prev: &[Entry<MindItem>]) -> usize {
        if matches!(item, MindItem::Decor(_)) {
            if let Some(n) = prev.iter().rev().find(|e| e.item.kind() == nk::NODE) {
                return n.depth + 1;
            }
        }
        raw
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(MindItem, usize), String> {
        if kind != nk::NODE {
            return Err("unknown element".to_owned());
        }
        let prop = |k: &str| props.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let root = doc.statements().position(|e| e.item.kind() == nk::NODE);
        let depth = match (parent, root) {
            (Some(p), _) => doc.entries[p].depth + 1,
            (None, Some(_)) => 1,
            (None, None) => 0,
        };
        let mut n = MindItem::Node {
            id: String::new(),
            shape: Shape::Plain,
            text: "Node".to_owned(),
            tail: String::new(),
        };
        if let Some(v) = prop("shape") {
            n.set("shape", v)?;
        }
        if let Some(v) = prop("label") {
            n.set("label", v)?;
        }
        Ok((n, depth))
    }

    fn auto_layout(doc: &LineModel<Self>, opts: &LayoutOptions<'_>) -> Geometry {
        super::scene::layout(doc, opts)
    }

    fn build_scene(doc: &LineModel<Self>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
        super::scene::build_scene(doc, geo, cx)
    }

    fn element_behaviour(_doc: &LineModel<Self>, _id: ElementId) -> ElementBehaviour {
        use alp_core::layout::{DragAxis, ResizeEdges};
        ElementBehaviour {
            drag: DragAxis::Free,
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

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        super::scene::slot_command(doc, geometry, cmd, at)
    }
}

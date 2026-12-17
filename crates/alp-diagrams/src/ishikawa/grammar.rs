//! Statements of an Ishikawa (fishbone) diagram: the effect, its categories and causes.
//!
//! The first line under the header is the effect; the other lines at its indentation are
//! categories; deeper lines are causes and sub-causes.

use crate::linedoc::tree::drop_command;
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
    /// Any line: its role comes from its place (effect, category, cause).
    pub const NODE: &str = "node";
}

/// A statement of an Ishikawa diagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum IshikawaItem {
    /// `ishikawa-beta`.
    Header(String),
    /// A line of text.
    Node(String),
}

impl LineItem for IshikawaItem {
    fn kind(&self) -> &'static str {
        match self {
            IshikawaItem::Header(_) => "header",
            IshikawaItem::Node(_) => nk::NODE,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, IshikawaItem::Header(_))
    }
    fn label(&self) -> String {
        match self {
            IshikawaItem::Node(t) => t.clone(),
            IshikawaItem::Header(_) => String::new(),
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (IshikawaItem::Node(t), "label") => Some(PropValue::Str(t.clone())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        match (self, key) {
            (IshikawaItem::Node(t), "label") => {
                let s = as_text(v).unwrap_or_default().trim().to_owned();
                if s.is_empty() || s.contains('\n') {
                    return Err("a line needs one line of text".to_owned());
                }
                *t = s;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            IshikawaItem::Header(h) => h.clone(),
            IshikawaItem::Node(t) => t.clone(),
        }
    }
}

/// The Ishikawa grammar.
pub(crate) struct Ishikawa;

impl Grammar for Ishikawa {
    type Item = IshikawaItem;

    fn id() -> &'static str {
        "ishikawa"
    }

    fn display_name() -> &'static str {
        "Ishikawa"
    }

    fn category() -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }

    fn status() -> SyntaxStatus {
        SyntaxStatus::Beta
    }

    fn paradigm() -> EditingParadigm {
        EditingParadigm::Hierarchy
    }

    fn header_keywords() -> &'static [&'static str] {
        &["ishikawa-beta"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["fishbone", "cause and effect", "root cause"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "ishikawa",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(11, 12, 3)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/ishikawa.html"
    }

    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::illustration(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Blurry photo",
                source: "ishikawa-beta\n    Blurry Photo\n    Process\n        Out of focus\n        Shutter speed too slow\n    User\n        Shaky hands\n    Equipment\n        LENS\n            Dirty lens\n    Environment\n        Too dark\n",
            },
            alp_core::kind::Template {
                name: "Blank Ishikawa",
                source: "ishikawa-beta\n    Problem\n    Category\n        Cause\n",
            },
        ]
    }

    fn branches() -> bool {
        true
    }

    fn can_branch(doc: &LineModel<Self>, parent: usize, child: usize) -> Result<(), String> {
        if parent == 1 {
            return Err("nothing nests under the effect".to_owned());
        }
        if doc.entries[child].depth == 0 {
            return Err("a category cannot be moved under another line".to_owned());
        }
        Ok(())
    }

    fn palette() -> Palette {
        palette(vec![
            (
            "Fishbone",
            vec![
                item(
                    "category",
                    "Category",
                    &["rib", "bone", "branch"],
                    "Category",
                    "category",
                    vec![],
                ),
                item(
                    "cause",
                    "Cause",
                    &["reason", "sub-cause", "factor"],
                    "    Cause",
                    "cause",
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
            sections: vec![section(
                "Text",
                &[nk::NODE],
                vec![field("label", "Text", FieldType::Text)],
            )],
        }
    }

    fn parse_header(line: &str) -> Option<IshikawaItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| IshikawaItem::Header(line.to_owned()))
    }

    fn empty_header() -> IshikawaItem {
        IshikawaItem::Header("ishikawa-beta".to_owned())
    }

    fn parse_line(
        line: &str,
        _depth: usize,
        _prev: &[Entry<IshikawaItem>],
    ) -> LineParse<IshikawaItem> {
        LineParse::Item(IshikawaItem::Node(line.to_owned()))
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(IshikawaItem, usize), String> {
        let first = doc.entries.len() == 1;
        let (text, depth) = match kind {
            "category" => ("Category", 0),
            // A duplicated line keeps its role: under a parent it is a cause, else a category.
            "node" if parent.is_none() => ("Category", 0),
            "node" => ("Cause", parent.map_or(1, |p| doc.entries[p].depth + 1)),
            "cause" => {
                let d = match parent {
                    Some(p) => doc.entries[p].depth + 1,
                    // Under the last category.
                    None => 1,
                };
                if first {
                    return Err("add the effect and a category first".to_owned());
                }
                ("Cause", d)
            }
            _ => return Err("unknown element".to_owned()),
        };
        let mut it = IshikawaItem::Node(text.to_owned());
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, depth))
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        // The first statement is the effect and holds no causes of its own.
        match doc.entries.get(1) {
            Some(e) if e.depth != 0 => Err("the effect must be the first line".to_owned()),
            _ if doc.entries.get(2).is_some_and(|e| e.depth > 0) => {
                Err("nothing nests under the effect".to_owned())
            }
            _ => Ok(()),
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
        let effect = doc.entries.get(1).is_some_and(|e| e.id == id);
        ElementBehaviour {
            drag: if effect { DragAxis::Locked } else { DragAxis::Free },
            resize: ResizeEdges::NONE,
        }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        let &(id, rect) = moved.first()?;
        let moving_category = doc.entry(id).is_some_and(|e| e.depth == 0);
        let effect = doc.entries.get(1).map(|e| e.id);
        drop_command(doc, &geometry.rects, id, rect.center(), |e| {
            // Causes can nest under any line except the effect; categories only reorder.
            !moving_category && Some(e.id) != effect
        })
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
        if kind.0 != "cause" {
            return None;
        }
        let effect = doc.entries.get(1).map(|e| e.id);
        let target = doc
            .statements()
            .filter(|e| Some(e.id) != effect)
            .find(|e| geometry.rects.get(&e.id).is_some_and(|r| r.contains(at)))
            .or_else(|| doc.entries.iter().skip(2).rev().find(|e| e.depth == 0))?;
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: props.clone(),
            parent: Some(target.id),
        })
    }
}

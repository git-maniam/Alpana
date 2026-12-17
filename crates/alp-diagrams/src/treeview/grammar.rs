//! Statements of a Tree View: the header and one row per file or folder.

use crate::linedoc::tree::drop_command;
use crate::linedoc::ui::{as_text, branch_item, field, item, palette, section};
use crate::linedoc::{Entry, Grammar, LineItem, LineModel, LineParse};
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::schema::{FieldType, InspectorSchema, Palette};
use alp_core::{EditingParadigm, ElementId, GalleryCategory, Since, SyntaxStatus};
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::Rect;

/// Element kinds.
pub(super) mod nk {
    /// A file or folder row.
    pub const NODE: &str = "node";
}

/// A statement of a tree view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TreeItem {
    /// `treeView-beta`.
    Header(String),
    /// One row: the name as written (quotes and trailing `/` included) and the annotations
    /// (`:::highlight`, `icon(pack:name)`, `## description`) as written.
    Node {
        /// The name as written.
        name: String,
        /// The annotations, without the leading space.
        tail: String,
    },
}

impl TreeItem {
    /// The name without quotes and without the folder slash.
    pub(crate) fn display_name(&self) -> String {
        match self {
            TreeItem::Node { name, .. } => name
                .trim_matches('"')
                .trim_end_matches('/')
                .to_owned(),
            TreeItem::Header(_) => String::new(),
        }
    }
    /// Description after `##`, if any.
    pub(crate) fn description(&self) -> Option<String> {
        match self {
            TreeItem::Node { tail, .. } => tail
                .find("##")
                .map(|p| tail[p + 2..].trim().to_owned())
                .filter(|d| !d.is_empty()),
            TreeItem::Header(_) => None,
        }
    }
    /// True for `:::highlight`.
    pub(crate) fn highlighted(&self) -> bool {
        matches!(self, TreeItem::Node { tail, .. } if tail.contains(":::highlight"))
    }
    /// True when the name ends with `/`.
    pub(crate) fn is_dir_name(&self) -> bool {
        matches!(self, TreeItem::Node { name, .. } if name.trim_matches('"').ends_with('/'))
    }
}

impl LineItem for TreeItem {
    fn kind(&self) -> &'static str {
        match self {
            TreeItem::Header(_) => "header",
            TreeItem::Node { .. } => nk::NODE,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, TreeItem::Header(_))
    }
    fn label(&self) -> String {
        self.display_name()
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (TreeItem::Node { .. }, "label") => Some(PropValue::Str(self.display_name())),
            (TreeItem::Node { name, .. }, "folder") => {
                Some(PropValue::Bool(name.trim_matches('"').ends_with('/')))
            }
            (TreeItem::Node { .. }, "highlight") => Some(PropValue::Bool(self.highlighted())),
            (TreeItem::Node { .. }, "description") => {
                Some(PropValue::Str(self.description().unwrap_or_default()))
            }
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let TreeItem::Node { name, tail } = self else {
            return Err("this property does not apply here".to_owned());
        };
        match key {
            "label" => {
                let t = as_text(v).unwrap_or_default().trim().to_owned();
                if t.is_empty() || t.contains(['\n', '"']) {
                    return Err("a name needs text without quotes".to_owned());
                }
                let quoted = name.starts_with('"');
                let dir = name.trim_matches('"').ends_with('/');
                let base = t.trim_end_matches('/');
                let mut n = base.to_owned();
                if dir {
                    n.push('/');
                }
                *name = if quoted { format!("\"{n}\"") } else { n };
                Ok(())
            }
            "folder" => {
                let want = matches!(v, PropValue::Bool(true));
                let quoted = name.starts_with('"');
                let mut base = name.trim_matches('"').trim_end_matches('/').to_owned();
                if want {
                    base.push('/');
                }
                *name = if quoted { format!("\"{base}\"") } else { base };
                Ok(())
            }
            "highlight" => {
                let on = matches!(v, PropValue::Bool(true));
                let has = tail.contains(":::highlight");
                if on && !has {
                    *tail = if tail.is_empty() {
                        ":::highlight".to_owned()
                    } else {
                        format!(":::highlight {tail}")
                    };
                } else if !on && has {
                    *tail = tail
                        .replace(":::highlight", "")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                }
                Ok(())
            }
            "description" => {
                let d = as_text(v).unwrap_or_default().trim().to_owned();
                if d.contains('\n') {
                    return Err("a description is one line".to_owned());
                }
                let head = tail
                    .find("##")
                    .map_or(tail.trim_end(), |p| tail[..p].trim_end())
                    .to_owned();
                *tail = match (head.is_empty(), d.is_empty()) {
                    (true, true) => String::new(),
                    (true, false) => format!("## {d}"),
                    (false, true) => head,
                    (false, false) => format!("{head} ## {d}"),
                };
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            TreeItem::Header(h) => h.clone(),
            TreeItem::Node { name, tail } => {
                if tail.is_empty() {
                    name.clone()
                } else {
                    format!("{name} {tail}")
                }
            }
        }
    }
}

/// The Tree View grammar.
pub(crate) struct Treeview;

const BOX: &[char] = &[
    '├', '└', '│', '─', '┣', '┗', '┃', '━', '┝', '┕', '┠', '┖', '╰', '╭', '|', '`',
];

fn parse_node(line: &str) -> TreeItem {
    let mut cut = line.len();
    for m in [" :::", " ##", " icon("] {
        if let Some(p) = line.find(m) {
            cut = cut.min(p);
        }
    }
    let (name, tail) = line.split_at(cut);
    TreeItem::Node {
        name: name.trim_end().to_owned(),
        tail: tail.trim().to_owned(),
    }
}

impl Grammar for Treeview {
    type Item = TreeItem;

    fn id() -> &'static str {
        "treeview"
    }

    fn display_name() -> &'static str {
        "TreeView"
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

    fn python_target() -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }

    fn import_graph(graph: &alp_core::ImportGraph) -> Option<String> {
        Some(super::import::treeview_text(graph))
    }

    fn header_keywords() -> &'static [&'static str] {
        &["treeView-beta"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["folder tree", "file tree", "directory"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "treeView",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(11, 14, 0)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/treeView.html"
    }

    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::illustration(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Project files",
                source: "treeView-beta\n    my-project/\n        src/\n            index.ts\n            utils.ts\n        package.json\n        README.md\n",
            },
            alp_core::kind::Template {
                name: "Blank Tree View",
                source: "treeView-beta\n    root/\n",
            },
        ]
    }

    fn branches() -> bool {
        true
    }

    fn can_branch(doc: &LineModel<Self>, parent: usize, _child: usize) -> Result<(), String> {
        if holds_rows(doc, &doc.entries[parent]) {
            Ok(())
        } else {
            Err("a file cannot hold other rows".to_owned())
        }
    }

    fn palette() -> Palette {
        palette(vec![
            (
            "Rows",
            vec![
                item(
                    "file",
                    "File",
                    &["document", "leaf"],
                    "name.txt",
                    nk::NODE,
                    vec![("label", PropValue::Str("file.txt".to_owned()))],
                ),
                item(
                    "folder",
                    "Folder",
                    &["directory", "group"],
                    "folder/",
                    nk::NODE,
                    vec![
                        ("label", PropValue::Str("folder".to_owned())),
                        ("folder", PropValue::Bool(true)),
                    ],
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
                "Row",
                &[nk::NODE],
                vec![
                    field("label", "Name", FieldType::Text),
                    field("folder", "Folder", FieldType::Bool),
                    field("highlight", "Highlight", FieldType::Bool),
                    field("description", "Description", FieldType::Text),
                ],
            )],
        }
    }

    fn parse_header(line: &str) -> Option<TreeItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| TreeItem::Header(line.to_owned()))
    }

    fn empty_header() -> TreeItem {
        TreeItem::Header("treeView-beta".to_owned())
    }

    fn prefix(line: &str) -> (usize, usize) {
        let mut bytes = 0;
        let mut width = 0;
        for c in line.chars() {
            if c == ' ' || c == '\t' || BOX.contains(&c) {
                bytes += c.len_utf8();
                width += if c == '\t' { 4 } else { 1 };
            } else {
                break;
            }
        }
        (bytes, width)
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<TreeItem>]) -> LineParse<TreeItem> {
        LineParse::Item(parse_node(line))
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(TreeItem, usize), String> {
        if kind != nk::NODE {
            return Err("unknown element".to_owned());
        }
        let mut n = TreeItem::Node {
            name: "file.txt".to_owned(),
            tail: String::new(),
        };
        // Folder first, so a later `label` keeps the slash.
        for key in ["folder", "label", "highlight", "description"] {
            if let Some((_, v)) = props.iter().find(|(k, _)| k == key) {
                n.set(key, v)?;
            }
        }
        let depth = parent.map_or(0, |p| doc.entries[p].depth + 1);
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
        let &(id, rect) = moved.first()?;
        drop_command(doc, &geometry.rects, id, rect.center(), |e| {
            holds_rows(doc, e)
        })
    }

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: kurbo::Point,
    ) -> Option<ModelCommand> {
        let ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            ..
        } = cmd
        else {
            return None;
        };
        let target = doc.statements().find(|e| {
            geometry.rects.get(&e.id).is_some_and(|r| r.contains(at))
                && (e.item.is_dir_name() || doc.index_of(e.id).is_some_and(|i| doc.subtree_end(i) > i + 1))
        })?;
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: props.clone(),
            parent: Some(target.id),
        })
    }
}

/// Whether a row can hold children: a folder, or a row that already has some.
fn holds_rows(doc: &LineModel<Treeview>, e: &Entry<TreeItem>) -> bool {
    e.item.is_dir_name() || doc.index_of(e.id).is_some_and(|i| doc.subtree_end(i) > i + 1)
}

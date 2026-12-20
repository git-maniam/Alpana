//! Agentflow: header `agentflow-beta` (Mermaid 12.3), `agentflow` (later releases).
//!
//! Official docs: <https://mermaid.js.org/syntax/agentflow.html>
//!
//! The grammar, model, serializer, edit planner, layout adapter and scene builder are the
//! graph-like engine in `alp-graphlike` (ADR-0010); this file is the Agentflow [`Dialect`], the
//! `DiagramKind` implementation, the collapsed-flow layout and scene views, the scene hooks
//! (kind colours, badges, flow outlines, the `global` marks), the palette, the inspector and the
//! templates. Tests are at the end of this file.
//!
//! Supported:
//! - both headers with an optional direction, kept as written; new documents use `agentflow-beta`
//!   because `agentflow TB` fails in mmdc 12.3.0 (M4 plan §1 item 1);
//! - nodes as in a flowchart, with the shape aliases `task`, `tool`, `input`, `decision`,
//!   `refdoc` and `action` (the alias is kept on output) and every canonical flowchart shape;
//! - edges `-->` (sequence), `-.-` (reference), `--x` (failure), labels in both forms, chains;
//! - containers `flow <id>["Label"] ... end` (nested, id required) and `global ... end`, a
//!   region marker whose nodes stay at the top level and are written back inside the block;
//! - the "Global block" palette item: a task node added inside the `global` block, which is
//!   created on first use and reused after (`region` prop of the add command; removing its last
//!   node removes the block);
//! - `connector <id>["Label"]` with `id@{ protocol: ..., endpoint: ... }`;
//! - open `@{ }` metadata on nodes, edges and containers (single or multi-line), kept in source
//!   order; `__proto__`, `constructor` and `prototype` warn, because Mermaid removes them;
//! - grid placement keys (`row`, `column`, `horizontalAlign`, `verticalAlign`);
//! - `classDef`, `class`, `style`, `linkStyle`, `click` (recorded, never executed), `accTitle`,
//!   `accDescr`, `%%` comments;
//! - `id@{ view: collapsed }`: the flow is laid out and drawn as one box, its edges redirected to
//!   it, and its members keep a zero-size rectangle;
//! - warnings: a `-.-` edge whose target is neither a `refdoc` nor a connector, and a
//!   `connectorRef` whose part before the dot names no declared connector.
//!
//! Unsupported:
//! - `algorithm` (and the `layout` config key) is stored and written back, never used: the
//!   layered layout of `alp-layout` always runs;
//! - Mermaid colours nodes by kind from a theme palette; here the five `em_*` theme pairs stand
//!   in (tool, task, input, reference document, action);
//! - connectors are drawn as cylinders; an unlabeled `global` block has no outline of its own, its
//!   nodes get a dashed mark and a "global" tag;
//! - the Agentflow guide pages (shapes, triggers, diagnostics, cheat sheet) are not in the corpus
//!   and were not read (no network): only §12.33, the corpus and the pinned `mermaid@12.3.0`
//!   renderer were used;
//! - extra metadata is edited as `key: value` rows (the "Extra metadata" field of a node); edge
//!   and container metadata has no editor.
//!
//! Limits: input of at most 10 MB, container nesting of at most 1,000.
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSchema, Palette, PaletteAction, PaletteItem, PaletteSection,
};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, LayoutOptions,
    ParseInput, ParseOutcome, SceneContext, Since, SyntaxStatus, TextMeasurerRef,
};
use alp_graphlike::model::{ClassDef, LineStyle, Marker, Node, NodeSpans, Subgraph};
use alp_graphlike::palette::{
    animation_fields, container_item, diagram_section, direction_field, edge_fields,
    edge_items, field, node_fields, section,
};
use alp_graphlike::{
    ContainerKw, ContainerStyle, Dialect, GraphModel, IdRule, KeywordNode, MetaPolicy, SceneHooks,
};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::{Diagnostic, KindDefaults, Severity};
use alp_render::mermaid_theme::Theme;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape};
use std::collections::{HashMap, HashSet};

/// Words that must not be used as generated or renamed ids.
const RESERVED: &[&str] = &[
    "end",
    "flow",
    "global",
    "connector",
    "agentflow",
    "agentflow-beta",
    "style",
    "class",
    "classDef",
    "click",
    "linkStyle",
    "direction",
    "default",
    "call",
    "href",
    "interpolate",
];

/// The Agentflow grammar: the graph-like engine with Mermaid's agentflow rules.
pub static DIALECT: Dialect = Dialect {
    id: DiagramTypeId("agentflow"),
    headers: &["agentflow-beta", "agentflow"],
    new_header: "agentflow-beta",
    header_warnings: &[],
    containers: &[
        ContainerKw {
            keyword: "flow",
            id: IdRule::Required,
            semantic: true,
            element_kind: "flow",
        },
        ContainerKw {
            keyword: "global",
            id: IdRule::None,
            semantic: false,
            element_kind: "global",
        },
    ],
    keyword_nodes: &[KeywordNode {
        keyword: "connector",
        element_kind: "connector",
        shape: "cyl",
    }],
    shape_aliases: &[
        ("task", "rounded"),
        ("tool", "fr-rect"),
        ("input", "lean-r"),
        ("decision", "diam"),
        ("refdoc", "lin-doc"),
        ("action", "hex"),
    ],
    meta: MetaPolicy::Open {
        acted: &[
            "shape",
            "label",
            "labelType",
            "view",
            "algorithm",
            "curve",
            "animate",
            "animation",
        ],
        warn: &["__proto__", "constructor", "prototype"],
    },
    grid_inline: true,
    reserved_ids: RESERVED,
    id_prefix: ("n", "flow"),
    validate_extra: Some(validate_extra),
    edge_operators: Some(EDGE_OPERATORS),
};

fn warn(span: std::ops::Range<usize>, code: &'static str, msg: String) -> Diagnostic {
    Diagnostic::new(Severity::Warning, span, code, msg)
}

/// Shapes Mermaid's agentflow removed (drawn as a rounded rectangle, with a diagnostic).
const REMOVED_SHAPES: &[&str] = &[
    "doc",
    "stadium",
    "terminal",
    "circle",
    "trapezoid",
    "inv-trapezoid",
    "double-circle",
    "lean-l",
    "cylinder",
    "ellipse",
    "odd",
    "tag-rect",
    "delay",
    "half-rounded-rectangle",
    "lin-rect",
    "win-pane",
    "curv-trap",
];

/// The Edge fields with only what the three operators can express: a solid or dotted line and an
/// arrow, cross or no end marker; no start marker, thick or invisible line.
fn agent_edge_fields() -> Vec<alp_core::schema::Field> {
    use alp_core::schema::FieldType;
    let keep = |opts: &[(String, String)], allowed: &[&str]| -> FieldType {
        FieldType::Enum(opts.iter().filter(|(v, _)| allowed.contains(&v.as_str())).cloned().collect())
    };
    edge_fields()
        .into_iter()
        .filter(|f| f.key.as_str() != "start_marker")
        .map(|mut f| {
            if let FieldType::Enum(opts) = &f.ty {
                match f.key.as_str() {
                    "line" => f.ty = keep(opts, &["solid", "dotted"]),
                    "end_marker" => f.ty = keep(opts, &["none", "arrow", "cross"]),
                    _ => {}
                }
            }
            f
        })
        .collect()
}

/// The three edge operators of Mermaid's agentflow grammar: `-->`, `-.-` and `--x`.
const EDGE_OPERATORS: &[(LineStyle, Marker, Marker)] = &[
    (LineStyle::Solid, Marker::None, Marker::Arrow),
    (LineStyle::Dotted, Marker::None, Marker::None),
    (LineStyle::Solid, Marker::None, Marker::Cross),
];

/// Semantic warnings of the Agentflow guide: reference edges and connector references.
fn validate_extra(g: &GraphModel) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for e in &g.edges {
        // Mermaid's agentflow grammar has three operators only; the others are a parse error.
        let allowed = EDGE_OPERATORS.contains(&(e.line, e.start, e.end));
        if !allowed {
            out.push(Diagnostic::new(
                Severity::Error,
                e.spans.link.clone(),
                "edge-operator-unsupported",
                "Agentflow has only `-->` (sequence), `-.-` (reference) and `--x` (failure); Mermaid rejects every other edge operator.",
            ));
        }
        let reference = e.line == LineStyle::Dotted
            && e.start == Marker::None
            && e.end == Marker::None;
        if !reference {
            continue;
        }
        let ok = g.nodes.get(&e.to).is_some_and(|n| {
            n.keyword == Some("connector") || n.shape == "lin-doc"
        });
        if !ok {
            out.push(warn(
                e.spans.to.clone(),
                "reference-target",
                format!(
                    "A reference edge `-.-` should end at a `refdoc` or a connector; `{}` is neither.",
                    e.to
                ),
            ));
        }
    }
    // `in-out` is Mermaid's second name for the lean-right shape that `input` uses, so a removed
    // name only counts when it does not resolve to a shape the dialect allows.
    let allowed: Vec<&str> = DIALECT.shape_aliases.iter().map(|(_, k)| *k).collect();
    let removed: Vec<&str> = REMOVED_SHAPES
        .iter()
        .filter_map(|name| alp_graphlike::shapes::lookup(name).map(|d| d.key))
        .filter(|k| !allowed.contains(k) && *k != "rect")
        .collect();
    for n in g.nodes.values() {
        if n.keyword.is_none() && removed.contains(&n.shape.as_str()) {
            out.push(warn(
                n.spans.id.clone(),
                "shape-removed",
                format!(
                    "Agentflow no longer draws the shape `{}`; Mermaid shows `{}` as a rounded rectangle.",
                    n.shape, n.name
                ),
            ));
        }
        let Some(r) = n.meta.get("connectorRef") else {
            continue;
        };
        let head = r.text.split('.').next().unwrap_or("").trim();
        let declared = g
            .nodes
            .get(head)
            .is_some_and(|c| c.keyword == Some("connector"));
        if !declared {
            out.push(warn(
                n.spans.id.clone(),
                "connector-ref-unresolved",
                format!("`connectorRef` of `{}` names `{head}`, which is not a declared connector.", n.name),
            ));
        }
    }
    out
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Agent with a tool",
        source: "agentflow-beta TB\n    connector api[\"LLM API\"]\n    api@{ protocol: \"http\", endpoint: \"https://api.example.com/chat\" }\n    flow agent[\"Agent\"]\n        ask[\"User request\"]@{ shape: input }\n        think[\"Plan the answer\"]@{ shape: task }\n        search[\"search_docs\"]@{ shape: tool, connectorRef: \"api.search\" }\n        done[\"Enough context?\"]@{ shape: decision }\n        ask --> think --> search --> done\n    end\n    reply[\"Send the reply\"]@{ shape: action }\n    done -- yes --> reply\n",
    },
    Template {
        name: "Two agents with a guide",
        source: "agentflow-beta LR\n    flow writer[\"Writer\"]\n        draft[\"Draft\"]@{ shape: task }\n        guide[\"Style guide\"]@{ shape: refdoc }\n        draft -.- guide\n    end\n    flow reviewer[\"Reviewer\"]\n        check[\"Check\"]@{ shape: task }\n    end\n    writer --> reviewer\n",
    },
];

// ---- collapsed flows ---------------------------------------------------------------------------

/// What vanishes into the collapsed flows.
struct Collapsed {
    /// Collapsed flow name to the names of its hidden nodes and flows.
    members: HashMap<String, Vec<String>>,
    /// Hidden node or flow name to the collapsed flow that swallows it.
    owner: HashMap<String, String>,
}

fn is_collapsed(s: &Subgraph) -> bool {
    s.semantic && s.meta.get("view").is_some_and(|v| v.text == "collapsed")
}

/// Find every collapsed flow and what it hides. The outermost collapsed flow wins.
fn collapsed_of(g: &GraphModel) -> Collapsed {
    let mut c = Collapsed {
        members: HashMap::new(),
        owner: HashMap::new(),
    };
    // The outermost collapsed flow among `first` and its ancestors.
    let outer = |first: Option<&str>| -> Option<String> {
        let mut found = None;
        let mut cur = first.map(str::to_string);
        let mut steps = 0;
        while let Some(name) = cur {
            steps += 1;
            if steps > g.subgraphs.len() + 1 {
                break;
            }
            let Some(s) = g.subgraphs.iter().find(|s| s.name == name) else {
                break;
            };
            if is_collapsed(s) {
                found = Some(s.name.clone());
            }
            cur = s.parent.clone();
        }
        found
    };
    for s in &g.subgraphs {
        if let Some(o) = outer(s.parent.as_deref()) {
            c.owner.insert(s.name.clone(), o.clone());
            c.members.entry(o).or_default().push(s.name.clone());
        }
    }
    for n in g.nodes.values() {
        if let Some(o) = outer(n.parent.as_deref()) {
            c.owner.insert(n.name.clone(), o.clone());
            c.members.entry(o).or_default().push(n.name.clone());
        }
    }
    c
}

/// The model the layout and the scene work on: the collapsed flows' members removed, their edges
/// redirected to the flow, and the plain rectangle shown as Mermaid's default rounded box. With
/// `as_node` the collapsed flow itself becomes a node, so it is laid out as one box.
fn view(g: &GraphModel, as_node: bool) -> (GraphModel, Collapsed) {
    let c = collapsed_of(g);
    let mut v = g.clone();
    for n in v.nodes.values_mut() {
        if n.shape == "rect" && n.alias.is_none() {
            n.shape = "rounded".to_string();
        }
    }
    if c.owner.is_empty() && !as_node {
        return (v, c);
    }
    v.nodes.retain(|name, _| !c.owner.contains_key(name));
    v.subgraphs.retain(|s| !c.owner.contains_key(&s.name));
    let redirect = |name: &str| {
        c.owner
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_string())
    };
    let mut edges = Vec::new();
    for mut e in std::mem::take(&mut v.edges) {
        let (a, b) = (redirect(&e.from), redirect(&e.to));
        let hidden = c.owner.contains_key(&e.from) || c.owner.contains_key(&e.to);
        if hidden && a == b {
            // Both ends are inside one collapsed flow: nothing to lay out, nothing to draw. The
            // scene keeps the edge (its ends are gone, so it is skipped) to keep `linkStyle`
            // indices.
            if !as_node {
                edges.push(e);
            }
            continue;
        }
        e.from = a;
        e.to = b;
        edges.push(e);
    }
    v.edges = edges;
    if as_node {
        let flows: Vec<Subgraph> = v.subgraphs.iter().filter(|s| is_collapsed(s)).cloned().collect();
        v.subgraphs.retain(|s| !is_collapsed(s));
        for s in flows {
            v.nodes.insert(
                s.name.clone(),
                Node {
                    eid: s.eid,
                    seq: s.seq,
                    name: s.name.clone(),
                    label: Some(s.title.clone()),
                    shape: "rounded".to_string(),
                    meta: indexmap::IndexMap::new(),
                    classes: Vec::new(),
                    parent: s.parent.clone(),
                    region: None,
                    alias: None,
                    keyword: None,
                    spans: NodeSpans::default(),
                },
            );
        }
    }
    (v, c)
}

/// Give the members of collapsed flows a zero-size rectangle at the flow's centre, so every
/// element has geometry while nothing of it is drawn.
fn park_hidden(g: &GraphModel, c: &Collapsed, geometry: &mut Geometry) {
    for (flow, members) in &c.members {
        let Some(at) = g
            .subgraphs
            .iter()
            .find(|s| &s.name == flow)
            .and_then(|s| geometry.rects.get(&s.eid))
            .map(Rect::center)
        else {
            continue;
        };
        let hidden: HashSet<&String> = members.iter().collect();
        for n in g.nodes.values().filter(|n| hidden.contains(&n.name)) {
            geometry
                .rects
                .insert(n.eid, Rect::from_center_size(at, (0.0, 0.0)));
        }
        for s in g.subgraphs.iter().filter(|s| hidden.contains(&s.name)) {
            geometry
                .rects
                .insert(s.eid, Rect::from_center_size(at, (0.0, 0.0)));
        }
    }
}

// ---- scene hooks -------------------------------------------------------------------------------

/// The Mermaid kind a node is drawn as (`af-kind-<kind>` in Mermaid's own CSS).
fn node_kind(n: &Node) -> Option<&'static str> {
    if n.keyword == Some("connector") {
        return Some("connector");
    }
    match n.shape.as_str() {
        "fr-rect" => Some("tool"),
        "rounded" | "rect" => Some("task"),
        "diam" => Some("decision"),
        "lean-r" => Some("input"),
        "lin-doc" => Some("refdoc"),
        "hex" => Some("action"),
        _ => None,
    }
}

fn css_hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// Add one `classDef` per kind (first, so the document's own definitions win) and put every node
/// in its kind's class.
fn paint_kinds(v: &mut GraphModel, t: &Theme) {
    let pairs: [(&str, Color, Color); 5] = [
        ("tool", t.em_command_fill, t.em_command_stroke),
        ("task", t.em_processor_fill, t.em_processor_stroke),
        ("input", t.em_ui_fill, t.em_ui_stroke),
        ("refdoc", t.em_read_model_fill, t.em_read_model_stroke),
        ("action", t.em_event_fill, t.em_event_stroke),
    ];
    for (i, (kind, fill, stroke)) in pairs.iter().enumerate() {
        v.class_defs.insert(
            i,
            ClassDef {
                names: vec![format!("af-kind-{kind}")],
                css: format!("fill:{},stroke:{}", css_hex(*fill), css_hex(*stroke)),
                span: 0..0,
                css_span: 0..0,
            },
        );
    }
    for n in v.nodes.values_mut() {
        if let Some(k) = node_kind(n).filter(|k| pairs.iter().any(|p| p.0 == *k)) {
            n.classes.insert(0, format!("af-kind-{k}"));
        }
    }
}

fn badges(_: &GraphModel, n: &Node) -> Vec<String> {
    ["model", "connectorRef"]
        .iter()
        .filter_map(|k| n.meta.get(*k))
        .map(|v| v.text.clone())
        .filter(|t| !t.is_empty())
        .collect()
}

fn container_style(_: &GraphModel, s: &Subgraph, t: &Theme) -> ContainerStyle {
    ContainerStyle {
        stroke: Some(t.flow_container_stroke),
        dashed: is_collapsed(s),
        ..ContainerStyle::default()
    }
}

/// A dashed outline and a "global" tag around every node written inside a `global` block.
fn global_marks(
    g: &GraphModel,
    geometry: &Geometry,
    cx: &SceneContext<'_>,
    t: &Theme,
) -> Vec<Prim> {
    if cx.lod != alp_render::Lod::Full {
        return Vec::new();
    }
    let mut out = Vec::new();
    for n in g.nodes.values().filter(|n| n.region.is_some()) {
        let Some(r) = cx.preview.get(&n.eid).or_else(|| geometry.rects.get(&n.eid)) else {
            continue;
        };
        let outer = r.inflate(6.0, 6.0);
        out.push(Prim::Path {
            path: outer.to_path(0.1),
            fill: None,
            stroke: Some(Stroke {
                color: t.flow_container_stroke,
                width: 1.0,
                dash: Some((4.0, 3.0)),
            }),
        });
        out.push(Prim::Text {
            center: Point::new(outer.x0 + 22.0, outer.y0 - 7.0),
            text: "global".to_string(),
            size: 10.0,
            color: t.text,
            bold: false,
        });
    }
    out
}

const HOOKS: SceneHooks = SceneHooks {
    underlay: Some(global_marks),
    node_badges: Some(badges),
    container_style: Some(container_style),
};

// ---- palette and inspector ---------------------------------------------------------------------

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_string())
}

/// One building block: a node written with the shape alias `alias`.
fn block(alias: &str, name: &str, label: &str, search: &[&str], icon: &str) -> PaletteItem {
    PaletteItem {
        id: format!("agent:{alias}"),
        name: name.to_string(),
        aliases: search.iter().map(|a| (*a).to_string()).collect(),
        syntax_hint: format!("id@{{ shape: {alias} }}"),
        icon_shape: icon.to_string(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: vec![("label".to_string(), s(label)), ("shape".to_string(), s(alias))],
        },
    }
}

/// The Global block: a task node written inside the `global` block (created on first use, then
/// reused). `region` is the keyword of the non-semantic container (`alp-graphlike` `add_element`).
fn global_block_item() -> PaletteItem {
    PaletteItem {
        id: "containers:global".to_string(),
        name: "Global block".to_string(),
        aliases: ["shared", "global", "context"].map(String::from).to_vec(),
        syntax_hint: "global … end".to_string(),
        icon_shape: "rounded".to_string(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: vec![
                ("region".to_string(), s("global")),
                ("shape".to_string(), s("task")),
                ("label".to_string(), s("Shared")),
            ],
        },
    }
}

fn agent_palette() -> Palette {
    let blocks = PaletteSection {
        title: "Agent building blocks".to_string(),
        items: vec![
            block("task", "Task", "Task", &["step", "agent"], "rounded"),
            block("tool", "Tool", "tool_name", &["function", "call"], "fr-rect"),
            block("input", "Input", "Input", &["parameter", "argument"], "lean-r"),
            block("decision", "Decision", "Decision?", &["branch", "if"], "diam"),
            block("refdoc", "Reference doc", "Reference", &["document", "context"], "lin-doc"),
            block("action", "Action", "Action", &["effect", "side effect"], "hex"),
        ],
    };
    let containers = PaletteSection {
        title: "Containers".to_string(),
        items: vec![
            container_item(
                "containers:flow",
                "Flow (agent)",
                &["agent", "group", "container"],
                "flow id[\"Label\"] … end",
                "flow",
                vec![("title".to_string(), s("Flow"))],
            ),
            global_block_item(),
        ],
    };
    let integration = PaletteSection {
        title: "Integration".to_string(),
        items: vec![PaletteItem {
            id: "integration:connector".to_string(),
            name: "Connector".to_string(),
            aliases: vec!["api".to_string(), "mcp".to_string(), "service".to_string()],
            syntax_hint: "connector id[\"Label\"]".to_string(),
            icon_shape: "cyl".to_string(),
            action: PaletteAction::AddElement {
                kind: ElementKind::new("connector"),
                props: vec![("label".to_string(), s("Connector"))],
            },
        }],
    };
    let mut edges = edge_items(&["arrow", "dotted", "cross-end"]);
    for (item, name) in edges.iter_mut().zip([
        ("Sequence", "-->"),
        ("Reference", "-.-"),
        ("Failure", "--x"),
    ]) {
        item.name = name.0.to_string();
        item.syntax_hint = name.1.to_string();
    }
    let more = PaletteSection {
        title: "More shapes…".to_string(),
        items: alp_graphlike::palette::shape_sections(&[])
            .into_iter()
            .flat_map(|sec| sec.items)
            .collect(),
    };
    Palette {
        sections: vec![
            blocks,
            containers,
            integration,
            PaletteSection {
                title: "Edges".to_string(),
                items: edges,
            },
            more,
        ],
    }
}

fn text_fields(keys: &[(&str, &str)]) -> Vec<Field> {
    keys.iter()
        .map(|(k, l)| field(k, l, FieldType::Text))
        .collect()
}

fn agent_inspector() -> InspectorSchema {
    let mut node_extra = text_fields(&[
        ("description", "Description"),
        ("instruction", "Instruction"),
        ("model", "Model"),
        ("params", "Parameters"),
        ("returns", "Returns"),
        ("value", "Value"),
        ("example", "Example"),
        ("connectorRef", "Connector reference"),
    ]);
    // Any other `key: value` pair of the node's `@{ }` block, kept as written.
    node_extra.push(field(
        "extra_meta",
        "Extra metadata",
        FieldType::Lines { add: "key: value".to_owned() },
    ));
    let mut flow = vec![
        field("id", "Id", FieldType::Identifier),
        field("title", "Label", FieldType::Text),
    ];
    flow.extend(text_fields(&[("instruction", "Instruction"), ("model", "Model")]));
    flow.push(field("collapsed", "Collapsed", FieldType::Bool));
    flow.extend(text_fields(&[("algorithm", "ELK algorithm (stored, not used)")]));
    let mut connector = vec![
        field("id", "Id", FieldType::Identifier),
        field("label", "Label", FieldType::Text),
    ];
    connector.extend(text_fields(&[("protocol", "Protocol"), ("endpoint", "Endpoint")]));
    InspectorSchema {
        sections: vec![
            section("Node", &["node"], node_fields()),
            section("Agent details", &["node"], node_extra),
            section("Connector", &["connector"], connector),
            section("Edge", &["edge"], agent_edge_fields()),
            section("Animation", &["edge"], animation_fields()),
            section("Flow", &["flow"], flow),
            diagram_section(
                "Agentflow",
                vec![direction_field()],
            ),
        ],
    }
}

// ---- the kind ----------------------------------------------------------------------------------

/// The Agentflow diagram type.
struct Agentflow;

impl DiagramKind for Agentflow {
    fn id(&self) -> DiagramTypeId {
        DIALECT.id
    }
    fn display_name(&self) -> &'static str {
        "Agentflow"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["agentflow", "agentflow-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["flow", "global", "connector", "end", "classDef", "class", "style", "linkStyle", "click"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["agent", "ai agent", "llm", "workflow"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "agentflow",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::new(12, 0, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/agentflow.html"
    }
    fn grid_capable(&self) -> bool {
        true
    }
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        alp_graphlike::parse(&DIALECT, input)
    }
    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        alp_graphlike::plan(before, cst, cmd)
    }
    fn templates(&self) -> &'static [Template] {
        TEMPLATES
    }
    fn palette(&self) -> Palette {
        agent_palette()
    }
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        let key = if icon_shape == "containers:flow" {
            "subgraph"
        } else {
            icon_shape
        };
        alp_graphlike::icon_scene(key)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        agent_inspector()
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        let Some(g) = model.as_any().downcast_ref::<GraphModel>() else {
            return Geometry::default();
        };
        let (v, c) = view(g, true);
        // A member that was hidden and is shown again still has its parked zero-size rectangle:
        // lay everything out afresh rather than treat it as fixed.
        let parked = g.nodes.values().any(|n| {
            !c.owner.contains_key(&n.name)
                && opts
                    .fixed
                    .rects
                    .get(&n.eid)
                    .is_some_and(|r| r.width() < 1.0 && r.height() < 1.0)
        });
        let mut geometry = if parked {
            alp_graphlike::auto_layout(
                &v,
                &LayoutOptions {
                    measurer: opts.measurer,
                    node_spacing: opts.node_spacing,
                    rank_spacing: opts.rank_spacing,
                    fixed: opts.fixed,
                    place: &[],
                },
            )
        } else {
            alp_graphlike::auto_layout(&v, opts)
        };
        park_hidden(g, &c, &mut geometry);
        geometry
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(g) = model.as_any().downcast_ref::<GraphModel>() {
            let (v, _) = view(g, true);
            alp_graphlike::reroute(&v, geometry, measurer);
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        let Some(g) = model.as_any().downcast_ref::<GraphModel>() else {
            return Scene::new();
        };
        let theme = cx.theme();
        let (mut v, _) = view(g, false);
        paint_kinds(&mut v, &theme);
        alp_graphlike::build_scene(&v, geometry, cx, &HOOKS)
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Agentflow;

#[cfg(test)]
mod tests {
    use super::*;
    use alp_core::model::SerializeStyle;
    use alp_core::ElementId;
    use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
    use alp_mermaid_common::preamble::parse_preamble;
    use alp_render::text::ApproxMeasurer;

    struct Parsed {
        m: GraphModel,
        cst: Cst,
        diags: Vec<Diagnostic>,
    }

    impl Parsed {
        fn errors(&self) -> Vec<&Diagnostic> {
            self.diags
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect()
        }
        fn has(&self, code: &str) -> bool {
            self.diags.iter().any(|d| d.code == code)
        }
    }

    fn config() -> EffectiveConfig {
        let empty = serde_json::json!({});
        EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &empty,
                directives: &empty,
                site: &empty,
            },
            &KIND.defaults(),
        )
    }

    fn parse(src: &str) -> Parsed {
        let pre = parse_preamble(src);
        let cfg = config();
        let input = ParseInput {
            src,
            body_start: pre.body_start,
            preamble: &pre,
            config: &cfg,
            base: None,
        };
        match KIND.parse(&input) {
            ParseOutcome::Parsed(o) => {
                let m = o
                    .model
                    .expect("model")
                    .as_any()
                    .downcast_ref::<GraphModel>()
                    .expect("graph model")
                    .clone();
                // The analysis pipeline adds `validate()` to the parser's diagnostics.
                let mut diags = o.diagnostics;
                diags.extend(m.validate());
                diags.sort_by_key(|d| (d.span.start, d.span.end));
                Parsed {
                    m,
                    cst: o.cst.expect("cst"),
                    diags,
                }
            }
            ParseOutcome::NotYetImplemented => panic!("agentflow has a parser"),
        }
    }

    fn canon(src: &str) -> String {
        parse(src).m.serialize(&SerializeStyle::default())
    }

    fn eid(m: &GraphModel, name: &str) -> ElementId {
        m.resolve(name).expect(name)
    }

    /// Apply the planned edits of `cmd` to `src`; panics when there is no minimal plan.
    fn run(src: &str, cmd: &ModelCommand) -> String {
        let p = parse(src);
        let edits = KIND
            .plan_edits(&p.m, &p.cst, cmd)
            .unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
        let mut out = src.to_string();
        for e in edits.iter().rev() {
            out.replace_range(e.range.clone(), &e.new_text);
        }
        out
    }

    fn set(m: &GraphModel, name: &str, key: &str, v: PropValue) -> ModelCommand {
        ModelCommand::SetProperty {
            ids: vec![eid(m, name)],
            key: key.into(),
            value: v,
        }
    }

    const SRC: &str = "agentflow-beta TB\n  connector api[\"API\"]\n  api@{ protocol: \"http\" }\n  flow team[\"Team\"]\n    a[\"A\"]@{ shape: task, model: \"m1\" }\n    b[\"B\"]@{ shape: tool, connectorRef: \"api.run\" }\n    a --> b\n  end\n  c[\"C\"]@{ shape: refdoc }\n  b -.- c\n";

    #[test]
    fn corpus_documents_parse_and_serialize_idempotently() {
        let mut failures = Vec::new();
        for f in alp_testkit::corpus::list("agentflow") {
            let invalid = alp_testkit::corpus::invalid("agentflow")
                .iter()
                .any(|(n, _)| *n == f.name);
            let p = parse(&f.text);
            if invalid {
                assert!(!p.errors().is_empty(), "{}", f.name);
                continue;
            }
            if !p.errors().is_empty() {
                failures.push(format!("{}: {:?}", f.name, p.errors()));
                continue;
            }
            let once = p.m.serialize(&SerializeStyle::default());
            if canon(&once) != once {
                failures.push(format!("{}: not idempotent", f.name));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    fn summary(m: &GraphModel) -> String {
        let els = m.elements();
        let name = |id: ElementId| {
            els.iter()
                .find(|e| e.id == id)
                .and_then(|e| e.mermaid_id.clone())
                .unwrap_or_else(|| "?".into())
        };
        let mut out = String::new();
        for e in &els {
            let parent = e.parent.map_or("-".to_string(), name);
            let ends = e
                .ends
                .map_or(String::new(), |(a, b)| format!(" {} => {}", name(a), name(b)));
            let shape = m
                .property(e.id, "shape")
                .map_or(String::new(), |v| format!(" {v:?}"));
            out.push_str(&format!(
                "  {} {} {:?} in {}{ends}{shape}\n",
                e.kind.0,
                e.mermaid_id.as_deref().unwrap_or(&e.layout_key),
                e.label,
                parent
            ));
        }
        out
    }

    /// The element summary of every corpus document, kept in `snapshots/corpus_summary.txt` (the
    /// crate has no `insta` dependency). Review the diff after a change; regenerate with
    /// `ALPANA_UPDATE_SNAPSHOTS=1 cargo test -p alp-diagrams agentflow::`.
    #[test]
    fn corpus_model_summary_snapshot() {
        let mut out = String::new();
        for f in alp_testkit::corpus::list("agentflow") {
            let p = parse(&f.text);
            let warnings = p.diags.len() - p.errors().len();
            out.push_str(&format!(
                "== {} ({} errors, {warnings} warnings)\n",
                f.name,
                p.errors().len()
            ));
            out.push_str(&summary(&p.m));
        }
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/agentflow/snapshots/corpus_summary.txt"
        );
        if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &out).unwrap();
        }
        let want = std::fs::read_to_string(path)
            .expect("run with ALPANA_UPDATE_SNAPSHOTS=1 to create the snapshot");
        assert!(
            want == out,
            "the corpus summary changed; review it, then regenerate the snapshot\n{out}"
        );
    }

    #[test]
    fn both_headers_parse_and_the_written_one_is_kept() {
        for header in ["agentflow-beta", "agentflow"] {
            let src = format!("{header} LR\n    a --> b\n");
            let p = parse(&src);
            assert!(p.errors().is_empty(), "{header}");
            assert_eq!(canon(&src), src, "{header}");
        }
        assert_eq!(DIALECT.new_header, "agentflow-beta");
        assert!(KIND.templates().iter().all(|t| t.source.starts_with("agentflow-beta")));
    }

    #[test]
    fn templates_parse_without_diagnostics() {
        for t in KIND.templates() {
            let p = parse(t.source);
            assert!(p.diags.is_empty(), "{}: {:?}", t.name, p.diags);
        }
    }

    #[test]
    fn alias_open_metadata_connectors_and_global_round_trip() {
        let src = "agentflow-beta TB\n    connector api[\"API\"]\n    api@{ protocol: \"http\", endpoint: \"https://x.example\" }\n    global\n        guide[\"Guide\"]@{ shape: refdoc }\n    end\n    flow f[\"F\"]\n        t[\"T\"]@{ shape: tool, connectorRef: \"api.go\", custom_key: 42, params: \"a :: B\" }\n        t -.- guide\n    end\n";
        let p = parse(src);
        assert!(p.errors().is_empty(), "{:?}", p.diags);
        assert_eq!(p.m.nodes["t"].alias.as_deref(), Some("tool"));
        assert_eq!(p.m.nodes["api"].keyword, Some("connector"));
        assert_eq!(p.m.nodes["guide"].parent, None, "global does not adopt its nodes");
        let out = canon(src);
        assert!(out.contains("t@{ shape: tool, label: \"T\", connectorRef: \"api.go\", custom_key: 42, params: \"a :: B\" }"), "{out}");
        assert!(out.contains("    global\n        guide@{ shape: refdoc, label: \"Guide\" }\n    end\n"), "{out}");
        assert!(out.contains("connector api@{ label: \"API\", protocol"), "{out}");
        assert_eq!(canon(&out), out);
    }

    #[test]
    fn multi_line_metadata_blocks_keep_their_keys() {
        let src = "agentflow-beta TB\n  s[\"S\"]@{\n    shape: tool,\n    returns: \"Hits\",\n    zzz: 1\n  }\n";
        let p = parse(src);
        assert!(p.errors().is_empty(), "{:?}", p.diags);
        assert_eq!(p.m.property(eid(&p.m, "s"), "returns"), Some(PropValue::Str("Hits".into())));
        assert_eq!(p.m.property(eid(&p.m, "s"), "zzz"), Some(PropValue::Str("1".into())));
        let out = canon(src);
        assert!(out.find("returns").unwrap() < out.find("zzz").unwrap(), "{out}");
    }

    #[test]
    fn semantic_diagnostics() {
        let p = parse(SRC);
        assert!(p.errors().is_empty(), "{:?}", p.diags);
        assert!(p.diags.is_empty(), "the sample is clean: {:?}", p.diags);

        let p = parse("agentflow-beta TB\n  a[\"A\"]\n  b[\"B\"]\n  a -.- b\n");
        assert!(p.has("reference-target"), "{:?}", p.diags);

        let p = parse("agentflow-beta TB\n  t[\"T\"]@{ shape: tool, connectorRef: \"nowhere.run\" }\n");
        assert!(p.has("connector-ref-unresolved"), "{:?}", p.diags);

        let p = parse("agentflow-beta TB\n  a --> b\n  a ==> b\n  a <--> b\n  a --- b\n");
        assert_eq!(
            p.diags.iter().filter(|d| d.code == "edge-operator-unsupported").count(),
            3,
            "{:?}",
            p.diags
        );

        let p = parse("agentflow-beta TB\n  a[\"A\"]@{ shape: circle }\n");
        assert!(p.has("shape-removed") && p.errors().is_empty(), "{:?}", p.diags);

        let p = parse("agentflow-beta TB\n  a[\"A\"]@{ shape: task, __proto__: x, keep: 1 }\n");
        assert_eq!(
            p.diags.iter().filter(|d| d.code == "unknown-metadata-key").count(),
            1,
            "{:?}",
            p.diags
        );

        let p = parse("agentflow-beta TB\n  flow\n    a\n  end\n");
        assert!(!p.errors().is_empty(), "a flow needs an id");

        // The syntax errors mmdc also reports.
        let p = parse("agentflow-beta TB\n  flow f[\"F\"]\n    a[\"A\"]\n");
        assert!(p.has("unterminated-subgraph"), "{:?}", p.diags);
        let p = parse("agentflow-beta TB\n  subgraph s[\"S\"]\n    a[\"A\"]\n  end\n");
        assert!(!p.errors().is_empty(), "`subgraph` is not an Agentflow keyword");
        let p = parse("flowchart TD\n  a --> b\n");
        assert!(!p.errors().is_empty(), "another header is an error");
    }

    #[test]
    fn minimal_edits_change_one_line() {
        let p = parse(SRC);
        let out = run(SRC, &set(&p.m, "a", "label", PropValue::Str("Alpha".into())));
        assert_eq!(out, SRC.replace("a[\"A\"]", "a[Alpha]"));

        // A convention key is replaced in place, a new one is appended to the `@{ }` block.
        let out = run(SRC, &set(&p.m, "a", "model", PropValue::Str("m2".into())));
        assert_eq!(out, SRC.replace("model: \"m1\"", "model: m2"));
        let out = run(SRC, &set(&p.m, "a", "description", PropValue::Str("Does A".into())));
        assert_eq!(
            out,
            SRC.replace("model: \"m1\" }", "model: \"m1\", description: \"Does A\" }")
        );

        // The alias is written, never the canonical key.
        let out = run(SRC, &set(&p.m, "a", "shape", PropValue::Str("decision".into())));
        assert_eq!(out, SRC.replace("shape: task", "shape: decision"));

        // Collapsing a flow adds one `@{ view: collapsed }` line, expanding it removes it.
        let out = run(SRC, &set(&p.m, "team", "collapsed", PropValue::Bool(true)));
        assert_eq!(out.lines().count(), SRC.lines().count() + 1, "{out}");
        assert!(out.contains("team@{ view: collapsed }"), "{out}");
        let again = parse(&out);
        let back = run(&out, &set(&again.m, "team", "collapsed", PropValue::Bool(false)));
        assert_eq!(back, SRC);
    }

    fn layout(src: &str) -> (GraphModel, Geometry) {
        let p = parse(src);
        let g = KIND.auto_layout(
            &p.m,
            &LayoutOptions {
                measurer: &ApproxMeasurer,
                node_spacing: 50.0,
                rank_spacing: 50.0,
                fixed: &Geometry::default(),
                place: &[],
            },
        );
        (p.m, g)
    }

    fn scene(m: &GraphModel, g: &Geometry) -> Scene {
        let cfg = config();
        let preview = HashMap::new();
        KIND.build_scene(
            m,
            g,
            &SceneContext {
 styles: alp_core::no_styles(),
                lod: alp_render::Lod::Full,
                visible: None,
                preview: &preview,
                measurer: &ApproxMeasurer,
                config: &cfg,
            },
        )
    }

    fn texts(s: &Scene) -> Vec<String> {
        s.prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_collapsed_flow_is_one_box_with_redirected_edges() {
        let src = "agentflow-beta TB\n  start[\"Start\"]\n  flow f[\"Inner flow\"]\n    a[\"A\"]\n    b[\"B\"]\n    a --> b\n  end\n  f@{ view: collapsed }\n  start --> a\n  b --> done[\"Done\"]\n";
        let (m, g) = layout(src);
        let flow = g.rects[&eid(&m, "f")];
        for n in ["a", "b"] {
            let r = g.rects[&eid(&m, n)];
            assert!(r.width() < 1.0 && r.height() < 1.0, "{n} is parked: {r:?}");
        }
        for (i, e) in m.edges.iter().enumerate() {
            let inside = e.from == "a" && e.to == "b";
            assert_eq!(g.routes.contains_key(&e.eid), !inside, "edge {i}: {} -> {}", e.from, e.to);
        }
        assert!(flow.width() > 20.0 && flow.height() > 20.0);
        let t = texts(&scene(&m, &g));
        assert!(t.contains(&"Inner flow".to_string()), "{t:?}");
        assert!(!t.contains(&"A".to_string()) && !t.contains(&"B".to_string()), "{t:?}");
        // Expanding the flow lays every member out afresh.
        let (m2, g2) = layout(&src.replace("  f@{ view: collapsed }\n", ""));
        for n in ["a", "b"] {
            assert!(g2.rects[&eid(&m2, n)].width() > 20.0, "{n}");
        }
    }

    #[test]
    fn global_nodes_are_tagged_and_kinds_and_badges_are_drawn() {
        let src = "agentflow-beta TB\n  global\n    g[\"Shared\"]@{ shape: refdoc }\n  end\n  t[\"T\"]@{ shape: tool, model: \"gpt\" }\n  t -.- g\n";
        let (m, g) = layout(src);
        let t = texts(&scene(&m, &g));
        assert!(t.contains(&"global".to_string()), "{t:?}");
        assert!(t.contains(&"gpt".to_string()), "the model badge: {t:?}");
    }

    #[test]
    fn every_palette_item_and_inspector_field_is_wired() {
        let pal = KIND.palette();
        let mut ids = HashSet::new();
        for item in pal.sections.iter().flat_map(|s| &s.items) {
            assert!(ids.insert(item.id.clone()), "duplicate palette id {}", item.id);
            assert!(item.id.contains(':'), "{}", item.id);
            assert!(KIND.icon_scene(&item.icon_shape).is_some(), "icon of {}", item.id);
        }
        for want in ["agent:task", "agent:tool", "containers:flow", "containers:global", "integration:connector", "edge:arrow", "edge:dotted", "edge:cross-end"] {
            assert!(ids.contains(want), "{want}");
        }
        let schema = KIND.inspector_schema();
        let keys: Vec<&str> = schema
            .sections
            .iter()
            .flat_map(|s| s.fields.iter().map(|f| f.key.as_str()))
            .collect();
        for k in [
            "description", "instruction", "model", "params", "returns", "value", "example",
            "connectorRef", "protocol", "endpoint", "algorithm", "collapsed",
        ] {
            assert!(keys.contains(&k), "{k}");
        }
    }

    /// Every template and the Agentflow-specific shapes render in the pinned `mmdc`.
    #[test]
    #[ignore = "oracle"]
    fn oracle_templates_render() {
        if !alp_testkit::oracle_available() {
            eprintln!("SKIP: oracle not installed");
            return;
        }
        let mut sources: Vec<String> = KIND.templates().iter().map(|t| t.source.to_string()).collect();
        sources.push(canon(SRC));
        for r in alp_testkit::render_batch(&sources) {
            assert!(r.is_ok(), "{r:?}");
        }
    }
}


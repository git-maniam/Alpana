//! Flowchart: header `flowchart`, `graph`.
//!
//! Official docs: <https://mermaid.js.org/syntax/flowchart.html>
//!
//! The grammar, model, serializer, edit planner, layout adapter, scene and shape catalogue live
//! in `alp-graphlike` (ADR-0010); this file is the Flowchart [`Dialect`], the `DiagramKind`
//! implementation, the templates and the composition of the palette and the inspector from
//! the `alp-graphlike` builders. Tests are in `flowchart/tests.rs` and
//! `tests/flowchart_parse.rs`.
//!
//! Parsing: lossless CST plus the semantic model with every source span recorded.
//!
//! Supported: headers `flowchart`, `graph`, `flowchart-elk` (deprecated, warns) with an optional
//! direction; every shape of Appendix A as classic delimiters or `id@{ shape: x, label: "..." }`
//! (aliases included); all edge operators (line styles, `<`/`o`/`x` markers, length variants),
//! pipe and inline labels, edge ids (`e1@-->`) and edge metadata (`e1@{ animate: true }`); `&`
//! fans and chains; `:::class` marks; `subgraph ... end` (nested, id, `[title]`, quoted title,
//! `direction`, `id@{ view: collapsed }`, generated `subGraphN` ids); `classDef`, `class`,
//! `style`, `linkStyle` (default or indices, `interpolate`), `click` (recorded, never executed),
//! `accTitle`/`accDescr` (line and block form), `%%` comments and `;` terminators. Grid
//! placement keys (`row`, `column`, `horizontalAlign`, `verticalAlign`) are accepted as node and
//! subgraph metadata.
//! Unterminated subgraphs, quotes, brackets and `@{` blocks, stray `end` and unknown statements
//! are reported with a span and kept verbatim (`Passthrough`, an `ERROR` CST node).
//! Limits: input of at most 10 MB, subgraph nesting of at most 1,000.
//! Unsupported: `style`/`class` targets other than ids (no ranges), multi-line `click` forms.
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ModelCommand, PropValue};
use alp_core::schema::{InspectorSchema, Palette, PaletteSection};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, LayoutOptions,
    ParseInput, ParseOutcome, SceneContext, Since, SyntaxStatus, TextMeasurerRef,
};
use alp_graphlike::palette::{
    animation_fields, choices, container_fields, container_item, diagram_section, direction_field,
    edge_fields, edge_items, field, icon_fields, node_fields, section, shape_sections,
};
use alp_graphlike::{ContainerKw, Dialect, GraphModel, IdRule, MetaPolicy, SceneHooks};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;

mod import;
#[cfg(test)]
mod tests;

/// Words that must not be used as generated or renamed ids.
const RESERVED: &[&str] = &[
    "end",
    "graph",
    "flowchart",
    "flowchart-elk",
    "subgraph",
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

/// The Flowchart grammar: the graph-like engine with Mermaid's flowchart rules.
pub static DIALECT: Dialect = Dialect {
    id: DiagramTypeId("flowchart"),
    headers: &["flowchart", "graph", "flowchart-elk"],
    new_header: "flowchart",
    header_warnings: &[(
        "flowchart-elk",
        "flowchart-elk-deprecated",
        "`flowchart-elk` is deprecated; use `flowchart` with the ELK layout in the config.",
    )],
    containers: &[ContainerKw {
        keyword: "subgraph",
        id: IdRule::Optional,
        semantic: true,
        element_kind: "subgraph",
    }],
    keyword_nodes: &[],
    shape_aliases: &[],
    meta: MetaPolicy::Closed {
        node: &[
            "shape",
            "label",
            "icon",
            "form",
            "pos",
            "h",
            "w",
            "img",
            "constraint",
        ],
        edge: &["animate", "animation", "curve", "step"],
        container: &["view"],
    },
    grid_inline: true,
    reserved_ids: RESERVED,
    id_prefix: ("", ""),
    validate_extra: None,
    edge_operators: None,
};

const TEMPLATES: &[Template] = &[
    Template {
        name: "Decision",
        source: "flowchart TD\n    start([Start]) --> check{Is it ready?}\n    check -->|Yes| done([Done])\n    check -->|No| work[Keep working]\n    work --> check\n",
    },
    Template {
        name: "Process with phases",
        source: "flowchart LR\n    subgraph plan [Plan]\n        idea[Idea] --> spec[Write spec]\n    end\n    subgraph build [Build]\n        code[Code] --> test[Test]\n    end\n    spec --> code\n    test --> ship([Ship])\n",
    },
];

/// The Flowchart diagram type.
struct Flowchart;

impl DiagramKind for Flowchart {
    fn id(&self) -> DiagramTypeId {
        DIALECT.id
    }
    fn display_name(&self) -> &'static str {
        "Flowchart"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn import_graph(&self, g: &alp_core::ImportGraph) -> Option<String> {
        Some(import::flowchart_text(g))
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
        &["flowchart", "graph"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["process", "flow"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "flowchart",
            theme: "redux-color",
            look: "neo",
            layout: "elk",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/flowchart.html"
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
        let containers = PaletteSection {
            title: "Containers".to_string(),
            items: vec![container_item(
                "subgraph",
                "Subgraph",
                &["group", "container"],
                "subgraph … end",
                "subgraph",
                vec![("title".to_string(), PropValue::Str("Subgraph".to_string()))],
            )],
        };
        let edges = PaletteSection {
            title: "Edges".to_string(),
            items: edge_items(&[]),
        };
        let mut sections = shape_sections(&[]);
        sections.push(containers);
        sections.push(edges);
        Palette { sections }
    }
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        alp_graphlike::icon_scene(icon_shape)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section("Node", &["node"], node_fields()),
                section(
                    "Appearance",
                    &["node"],
                    vec![
                        field("style.fill", "Fill", alp_core::schema::FieldType::Color),
                        field("style.stroke", "Stroke", alp_core::schema::FieldType::Color),
                        field(
                            "style.width",
                            "Stroke width",
                            alp_core::schema::FieldType::Int { min: 1, max: 8 },
                        ),
                        field(
                            "style.dash",
                            "Line style",
                            choices(&[
                                ("default", "Default"),
                                ("solid", "Solid"),
                                ("dashed", "Dashed"),
                                ("dotted", "Dotted"),
                            ]),
                        ),
                    ],
                ),
                section(
                    "Text",
                    &["node"],
                    vec![
                        field(
                            "style.weight",
                            "Weight",
                            choices(&[("regular", "Regular"), ("bold", "Bold")]),
                        ),
                        field(
                            "style.fontSize",
                            "Size",
                            choices(&[
                                ("12", "12 px"),
                                ("14", "14 px"),
                                ("15", "15 px"),
                                ("16", "16 px"),
                            ]),
                        ),
                        field(
                            "style.align",
                            "Alignment",
                            choices(&[("left", "Left"), ("center", "Centre"), ("right", "Right")]),
                        ),
                    ],
                ),
                section("Icon and image", &["node"], icon_fields()),
                section("Edge", &["edge"], edge_fields()),
                section("Animation", &["edge"], animation_fields()),
                section("Subgraph", &["subgraph"], container_fields()),
                diagram_section("Flowchart", vec![direction_field()]),
            ],
        }
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<GraphModel>() {
            Some(f) => alp_graphlike::auto_layout(f, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(f) = model.as_any().downcast_ref::<GraphModel>() {
            alp_graphlike::reroute(f, geometry, measurer);
        }
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<GraphModel>() {
            Some(f) => alp_graphlike::build_scene(f, geometry, cx, &SceneHooks::NONE),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Flowchart;

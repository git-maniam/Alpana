//! Read-only Python generated from a validated model (spec §9.8, ADR-0025, ADR-0027).
//!
//! The program is built from [`DiagramModel::elements`] only, so no diagram type is named here:
//! a type opts in with [`DiagramKind::python_target`]. This module turns the model into the plain
//! data of [`alp_dac::graph::GraphSpec`]; the text of the program, with every label as a quoted
//! ASCII literal, is written by [`alp_dac::graph::graph_program`]. Nothing from a document is ever
//! executed or passed through as code, and the one thing the Render preview runs is the
//! [`GeneratedProgram`] returned by [`program_for_model`].

use alp_core::model::PropValue;
use alp_core::{DiagramKind, DiagramModel, EditingParadigm, ElementId, ElementRef, PythonTarget};
use alp_dac::graph::{
    graph_program, Direction, GeneratedProgram, GraphSpec, GraphTarget, SpecCluster, SpecNode,
};
use std::collections::HashMap;

/// The program for `model`, or `None` for a type that has no Python.
#[must_use]
pub fn program_for_model(
    kind: &dyn DiagramKind,
    model: &dyn DiagramModel,
) -> Option<GeneratedProgram> {
    let target = match kind.python_target() {
        PythonTarget::Unavailable => return None,
        PythonTarget::Diagrams => GraphTarget::Diagrams,
        PythonTarget::Graphviz => GraphTarget::Graphviz,
    };
    let spec = spec_from_model(model, kind.paradigm() == EditingParadigm::Hierarchy);
    Some(graph_program(&spec, target))
}

/// The Python of `model`, or a comment saying why there is none.
#[must_use]
pub fn for_model(kind: &dyn DiagramKind, model: &dyn DiagramModel) -> String {
    program_for_model(kind, model).map_or_else(
        || unavailable(kind.display_name()),
        |p| p.as_str().to_owned(),
    )
}

/// The program for a whole document: its model plus the shapes of other kinds stored in its
/// layout block (ADR-0028), each as a node, and the connectors that touch them as edges.
/// `None` for a type that has no Python or while the document has no valid model.
#[must_use]
pub fn program_for_document(engine: &crate::DocumentEngine) -> Option<GeneratedProgram> {
    let kind = engine.kind()?;
    let model = engine.model()?;
    let target = match kind.python_target() {
        PythonTarget::Unavailable => return None,
        PythonTarget::Diagrams => GraphTarget::Diagrams,
        PythonTarget::Graphviz => GraphTarget::Graphviz,
    };
    let (mut spec, node_at) =
        spec_with_index(&**model, kind.paradigm() == EditingParadigm::Hierarchy);
    let mut foreign_at: HashMap<String, usize> = HashMap::new();
    for (key, f) in &engine.sidecar().foreign {
        foreign_at.insert(key.clone(), spec.nodes.len());
        spec.nodes.push(SpecNode {
            key: None,
            label: if f.label.is_empty() {
                f.name.clone()
            } else {
                f.label.clone()
            },
            lines: Vec::new(),
            icon: None,
            cluster: None,
        });
    }
    let by_key: HashMap<&str, ElementId> = engine
        .elements()
        .iter()
        .map(|e| (e.layout_key.as_str(), e.id))
        .collect();
    let end = |k: &str| {
        foreign_at
            .get(k)
            .copied()
            .or_else(|| node_at.get(by_key.get(k)?).copied())
    };
    for l in engine.sidecar().foreign_links.values() {
        if let (Some(a), Some(b)) = (end(&l.from), end(&l.to)) {
            // A link that only has a start marker points from `to` to `from`.
            let (a, b) = if l.end == "none" && l.start != "none" {
                (b, a)
            } else {
                (a, b)
            };
            spec.edges.push((a, b, l.label.clone().unwrap_or_default()));
        }
    }
    Some(graph_program(&spec, target))
}

/// The Python of a document, or a comment saying why there is none.
#[must_use]
pub fn for_document(engine: &crate::DocumentEngine) -> String {
    match (engine.kind(), program_for_document(engine)) {
        (_, Some(p)) => p.as_str().to_owned(),
        (Some(k), None) => unavailable(k.display_name()),
        (None, None) => String::new(),
    }
}

/// The comment shown for a type that has no Python.
#[must_use]
pub fn unavailable(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    format!(
        "# Python is not available for {name} diagrams: Alpana generates Python only for\n# node-and-edge types.\n"
    )
}

/// Nodes, clusters and edges of a model, in source order. `tree`: the type is an outline (Mindmap,
/// Tree View): every element is then a node, joined to its parent by an edge, read left to right.
fn spec_from_model(model: &dyn DiagramModel, tree: bool) -> GraphSpec {
    spec_with_index(model, tree).0
}

/// [`spec_from_model`] and the node index of each element.
fn spec_with_index(model: &dyn DiagramModel, tree: bool) -> (GraphSpec, HashMap<ElementId, usize>) {
    let text = |id, key: &str| match model.property(id, key) {
        Some(PropValue::Str(s)) => Some(s),
        _ => None,
    };
    let direction = match model.diagram_property("direction") {
        Some(PropValue::Str(d)) => Direction::parse(&d),
        _ if tree => Direction::LeftRight,
        _ => Direction::TopBottom,
    };
    // Parents are element ids until every node and cluster has an index.
    let mut nodes: Vec<(ElementId, Option<ElementId>, SpecNode)> = Vec::new();
    let mut clusters: Vec<(ElementId, Option<ElementId>, SpecCluster)> = Vec::new();
    let mut edges: Vec<(ElementId, ElementId, String)> = Vec::new();
    for e in model.elements() {
        let ElementRef {
            id,
            kind,
            mermaid_id,
            label: shown,
            parent,
            ends,
            is_container,
            ..
        } = e;
        // A title line names the drawing; it is not a box in it.
        if kind.0 == "title" {
            continue;
        }
        if let Some((from, to)) = ends {
            edges.push((from, to, shown));
            continue;
        }
        let shown = if shown.is_empty() {
            text(id, "label")
                .or_else(|| mermaid_id.clone())
                .unwrap_or_default()
        } else {
            shown
        };
        if tree {
            if let Some(p) = parent {
                edges.push((p, id, String::new()));
            }
        }
        if is_container && !tree {
            clusters.push((
                id,
                parent,
                SpecCluster {
                    label: shown,
                    parent: None,
                },
            ));
            continue;
        }
        let lines = text(id, "members")
            .or_else(|| text(id, "attributes"))
            .map(|t| {
                t.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        nodes.push((
            id,
            if tree { None } else { parent },
            SpecNode {
                key: mermaid_id,
                label: shown,
                lines,
                icon: text(id, "icon"),
                cluster: None,
            },
        ));
    }
    let cluster_at: HashMap<ElementId, usize> = clusters
        .iter()
        .enumerate()
        .map(|(i, (id, _, _))| (*id, i))
        .collect();
    let node_at: HashMap<ElementId, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, (id, _, _))| (*id, i))
        .collect();
    let spec = GraphSpec {
        direction,
        nodes: nodes
            .into_iter()
            .map(|(_, parent, mut n)| {
                n.cluster = parent.and_then(|p| cluster_at.get(&p).copied());
                n
            })
            .collect(),
        clusters: clusters
            .into_iter()
            .map(|(_, parent, mut c)| {
                c.parent = parent.and_then(|p| cluster_at.get(&p).copied());
                c
            })
            .collect(),
        // An edge that ends at a group is not drawn.
        edges: edges
            .into_iter()
            .filter_map(|(a, b, t)| Some((*node_at.get(&a)?, *node_at.get(&b)?, t)))
            .collect(),
    };
    (spec, node_at)
}

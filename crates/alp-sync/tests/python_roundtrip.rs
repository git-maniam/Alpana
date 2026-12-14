//! Generated Python reads back (spec §9.9): what the app writes, it can read.

use alp_diagrams::registry;
use alp_sync::convert::{is_valid_as, replace_from_graph};
use alp_sync::pipeline::analyze_with;
use alp_sync::python::for_model;
use alp_sync::python_parse::parse;

#[test]
fn every_generated_program_parses_back_with_the_same_shape() {
    let mut checked = 0;
    for k in registry().all() {
        if !k.python_target().is_available() {
            continue;
        }
        for t in k.templates() {
            let Some(model) = analyze_with(t.source, *k).model else {
                continue;
            };
            let elements = model.elements();
            // An outline (Mindmap, Tree View) has no groups: every entry is a node under its parent.
            let tree = k.paradigm() == alp_core::EditingParadigm::Hierarchy;
            let nodes = elements
                .iter()
                .filter(|e| e.ends.is_none() && e.kind.0 != "title" && (tree || !e.is_container))
                .count();
            let groups = elements.iter().filter(|e| e.is_container && !tree).count();
            let edges = elements
                .iter()
                .filter(|e| e.ends.is_some() || (tree && e.parent.is_some()))
                .count();
            let code = for_model(*k, &*model);
            let Ok(p) = parse(&code) else {
                assert_eq!(nodes, 0, "{}: no graph read from\n{code}", k.id());
                continue;
            };
            assert_eq!(p.ignored_total, 0, "{}: {:?}\n{code}", k.id(), p.ignored);
            assert_eq!(p.graph.nodes.len(), nodes, "{} nodes\n{code}", k.id());
            assert_eq!(p.graph.groups.len(), groups, "{} groups\n{code}", k.id());
            // Edges to groups are not drawn by the generator.
            assert!(p.graph.edges.len() <= edges, "{} edges\n{code}", k.id());
            checked += 1;
        }
    }
    assert!(checked >= 10, "only {checked} programs checked");
}

#[test]
fn a_parsed_graph_becomes_a_valid_flowchart_and_keeps_the_preamble() {
    let p = parse(
        "from graphviz import Digraph\ng = Digraph('d', graph_attr={'rankdir': 'LR'})\n\
         g.node('a', label='Start \"x\"')\ng.node('end', label='End')\ng.edge('a', 'end', label='go')\n",
    )
    .unwrap();
    let old = "---\ntitle: Mine\n---\nsequenceDiagram\n    A->>B: hi\n";
    let text = replace_from_graph(old, &p.graph).expect("valid");
    assert!(
        text.starts_with("---\ntitle: Mine\n---\nflowchart LR\n"),
        "{text}"
    );
    assert!(is_valid_as(
        &text,
        alp_diagrams::registry()
            .all()
            .iter()
            .find(|k| k.id().as_str() == "flowchart")
            .unwrap()
            .id()
    ));
    assert!(text.contains("#quot;"), "{text}");
}

#[test]
fn hostile_labels_stay_inside_their_quotes() {
    let p = parse(
        "from graphviz import Digraph\ng = Digraph('d')\n\
         g.node('a', label='x\"]\\n--> evil[\"y')\ng.node('b')\ng.edge('a', 'b')\n",
    )
    .unwrap();
    let text = replace_from_graph("flowchart TD\n", &p.graph).expect("valid");
    assert!(
        is_valid_as(
            &text,
            alp_diagrams::registry()
                .all()
                .iter()
                .find(|k| k.id().as_str() == "flowchart")
                .unwrap()
                .id()
        ),
        "{text}"
    );
    // Two nodes and one edge: the hostile label did not add a node.
    let model = alp_sync::pipeline::analyze(&text).model.expect("parses");
    assert_eq!(model.elements().len(), 3, "{text}");
}

/// The payment-gateway program (`docs/examples/payment_gateway.py`) is the
/// standing regression file for pasted Python: 38 nodes in 17 nested clusters,
/// list fan-out, labelled edges and `-` links, none of it left out.
#[test]
fn the_payment_gateway_example_reads_whole_and_becomes_a_valid_flowchart() {
    let src = include_str!("../../../docs/examples/payment_gateway.py");
    let p = parse(src).expect("parses");
    assert_eq!(p.ignored_total, 0, "{:?}", p.ignored);
    assert_eq!(p.graph.nodes.len(), 38);
    assert_eq!(p.graph.groups.len(), 17);
    assert_eq!(p.graph.edges.len(), 58); // counted by hand from the file
    let text = replace_from_graph("flowchart TD\n", &p.graph).expect("valid");
    let kind = alp_diagrams::registry()
        .all()
        .iter()
        .find(|k| k.id().as_str() == "flowchart")
        .unwrap()
        .id();
    assert!(is_valid_as(&text, kind), "{text}");
}

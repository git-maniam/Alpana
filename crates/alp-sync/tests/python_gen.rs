//! Generated Python (spec §9.8, ADR-0025): which types have it, and what the programs look like.

use alp_core::PythonTarget;
use alp_diagrams::registry;
use alp_sync::pipeline::analyze_with;
use alp_sync::python::for_model;

fn python_of(id: &str, text: &str) -> String {
    let kind = registry()
        .all()
        .iter()
        .find(|k| k.id().as_str() == id)
        .copied()
        .unwrap();
    let model = analyze_with(text, kind).model.expect("parses");
    for_model(kind, &*model)
}

#[test]
fn node_and_edge_types_have_graphviz_and_architecture_has_diagrams() {
    let graphviz = [
        "flowchart",
        "grid_layout",
        "swimlane",
        "agentflow",
        "class",
        "state",
        "er",
        "requirement",
        "usecase",
        "block",
    ];
    for k in registry().all() {
        let id = k.id();
        let want = if graphviz.contains(&id.as_str()) {
            PythonTarget::Graphviz
        } else if id.as_str() == "architecture" {
            PythonTarget::Diagrams
        } else {
            PythonTarget::Unavailable
        };
        assert_eq!(k.python_target(), want, "{id}");
    }
}

#[test]
fn a_flowchart_becomes_a_graphviz_program() {
    let code = python_of(
        "flowchart",
        "flowchart LR\n    a[Start] --> b{Ok?}\n    b -->|yes| c[Done]\n    subgraph s [Group]\n        d[Inner]\n    end\n",
    );
    assert!(code.contains("from graphviz import Digraph"), "{code}");
    assert!(code.contains("\"rankdir\": \"LR\""), "{code}");
    assert!(code.contains("label=\"Start\""), "{code}");
    assert!(code.contains("g.edge(\"n0\", \"n1\")"), "{code}");
    assert!(code.contains("label=\"yes\""), "{code}");
    assert!(code.contains("subgraph(name=\"cluster_0\")"), "{code}");
    assert!(
        code.ends_with("g.render(\"diagram\", cleanup=True)\n"),
        "{code}"
    );
    assert_eq!(code, python_of(
        "flowchart",
        "flowchart LR\n    a[Start] --> b{Ok?}\n    b -->|yes| c[Done]\n    subgraph s [Group]\n        d[Inner]\n    end\n",
    ), "deterministic");
}

#[test]
fn labels_cannot_break_out_of_their_string_literal() {
    let code = python_of(
        "flowchart",
        "flowchart TD\n    a[\"x\\\" + __import__('os') + \\\"y\"] --> b[é]\n",
    );
    for line in code.lines().filter(|l| l.starts_with("g.node")) {
        assert!(line.is_ascii(), "{line}");
    }
    assert!(!code.contains("__import__('os') +"), "{code}");
}

#[test]
fn a_type_without_python_says_so() {
    let code = python_of("pie", "pie\n    \"a\" : 1\n    \"b\" : 2\n");
    assert!(
        code.starts_with("# Python is not available for Pie"),
        "{code}"
    );
}

#[test]
fn an_architecture_diagram_becomes_a_diagrams_program() {
    let code = python_of(
        "architecture",
        "architecture-beta\n    group api(cloud)[API]\n    service db(database)[Database] in api\n    service s(server)[Server] in api\n    db:L -- R:s\n",
    );
    assert!(
        code.contains("from diagrams import Cluster, Diagram, Edge"),
        "{code}"
    );
    assert!(code.contains("with Cluster(\"API\"):"), "{code}");
    assert!(
        code.contains("n0 >> Edge() >> n1") || code.contains("n1 >> Edge() >> n0"),
        "{code}"
    );
}

#[test]
fn every_template_of_every_type_generates_without_panicking() {
    for k in registry().all() {
        for t in k.templates() {
            let Some(model) = analyze_with(t.source, *k).model else {
                continue;
            };
            let code = for_model(*k, &*model);
            assert!(code.is_ascii(), "{}: {code}", k.id());
            if k.python_target().is_available() {
                assert!(code.contains("diagram"), "{}: {code}", k.id());
            }
        }
    }
}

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
        "mindmap",
        "treeview",
        "c4",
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
    assert!(code.contains("g.edge(\"a\", \"b\")"), "{code}");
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
        code.contains("db >> Edge() >> s") || code.contains("s >> Edge() >> db"),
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

#[test]
fn a_node_keeps_its_mermaid_id_unless_the_name_would_clash() {
    // `class` is a Python keyword and `Edge` a name the program uses; both must not become variables.
    let code = python_of(
        "architecture",
        "architecture-beta\n    service class(server)[A]\n    service Edge(server)[B]\n    service ok(server)[C]\n    class:R -- L:Edge\n",
    );
    assert!(code.contains("ok = "), "{code}");
    assert!(!code.contains("class = "), "{code}");
    assert!(!code.contains("Edge = "), "{code}");
    assert!(code.contains("n0 = ") && code.contains("n1 = "), "{code}");
}

#[test]
fn flowchart_ids_survive_a_trip_through_python() {
    let src = "flowchart TD\n    web[Web] --> api[API]\n    api -->|reads| db[DB]\n";
    let code = python_of("flowchart", src);
    let p = alp_sync::python_parse::parse(&code).expect("parses");
    let keys: Vec<&str> = p.graph.nodes.iter().map(|n| n.key.as_str()).collect();
    assert_eq!(keys, ["web", "api", "db"]);
    let back = alp_sync::convert::replace_from_graph("flowchart TD\n", &p.graph).expect("valid");
    assert!(back.contains("web[\"Web\"]"), "{back}");
    assert!(back.contains("api -->|\"reads\"| db"), "{back}");
}

#[test]
fn class_members_and_er_attributes_become_record_lines() {
    let class = python_of(
        "class",
        "classDiagram\n    class Animal {\n        +String name\n        +eat() void\n    }\n    Animal <|-- Dog\n",
    );
    assert!(class.contains("shape=\"record\""), "{class}");
    assert!(class.contains("+String name\\\\l"), "{class}");
    let er = python_of(
        "er",
        "erDiagram\n    CUSTOMER {\n        int id PK\n        string name\n    }\n    CUSTOMER ||--o{ ORDER : places\n",
    );
    assert!(er.contains("int id PK\\\\l"), "{er}");
    // The Dog class has no members: a plain node.
    assert!(class.contains("\"Dog\""), "{class}");
}

#[test]
fn a_record_label_reads_back_as_title_and_lines() {
    let code = python_of(
        "class",
        "classDiagram\n    class Animal {\n        +String name\n        +eat() void\n    }\n    Animal <|-- Dog\n",
    );
    let p = alp_sync::python_parse::parse(&code).expect("parses");
    assert_eq!(p.ignored_total, 0, "{:?}", p.ignored);
    let animal = p
        .graph
        .nodes
        .iter()
        .find(|n| n.key == "Animal")
        .expect("Animal");
    assert_eq!(animal.label, "Animal\n+String name\n+eat() void");
    let back = alp_sync::convert::replace_from_graph("flowchart TD\n", &p.graph).expect("valid");
    assert!(
        alp_sync::convert::is_valid_as(&back, alp_core::DiagramTypeId("flowchart")),
        "{back}"
    );
}

#[test]
fn a_member_cannot_add_a_record_field() {
    let code = python_of(
        "class",
        "classDiagram\n    class A {\n        +x|y <z>\n    }\n",
    );
    assert!(code.contains("+x\\\\|y \\\\<z\\\\>"), "{code}");
}

#[test]
fn a_mindmap_and_a_tree_view_become_trees_of_edges() {
    let mm = python_of(
        "mindmap",
        "mindmap\n  root((Plan))\n    Goals\n      Revenue\n    Risks\n",
    );
    assert!(mm.contains("\"rankdir\": \"LR\""), "{mm}");
    for l in ["Plan", "Goals", "Revenue", "Risks"] {
        assert!(mm.contains(&format!("label=\"{l}\"")), "{l}: {mm}");
    }
    assert_eq!(mm.matches("g.edge(").count(), 3, "{mm}");
    assert!(!mm.contains("subgraph"), "{mm}");
    let tv = python_of(
        "treeview",
        "treeView-beta\n    \"src\"\n        \"main.rs\"\n        \"lib.rs\"\n",
    );
    assert_eq!(tv.matches("g.edge(").count(), 2, "{tv}");
    assert!(tv.contains("label=\"main.rs\""), "{tv}");
}

#[test]
fn a_c4_diagram_keeps_boundaries_as_clusters_and_drops_its_title() {
    let c4 = python_of(
        "c4",
        "C4Context\n    title Payments\n    Person(user, \"User\")\n    System_Boundary(b, \"Bank\") {\n        System(core, \"Core\")\n    }\n    Rel(user, core, \"Uses\")\n",
    );
    assert!(c4.contains("subgraph(name=\"cluster_0\")"), "{c4}");
    assert!(
        c4.contains("g.edge(\"user\", \"core\", label=\"Uses\")"),
        "{c4}"
    );
    assert!(!c4.contains("Payments"), "{c4}");
}

#[test]
fn the_program_that_runs_is_the_program_that_is_shown() {
    use alp_sync::python::program_for_model;
    for k in registry().all() {
        for t in k.templates() {
            let Some(model) = analyze_with(t.source, *k).model else {
                continue;
            };
            let program = program_for_model(*k, &*model);
            assert_eq!(
                program.is_some(),
                k.python_target().is_available(),
                "{}",
                k.id()
            );
            if let Some(p) = program {
                assert_eq!(p.as_str(), for_model(*k, &*model), "{}", k.id());
            }
        }
    }
}

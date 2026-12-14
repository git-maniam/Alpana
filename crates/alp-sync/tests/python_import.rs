//! Pasted Python is drawn as the type of the document it is pasted into (spec §9.9).

use alp_core::DiagramKind;
use alp_diagrams::registry;
use alp_sync::convert::{import_from_graph, is_valid_as, kind_named};
use alp_sync::pipeline::analyze_with;
use alp_sync::python::for_model;
use alp_sync::python_parse::parse;

const KINDS: [&str; 7] = [
    "flowchart",
    "class",
    "state",
    "er",
    "architecture",
    "mindmap",
    "treeview",
];

fn kind(id: &str) -> &'static dyn DiagramKind {
    kind_named(id).expect(id)
}

#[test]
fn the_payment_gateway_becomes_a_valid_document_of_every_importing_type() {
    let src = include_str!("../../../docs/examples/payment_gateway.py");
    let p = parse(src).expect("parses");
    for id in KINDS {
        let k = kind(id);
        let (got, text) =
            import_from_graph("", &p.graph, Some(k)).unwrap_or_else(|| panic!("{id}: no text"));
        assert_eq!(got, k.id(), "{id} fell back to {got}");
        assert!(is_valid_as(&text, k.id()), "{id}:\n{text}");
        let model = analyze_with(&text, k).model.expect("model");
        // An outline's entries with children are containers too: count every non-edge there.
        let tree = k.paradigm() == alp_core::EditingParadigm::Hierarchy;
        let n = model
            .elements()
            .iter()
            .filter(|e| e.ends.is_none() && (tree || !e.is_container))
            .count();
        assert!(n >= 38, "{id}: only {n} nodes\n{text}");
    }
}

#[test]
fn a_type_that_cannot_write_a_graph_gets_a_flowchart() {
    let p = parse("from graphviz import Digraph\ng = Digraph('d')\ng.edge('a', 'b')\n").unwrap();
    let (got, _) = import_from_graph("", &p.graph, Some(kind("sequence"))).expect("flowchart");
    assert_eq!(got, kind("flowchart").id());
    let (got, _) = import_from_graph("", &p.graph, None).expect("flowchart");
    assert_eq!(got, kind("flowchart").id());
}

#[test]
fn the_old_frontmatter_is_kept() {
    let p = parse("from graphviz import Digraph\ng = Digraph('d')\ng.edge('a', 'b')\n").unwrap();
    let (_, text) = import_from_graph(
        "---\ntitle: Mine\n---\nclassDiagram\n",
        &p.graph,
        Some(kind("class")),
    )
    .unwrap();
    assert!(
        text.starts_with("---\ntitle: Mine\n---\nclassDiagram\n"),
        "{text}"
    );
}

#[test]
fn generated_python_comes_back_as_the_same_type() {
    let mut checked = 0;
    for id in KINDS {
        let k = kind(id);
        for t in k.templates() {
            let Some(model) = analyze_with(t.source, k).model else {
                continue;
            };
            let code = for_model(k, &*model);
            let Ok(p) = parse(&code) else { continue };
            let (got, text) = import_from_graph("", &p.graph, Some(k))
                .unwrap_or_else(|| panic!("{id}: nothing from\n{code}"));
            assert_eq!(got, k.id(), "{id} fell back; python:\n{code}");
            assert!(is_valid_as(&text, k.id()), "{id}:\n{text}");
            checked += 1;
        }
    }
    assert!(checked >= 10, "only {checked} checked");
    let _ = registry();
}

#[test]
fn class_members_and_er_attributes_come_back() {
    let class_py = for_model(
        kind("class"),
        &*analyze_with(
            "classDiagram\n    class Animal {\n        +String name\n        +eat() void\n    }\n    Animal <|-- Dog\n",
            kind("class"),
        )
        .model
        .unwrap(),
    );
    let p = parse(&class_py).unwrap();
    let (_, text) = import_from_graph("", &p.graph, Some(kind("class"))).unwrap();
    assert!(
        text.contains("+String name") && text.contains("+eat() void"),
        "{text}"
    );

    let er_py = for_model(
        kind("er"),
        &*analyze_with(
            "erDiagram\n    CUSTOMER {\n        int id PK\n        string name\n    }\n    CUSTOMER ||--o{ ORDER : places\n",
            kind("er"),
        )
        .model
        .unwrap(),
    );
    let p = parse(&er_py).unwrap();
    let (_, text) = import_from_graph("", &p.graph, Some(kind("er"))).unwrap();
    assert!(
        text.contains("int id PK") && text.contains("string name"),
        "{text}"
    );
}

#[test]
fn hostile_labels_stay_inside_their_line() {
    let p = parse(
        "from graphviz import Digraph\ng = Digraph('d')\ng.node('a', label='x\"\\n}\\nclass Evil')\ng.node('b', label='y')\ng.edge('a', 'b', label='l\\nm')\n",
    )
    .unwrap();
    for id in KINDS {
        let k = kind(id);
        let (got, text) = import_from_graph("", &p.graph, Some(k)).expect(id);
        assert!(is_valid_as(&text, got), "{id}:\n{text}");
        assert!(!text.contains("\nclass Evil"), "{id}:\n{text}");
    }
}

/// Every text written from pasted Python renders in `mmdc` (`cargo xtask oracle`).
#[test]
#[ignore = "oracle"]
fn oracle_imported_texts_render() {
    use alp_testkit::{oracle_available, render_batch};
    if !oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let sources = [
        include_str!("../../../docs/examples/payment_gateway.py"),
        "from graphviz import Digraph\ng = Digraph('d')\ng.node('a', label='x\"\\n}\\nclass Evil')\ng.node('b', label='{A|+x\\\\|y\\\\l}', shape='record')\ng.edge('a', 'b', label='l\\nm')\n",
    ];
    let mut names = Vec::new();
    let mut texts = Vec::new();
    for src in sources {
        let p = parse(src).expect("parses");
        for id in KINDS {
            let (got, text) = import_from_graph("", &p.graph, Some(kind(id))).expect(id);
            names.push(format!("{id} -> {got}"));
            texts.push(text);
        }
    }
    let failures: Vec<String> = render_batch(&texts)
        .into_iter()
        .zip(names.iter().zip(&texts))
        .filter_map(|(r, (n, t))| r.err().map(|e| format!("{n}: {e}\n{t}")))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

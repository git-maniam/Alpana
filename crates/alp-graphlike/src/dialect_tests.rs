//! The dialect hooks, exercised with the agent-flow-like test dialect: containers with a
//! required id, a region marker, a keyword node, shape aliases, open metadata and grid keys.

use crate::dialect::test_dialect::{AGENT, TEST};
use crate::model::GraphModel;
use crate::plan::tests::parse;
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue, SerializeStyle};
use alp_core::ElementId;

fn canon(g: &GraphModel) -> String {
    g.serialize(&SerializeStyle::default())
}

fn eid(g: &GraphModel, name: &str) -> ElementId {
    g.resolve(name).expect("element")
}

const FULL: &str = "agentflow-beta TB\n  connector llm[\"LLM API\"]\n  llm@{ protocol: \"http\", endpoint: \"https://x.example\" }\n  global\n    corpus[\"Shared corpus\"]@{ shape: refdoc }\n  end\n  flow team[\"Team\"]\n    flow inner[\"Inner\"]\n      go[\"Go\"]@{ shape: task, model: \"m\", __proto__: x }\n      tool[\"Tool\"]@{ shape: tool, connectorRef: \"llm.chat\", custom_key: 1 }\n      go --> tool\n      tool -.- corpus\n    end\n    inner@{ instruction: \"Be brief\" }\n  end\n";

#[test]
fn every_agentflow_corpus_file_parses_and_round_trips() {
    let files = alp_testkit::corpus::list("agentflow");
    assert!(files.len() >= 10, "corpus missing? {}", files.len());
    let invalid = alp_testkit::corpus::invalid("agentflow");
    for f in &files {
        // Files the kind lists in INVALID are meant to report errors.
        if invalid.iter().any(|(n, _)| *n == f.name) {
            continue;
        }
        let (g, cst, errors) = parse(&AGENT, &f.text);
        assert_eq!(errors, 0, "{}", f.name);
        cst.verify().unwrap_or_else(|e| panic!("{}: {e}", f.name));
        assert_eq!(cst.to_text(), f.text, "{}: CST is lossless", f.name);
        let once = canon(&g);
        let (g2, _, errors2) = parse(&AGENT, &once);
        assert_eq!(
            errors2, 0,
            "{}: canonical output has errors:\n{once}",
            f.name
        );
        assert_eq!(canon(&g2), once, "{}: not idempotent", f.name);
    }
}

#[test]
fn the_header_is_kept_and_new_documents_use_the_new_header() {
    let (g, _, errors) = parse(&AGENT, "agentflow TB\n  a\n");
    assert_eq!((errors, g.header), (0, "agentflow"));
    let (g, _, _) = parse(&AGENT, "agentflow-beta LR\n  a\n");
    assert_eq!(g.header, "agentflow-beta");
    assert_eq!(AGENT.new_header, "agentflow-beta");
    let (_, diags, errors) = parse(&AGENT, "flowchart TD\n  a\n");
    assert!(errors >= 1, "{diags:?}");
}

#[test]
fn containers_have_their_own_element_kinds_and_nest() {
    let (g, _, errors) = parse(&AGENT, FULL);
    assert_eq!(errors, 0);
    let els = g.elements();
    let kind_of = |name: &str| {
        els.iter()
            .find(|e| e.mermaid_id.as_deref() == Some(name))
            .map(|e| e.kind.0.clone())
            .unwrap()
    };
    assert_eq!(kind_of("team"), "flow");
    assert_eq!(kind_of("inner"), "flow");
    assert_eq!(kind_of("llm"), "connector");
    assert_eq!(kind_of("go"), "node");
    let inner = g.subgraph("inner").unwrap();
    assert_eq!(inner.parent.as_deref(), Some("team"));
    assert!(
        els.iter().all(|e| e.kind.0 != "global"),
        "a region marker is not an element"
    );
}

#[test]
fn nodes_in_a_global_block_stay_at_top_level_and_come_back_inside_it() {
    let (g, _, _) = parse(&AGENT, FULL);
    let corpus = &g.nodes["corpus"];
    assert_eq!(
        corpus.parent, None,
        "`tool -.- corpus` must not adopt it into a flow"
    );
    assert!(corpus.region.is_some());
    let out = canon(&g);
    let at = |needle: &str| {
        out.find(needle)
            .unwrap_or_else(|| panic!("{needle} in\n{out}"))
    };
    assert!(at("global") < at("corpus@{ shape: refdoc"));
    assert!(at("corpus@{ shape: refdoc") < at("end"));
    assert!(at("end") < at("flow team"));
}

#[test]
fn shape_aliases_are_kept_on_output() {
    let (g, _, _) = parse(&AGENT, FULL);
    let tool = &g.nodes["tool"];
    assert_eq!(tool.alias.as_deref(), Some("tool"));
    assert_eq!(tool.shape, "fr-rect");
    assert!(canon(&g).contains("tool@{ shape: tool, label: \"Tool\""));
    assert_eq!(
        g.property(tool.eid, "shape"),
        Some(PropValue::Str("tool".into()))
    );
}

#[test]
fn a_new_alias_is_written_as_the_alias_and_a_canonical_key_clears_it() {
    let (mut g, _, _) = parse(&AGENT, FULL);
    let go = eid(&g, "go");
    let set = |v: &str| ModelCommand::SetProperty {
        ids: vec![go],
        key: "shape".into(),
        value: PropValue::Str(v.into()),
    };
    g.apply(&set("decision")).unwrap();
    assert!(canon(&g).contains("go@{ shape: decision, label: \"Go\""));
    g.apply(&set("diam")).unwrap();
    assert!(canon(&g).contains("go@{ shape: diam, label: \"Go\""));
}

#[test]
fn unknown_metadata_keys_round_trip_in_source_order() {
    let (g, _, _) = parse(&AGENT, FULL);
    let out = canon(&g);
    assert!(
        out.contains("go@{ shape: task, label: \"Go\", model: \"m\", __proto__: x }"),
        "{out}"
    );
    assert!(out.contains("custom_key: 1"), "{out}");
}

#[test]
fn only_the_dangerous_keys_warn_under_the_open_policy() {
    let (g, _, _) = parse(&AGENT, FULL);
    let warned: Vec<String> = g
        .validate()
        .into_iter()
        .filter(|d| d.code == "unknown-metadata-key")
        .map(|d| d.message)
        .collect();
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("__proto__"));
    let (t, _, _) = parse(&TEST, "flowchart TD\n  A@{ shape: rect, whatever: 1 }\n");
    assert!(t
        .validate()
        .iter()
        .any(|d| d.code == "unknown-metadata-key"));
}

#[test]
fn a_container_that_needs_an_id_reports_the_missing_one() {
    let (_, _, errors) = parse(&AGENT, "agentflow-beta TB\n  flow\n    a\n  end\n");
    assert_eq!(errors, 1);
}

#[test]
fn ids_are_generated_with_the_dialect_prefixes() {
    let (mut g, _, _) = parse(&AGENT, "agentflow-beta TB\n  n1\n");
    let add = |kind: &str| ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: vec![],
        parent: None,
    };
    g.apply(&add("node")).unwrap();
    g.apply(&add("flow")).unwrap();
    g.apply(&add("connector")).unwrap();
    assert!(g.nodes.contains_key("n2"));
    assert!(g.nodes.contains_key("n3"));
    assert_eq!(g.nodes["n3"].keyword, Some("connector"));
    assert_eq!(g.subgraph("flow1").map(|s| s.keyword), Some("flow"));
    assert!(
        g.apply(&add("global")).is_err(),
        "a region marker cannot be added as an element"
    );
    let out = canon(&g);
    assert!(out.contains("connector n3"), "{out}");
    assert!(out.contains("flow flow1"), "{out}");
}

#[test]
fn reserved_words_are_not_valid_ids() {
    assert!(!crate::valid_id(&AGENT, "flow"));
    assert!(crate::valid_id(&AGENT, "flowing"));
    assert!(!crate::valid_id(&TEST, "subgraph"));
}

#[test]
fn multi_line_metadata_blocks_round_trip() {
    let src = "agentflow-beta TB\n  a[\"A\"]@{\n    shape: task,\n    description: \"two\",\n    model: m\n  }\n";
    let (g, _, errors) = parse(&AGENT, src);
    assert_eq!(errors, 0);
    let n = &g.nodes["a"];
    assert_eq!(
        n.meta.keys().map(String::as_str).collect::<Vec<_>>(),
        ["description", "model"]
    );
    let (g2, _, e2) = parse(&AGENT, &canon(&g));
    assert_eq!(e2, 0);
    assert_eq!(canon(&g2), canon(&g));
}

#[test]
fn grid_keys_are_integers_in_properties_and_never_warn() {
    let src = "agentflow-beta TB\n  a@{ row: 2, column: -1, horizontalAlign: center }\n";
    let (g, _, _) = parse(&AGENT, src);
    let a = eid(&g, "a");
    assert_eq!(g.property(a, "row"), Some(PropValue::Int(2)));
    assert_eq!(g.property(a, "column"), Some(PropValue::Int(-1)));
    assert!(g
        .validate()
        .iter()
        .all(|d| d.code != "unknown-metadata-key"));
    let closed = crate::dialect::MetaClass::Node;
    assert!(
        !TEST.known_meta(closed, "row"),
        "a dialect without grid_inline still warns"
    );
}

#[test]
fn the_validate_hook_runs() {
    fn extra(g: &GraphModel) -> Vec<alp_mermaid_common::Diagnostic> {
        vec![alp_mermaid_common::Diagnostic::new(
            alp_mermaid_common::Severity::Info,
            0..0,
            "extra-check",
            format!("{} nodes", g.nodes.len()),
        )]
    }
    static D: crate::Dialect = crate::Dialect {
        validate_extra: Some(extra),
        edge_operators: None,
        ..AGENT_COPY
    };
    const AGENT_COPY: crate::Dialect = crate::Dialect {
        id: alp_core::DiagramTypeId("test-extra"),
        headers: &["agentflow-beta"],
        new_header: "agentflow-beta",
        header_warnings: &[],
        containers: &[],
        keyword_nodes: &[],
        shape_aliases: &[],
        meta: crate::MetaPolicy::Open {
            acted: &[],
            warn: &[],
        },
        grid_inline: false,
        reserved_ids: &[],
        id_prefix: ("n", "g"),
        validate_extra: None,
        edge_operators: None,
    };
    let (g, _, _) = parse(&D, "agentflow-beta TB\n  a --> b\n");
    assert!(g
        .validate()
        .iter()
        .any(|d| d.code == "extra-check" && d.message == "2 nodes"));
    assert_eq!(g.kind_id().as_str(), "test-extra");
}

#[test]
fn a_region_marker_is_not_a_layout_cluster() {
    let (g, _, _) = parse(&AGENT, FULL);
    let p = crate::layout::prepare(&g, &alp_render::text::ApproxMeasurer);
    // `team` and `inner` only; the `global` block is not a cluster.
    assert_eq!(p.graph.clusters.len(), 2);
    assert_eq!(p.graph.nodes.len(), g.nodes.len());
}

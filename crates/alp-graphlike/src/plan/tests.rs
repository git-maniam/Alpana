//! Diff tests of the planner extensions: `@{ }` label edits, metadata set and remove (single and
//! batch), `Reorder` of container blocks and the minimal `Reparent`. Each plan must change only
//! the lines it names; a command without a minimal plan must answer `None`.

use crate::dialect::test_dialect::{AGENT, TEST};
use crate::dialect::Dialect;
use crate::model::GraphModel;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::ElementId;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{apply_edits, KindDefaults, Severity};

pub(crate) fn parse(d: &'static Dialect, src: &str) -> (GraphModel, Cst, usize) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &KindDefaults {
            config_key: "t",
            theme: "default",
            look: "classic",
            layout: "dagre",
        },
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match crate::parse(d, &input) {
        ParseOutcome::Parsed(o) => {
            let errors = o
                .diagnostics
                .iter()
                .filter(|x| x.severity == Severity::Error)
                .count();
            let m = o.model.expect("model");
            let g = m
                .as_any()
                .downcast_ref::<GraphModel>()
                .expect("graph model")
                .clone();
            (g, o.cst.expect("cst"), errors)
        }
        ParseOutcome::NotYetImplemented => panic!("parse"),
    }
}

/// The text after the planned edits of `cmd`, or `None` when there is no minimal plan.
fn plan_text(d: &'static Dialect, src: &str, cmd: &ModelCommand) -> Option<String> {
    let (g, cst, errors) = parse(d, src);
    assert_eq!(errors, 0, "source has errors");
    let edits = crate::plan(&g, &cst, cmd)?;
    apply_edits(src, &edits)
}

fn eid(g: &GraphModel, name: &str) -> ElementId {
    g.resolve(name)
        .unwrap_or_else(|| panic!("no element {name}"))
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id],
        key: key.into(),
        value: v,
    }
}

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn text(d: &'static Dialect, src: &str, id: &str, key: &str, v: PropValue) -> Option<String> {
    let (g, _, _) = parse(d, src);
    plan_text(d, src, &set(eid(&g, id), key, v))
}

// ---- labels inside `@{ }` -----------------------------------------------------------------

#[test]
fn label_inside_a_data_block_is_replaced_in_place() {
    let src = "flowchart TD\n    A@{ shape: rect, label: \"One\" }\n    B --> A\n";
    let out = text(&TEST, src, "A", "label", s("Two words")).unwrap();
    assert_eq!(out, src.replace("\"One\"", "\"Two words\""));
}

#[test]
fn markdown_label_inside_a_data_block_keeps_its_backticks() {
    let src = "flowchart TD\n    A@{ shape: rect, label: \"`**One**`\" }\n";
    let out = text(&TEST, src, "A", "label", s("**Two**")).unwrap();
    assert_eq!(out, src.replace("**One**", "**Two**"));
}

#[test]
fn title_of_a_quoted_subgraph_header_is_replaced() {
    let src = "flowchart TD\n    subgraph \"One\"\n        A\n    end\n";
    let (g, _, _) = parse(&TEST, src);
    let id = g.subgraphs[0].eid;
    let out = plan_text(&TEST, src, &set(id, "title", s("Uno"))).unwrap();
    assert_eq!(out, src.replace("\"One\"", "\"Uno\""));
}

// ---- metadata ------------------------------------------------------------------------------

const AF: &str = "agentflow-beta TB\n    a[\"A\"]@{ shape: task, model: \"m1\", note: x }\n    b[\"B\"]\n    a --> b\n";

#[test]
fn an_existing_metadata_value_is_replaced_in_place() {
    let out = text(&AGENT, AF, "a", "model", s("m2")).unwrap();
    assert_eq!(out, AF.replace("\"m1\"", "m2"));
}

#[test]
fn a_new_metadata_key_is_appended_to_the_block() {
    let out = text(&AGENT, AF, "a", "instruction", s("Do it")).unwrap();
    assert_eq!(
        out,
        AF.replace("note: x }", "note: x, instruction: \"Do it\" }")
    );
}

#[test]
fn a_node_without_a_block_gets_one() {
    let out = text(&AGENT, AF, "b", "model", s("m")).unwrap();
    assert_eq!(out, AF.replace("b[\"B\"]\n", "b[\"B\"]@{ model: m }\n"));
}

#[test]
fn metadata_keys_are_removed_with_one_separator() {
    let middle = text(&AGENT, AF, "a", "model", PropValue::None).unwrap();
    assert_eq!(middle, AF.replace("model: \"m1\", ", ""));
    let last = text(&AGENT, AF, "a", "note", PropValue::None).unwrap();
    assert_eq!(last, AF.replace(", note: x", ""));
}

#[test]
fn removing_the_only_metadata_removes_the_block() {
    let src = "agentflow-beta TB\n    a[\"A\"]@{ model: \"m1\" }\n    a --> b\n";
    let out = text(&AGENT, src, "a", "model", PropValue::None).unwrap();
    assert_eq!(out, src.replace("@{ model: \"m1\" }", ""));
}

#[test]
fn a_standalone_metadata_statement_goes_as_whole_lines() {
    let src =
        "agentflow-beta TB\n    flow f[\"F\"]\n        a\n    end\n    f@{ instruction: \"x\" }\n";
    let out = text(&AGENT, src, "f", "instruction", PropValue::None).unwrap();
    assert_eq!(
        out,
        "agentflow-beta TB\n    flow f[\"F\"]\n        a\n    end\n"
    );
}

#[test]
fn a_container_without_metadata_gets_a_line_after_its_end() {
    let src = "agentflow-beta TB\n    flow f[\"F\"]\n        a\n    end\n";
    let out = text(&AGENT, src, "f", "instruction", s("x")).unwrap();
    assert_eq!(out, format!("{src}    f@{{ instruction: x }}\n"));
}

#[test]
fn a_batch_of_metadata_changes_rewrites_the_block_once() {
    let (g, _, _) = parse(&AGENT, AF);
    let a = eid(&g, "a");
    let cmd = ModelCommand::Batch(vec![
        set(a, "model", s("m9")),
        set(a, "row", PropValue::Int(2)),
        set(a, "column", PropValue::Int(3)),
        set(a, "note", PropValue::None),
    ]);
    let out = plan_text(&AGENT, AF, &cmd).unwrap();
    assert_eq!(
        out,
        AF.replace("model: \"m1\", note: x }", "model: m9, row: 2, column: 3 }")
    );
}

#[test]
fn a_batch_across_elements_has_no_minimal_plan() {
    let (g, _, _) = parse(&AGENT, AF);
    let cmd = ModelCommand::Batch(vec![
        set(eid(&g, "a"), "row", PropValue::Int(1)),
        set(eid(&g, "b"), "row", PropValue::Int(1)),
    ]);
    assert!(plan_text(&AGENT, AF, &cmd).is_none());
}

#[test]
fn numeric_metadata_is_written_bare() {
    let src = "flowchart TD\n    A@{ shape: rect }\n";
    let out = text(&TEST, src, "A", "row", PropValue::Int(1)).unwrap();
    assert_eq!(out, "flowchart TD\n    A@{ shape: rect, row: 1 }\n");
}

#[test]
fn collapsing_a_subgraph_sets_view() {
    let src = "flowchart TD\n    subgraph s\n        A\n    end\n";
    let (g, _, _) = parse(&TEST, src);
    let id = g.subgraphs[0].eid;
    let out = plan_text(&TEST, src, &set(id, "collapsed", PropValue::Bool(true))).unwrap();
    assert_eq!(out, format!("{src}    s@{{ view: collapsed }}\n"));
}

// ---- reorder -------------------------------------------------------------------------------

const LANES: &str = "flowchart TD\n    %% first\n    subgraph one\n        A\n    end\n    subgraph two\n        B\n    end\n    subgraph three\n        C\n    end\n";

#[test]
fn a_block_moves_before_its_sibling_with_its_comment_untouched() {
    let (g, _, _) = parse(&TEST, LANES);
    let cmd = ModelCommand::Reorder {
        id: eid(&g, "three"),
        before: Some(eid(&g, "one")),
    };
    let out = plan_text(&TEST, LANES, &cmd).unwrap();
    assert_eq!(
        out,
        "flowchart TD\n    %% first\n    subgraph three\n        C\n    end\n    subgraph one\n        A\n    end\n    subgraph two\n        B\n    end\n"
    );
}

#[test]
fn a_block_moves_to_the_end() {
    let (g, _, _) = parse(&TEST, LANES);
    let cmd = ModelCommand::Reorder {
        id: eid(&g, "one"),
        before: None,
    };
    let out = plan_text(&TEST, LANES, &cmd).unwrap();
    assert_eq!(
        out,
        "flowchart TD\n    %% first\n    subgraph two\n        B\n    end\n    subgraph three\n        C\n    end\n    subgraph one\n        A\n    end\n"
    );
}

#[test]
fn moving_a_block_onto_its_own_place_is_not_planned() {
    let (g, _, _) = parse(&TEST, LANES);
    let cmd = ModelCommand::Reorder {
        id: eid(&g, "two"),
        before: Some(eid(&g, "three")),
    };
    assert!(plan_text(&TEST, LANES, &cmd).is_none());
}

#[test]
fn reorder_is_applied_to_the_model() {
    let (mut g, _, _) = parse(&TEST, LANES);
    let cmd = ModelCommand::Reorder {
        id: eid(&g, "three"),
        before: Some(eid(&g, "one")),
    };
    g.apply(&cmd).unwrap();
    let names: Vec<&str> = g.subgraphs.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["three", "one", "two"]);
    let text = g.serialize(&SerializeStyle::default());
    assert!(text.find("subgraph three").unwrap() < text.find("subgraph one").unwrap());
}

// ---- reparent ------------------------------------------------------------------------------

#[test]
fn a_node_alone_on_its_line_moves_into_a_block() {
    let src = "flowchart TD\n    subgraph s\n        X\n    end\n    N[Note]\n";
    let (g, _, _) = parse(&TEST, src);
    let cmd = ModelCommand::Reparent {
        ids: vec![eid(&g, "N")],
        parent: Some(eid(&g, "s")),
    };
    let out = plan_text(&TEST, src, &cmd).unwrap();
    assert_eq!(
        out,
        "flowchart TD\n    subgraph s\n        X\n        N[Note]\n    end\n"
    );
}

#[test]
fn a_node_with_edges_has_no_minimal_reparent() {
    let src = "flowchart TD\n    subgraph s\n        X\n    end\n    N[Note]\n    N --> X\n";
    let (g, _, _) = parse(&TEST, src);
    let cmd = ModelCommand::Reparent {
        ids: vec![eid(&g, "N")],
        parent: Some(eid(&g, "s")),
    };
    assert!(plan_text(&TEST, src, &cmd).is_none());
}

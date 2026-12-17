//! Round-trip and minimal-edit tests of the flowchart (serializer, `apply`, `plan_edits`).

use alp_graphlike::GraphModel as Flowchart;
use alp_graphlike::{parse as parse_with, plan as plan_fn};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, EdgeEnd, ElementKind, ModelCommand, PropValue, SerializeStyle};
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;

fn parse(src: &str) -> (Flowchart, Cst, usize) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parse_with(&super::DIALECT, &input) {
        ParseOutcome::Parsed(o) => {
            let errors = o.diagnostics.iter().filter(|d| d.severity == Severity::Error).count();
            let m = o.model.expect("model");
            let f = m.as_any().downcast_ref::<Flowchart>().expect("flowchart").clone();
            (f, o.cst.expect("cst"), errors)
        }
        ParseOutcome::NotYetImplemented => panic!("parse"),
    }
}

fn canon(src: &str) -> (String, usize) {
    let (f, _, errors) = parse(src);
    (f.serialize(&SerializeStyle::default()), errors)
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let mut failures = Vec::new();
    for file in alp_testkit::corpus::list("flowchart") {
        let (s1, e1) = canon(&file.text);
        if e1 > 0 {
            continue; // documented-invalid examples are covered by the parser tests
        }
        let (s2, e2) = canon(&s1);
        if e2 > 0 || s1 != s2 {
            failures.push(format!("{}: errors={e2} stable={}\n--- first\n{s1}\n--- second\n{s2}", file.name, s1 == s2));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

const SRC: &str = "flowchart TD\n    A[Start] --> B{Ok?}\n    B -->|Yes| C[Done]\n    B -->|No| A\n";

fn eid(f: &Flowchart, name: &str) -> ElementId {
    f.nodes.get(name).map(|n| n.eid).or_else(|| f.subgraph(name).map(|s| s.eid)).expect(name)
}

fn edge_eid(f: &Flowchart, i: usize) -> ElementId {
    f.edges[i].eid
}

fn run(src: &str, cmd: &ModelCommand) -> String {
    let (f, cst, errors) = parse(src);
    assert_eq!(errors, 0);
    let edits: Vec<TextEdit> = plan_fn(&f, &cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    let mut out = src.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.clone(), &e.new_text);
    }
    out
}

fn set(f: &Flowchart, id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    let _ = f;
    ModelCommand::SetProperty { ids: vec![id], key: key.into(), value: v }
}

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

#[test]
fn label_change_touches_one_line() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &set(&f, eid(&f, "A"), "label", s("Begin")));
    assert_eq!(out, SRC.replace("A[Start]", "A[Begin]"));
}

#[test]
fn label_with_brackets_gets_quoted() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &set(&f, eid(&f, "C"), "label", s("Done (ok)")));
    assert_eq!(out, SRC.replace("C[Done]", "C[\"Done (ok)\"]"));
}

#[test]
fn shape_change_replaces_delimiters_only() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &set(&f, eid(&f, "B"), "shape", s("rect")));
    assert_eq!(out, SRC.replace("B{Ok?}", "B[Ok?]"));
}

#[test]
fn rename_changes_every_mention() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &set(&f, eid(&f, "A"), "id", s("Start1")));
    assert_eq!(out, "flowchart TD\n    Start1[Start] --> B{Ok?}\n    B -->|Yes| C[Done]\n    B -->|No| Start1\n");
}

#[test]
fn edge_label_and_line_style() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &set(&f, edge_eid(&f, 1), "label", s("Sure")));
    assert_eq!(out, SRC.replace("|Yes|", "|Sure|"));
    let out = run(SRC, &set(&f, edge_eid(&f, 2), "line", s("dotted")));
    assert_eq!(out, SRC.replace("B -->|No| A", "B -.->|No| A"));
}

#[test]
fn add_node_and_connect_append_lines() {
    let (f, _, _) = parse(SRC);
    let add = ModelCommand::AddElement {
        kind: ElementKind::new("node"),
        id_hint: None,
        props: vec![("label".into(), s("Extra")), ("shape".into(), s("circle"))],
        parent: None,
    };
    let out = run(SRC, &add);
    assert_eq!(out, format!("{SRC}    D((Extra))\n"));
    let connect = ModelCommand::Connect { from: eid(&f, "C"), to: eid(&f, "A"), props: vec![] };
    let out = run(SRC, &connect);
    assert_eq!(out, format!("{SRC}    C --> A\n"));
}

#[test]
fn remove_edge_and_node() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &ModelCommand::RemoveElements { ids: vec![edge_eid(&f, 2)], keep_children: false });
    assert_eq!(out, SRC.replace("    B -->|No| A\n", ""));
    let out = run(SRC, &ModelCommand::RemoveElements { ids: vec![eid(&f, "C")], keep_children: false });
    assert_eq!(out, SRC.replace("    B -->|Yes| C[Done]\n", ""));
}

#[test]
fn reconnect_and_direction() {
    let (f, _, _) = parse(SRC);
    let out = run(SRC, &ModelCommand::Reconnect { edge: edge_eid(&f, 2), end: EdgeEnd::To, to: eid(&f, "C") });
    assert_eq!(out, SRC.replace("B -->|No| A", "B -->|No| C"));
    let out = run(SRC, &ModelCommand::SetDiagramProperty { key: "direction".into(), value: s("LR") });
    assert_eq!(out, SRC.replace("TD", "LR"));
}

#[test]
fn comments_and_untouched_lines_survive_an_edit() {
    let src = "%% keep me\nflowchart LR\n    %% note\n    A[One]   -->   B[Two]\n    classDef x fill:#f9f\n";
    let (f, _, _) = parse(src);
    let out = run(src, &set(&f, eid(&f, "B"), "label", s("Second")));
    assert_eq!(out, src.replace("[Two]", "[Second]"));
}

#[test]
fn unsupported_commands_return_no_plan() {
    let (f, cst, _) = parse(SRC);
    let cmd = ModelCommand::Reparent { ids: vec![eid(&f, "A")], parent: None };
    assert!(plan_fn(&f, &cst, &cmd).is_none());
}

/// Release gate (spec §16.3): every serializer output renders in `mmdc`. Files the pinned
/// Mermaid itself rejects are skipped (they are documented-invalid examples).
#[test]
#[ignore = "oracle"]
fn oracle_serializer_output_renders() {
    if !alp_testkit::oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let mut names = Vec::new();
    let mut originals = Vec::new();
    let mut canonical = Vec::new();
    for file in alp_testkit::corpus::list("flowchart") {
        let (s, errors) = canon(&file.text);
        if errors > 0 {
            continue;
        }
        names.push(file.name.clone());
        originals.push(file.text.clone());
        canonical.push(s);
    }
    let orig = alp_testkit::render_batch(&originals);
    let ours = alp_testkit::render_batch(&canonical);
    let mut failures = Vec::new();
    for i in 0..names.len() {
        if orig[i].is_ok() && ours[i].is_err() {
            failures.push(format!("{}: {}\n{}", names[i], ours[i].clone().unwrap_err(), canonical[i]));
        }
    }
    assert!(failures.is_empty(), "{} of {} failed:\n{}", failures.len(), names.len(), failures.join("\n\n"));
}

#[test]
fn canvas_style_overrides_node_without_changing_mermaid() {
    use alp_core::layout::{Geometry, LayoutOptions, SceneContext, StyleMap};
    use alp_render::text::ApproxMeasurer;
    use alp_render::{Color, Lod, Prim};
    use std::collections::HashMap;

    let src = "flowchart TD\n A[Example]\n";
    let (model, _, _) = parse(src);
    let before = model.serialize(&SerializeStyle::default());
    let fixed = Geometry::default();
    let geometry = super::KIND.auto_layout(
        &model,
        &LayoutOptions {
            measurer: &ApproxMeasurer,
            node_spacing: 50.0,
            rank_spacing: 50.0,
            fixed: &fixed,
            place: &[],
        },
    );
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let mut styles = StyleMap::default();
    styles.insert(
        "A".into(),
        [
            ("fill".into(), "#293553".into()),
            ("stroke".into(), "#91A8EB".into()),
            ("width".into(), "3".into()),
            ("dash".into(), "dotted".into()),
            ("weight".into(), "bold".into()),
            ("fontSize".into(), "14".into()),
        ]
        .into_iter()
        .collect(),
    );
    let preview = HashMap::new();
    let scene = super::KIND.build_scene(
        &model,
        &geometry,
        &SceneContext {
            styles: &styles,
            lod: Lod::Full,
            visible: None,
            preview: &preview,
            measurer: &ApproxMeasurer,
            config: &cfg,
        },
    );
    assert!(scene.prims.iter().any(|p| matches!(p, Prim::Path {
        fill: Some(Color(41, 53, 83, 255)), stroke: Some(stroke), ..
    } if stroke.color == Color(145, 168, 235, 255) && stroke.width == 3.0 && stroke.dash == Some((1.5, 3.0)))));
    assert!(scene.prims.iter().any(|p| matches!(
        p,
        Prim::Text {
            color: Color(255, 255, 255, 255),
            bold: true,
            size: 14.0,
            ..
        }
    )));
    assert_eq!(model.serialize(&SerializeStyle::default()), before);
}

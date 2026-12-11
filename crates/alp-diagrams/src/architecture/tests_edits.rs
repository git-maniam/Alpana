//! Edit planner tests: every command rewrites only the lines it must, and the result parses to
//! the model after the command (checked inside `plan`).

use super::model::Architecture;
use super::KIND;
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::{EdgeEnd, ElementId, ParseInput};
use alp_mermaid_common::apply_edits;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;

const DOC: &str = "architecture-beta\n    %% the shop\n    group cloud(aws:aws-cloud)[AWS Cloud]\n    group vpc[VPC] in cloud\n\n    service web(aws:arch-amazon-ec2)[Web] in vpc %% front\n    service db(aws:arch-amazon-aurora)[DB] in vpc\n    service users(aws:res-users)[Users]\n    junction j in vpc\n\n    users:R --> L:web\n    web:B -- T:db\n    web:R -- L:j\n    align row web j\n";

fn parse(src: &str) -> (Architecture, Cst) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &KIND.defaults(),
    );
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else { panic!() };
    let errs: Vec<_> = out.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "{errs:?}");
    let m = out.model.unwrap();
    (m.as_any().downcast_ref::<Architecture>().unwrap().clone(), out.cst.unwrap())
}

fn eid(m: &Architecture, id: &str) -> ElementId {
    m.eid_of(id).unwrap()
}

fn edge(m: &Architecture, i: usize) -> ElementId {
    m.edges[i].eid
}

/// Plan `cmd` on `src`; returns the edited text (panics if there is no minimal plan).
fn edit(src: &str, cmd: impl FnOnce(&Architecture) -> ModelCommand) -> String {
    let (m, cst) = parse(src);
    let cmd = cmd(&m);
    let edits = KIND.plan_edits(&m, &cst, &cmd).expect("a minimal plan");
    apply_edits(src, &edits).unwrap()
}

fn changed(a: &str, b: &str) -> Vec<String> {
    let (la, lb): (Vec<_>, Vec<_>) = (a.lines().collect(), b.lines().collect());
    let mut out = Vec::new();
    for l in &lb {
        if !la.contains(l) {
            out.push(format!("+{l}"));
        }
    }
    for l in &la {
        if !lb.contains(l) {
            out.push(format!("-{l}"));
        }
    }
    out
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.into())
}

#[test]
fn rename_keeps_indent_and_comment() {
    let out = edit(DOC, |m| ModelCommand::SetProperty { ids: vec![eid(m, "web")], key: "label".into(), value: s("Web tier") });
    assert_eq!(changed(DOC, &out), ["+    service web(aws:arch-amazon-ec2)[Web tier] in vpc %% front", "-    service web(aws:arch-amazon-ec2)[Web] in vpc %% front"]);
}

#[test]
fn icon_and_group_label() {
    let out = edit(DOC, |m| ModelCommand::SetProperty { ids: vec![eid(m, "db")], key: "icon".into(), value: s("aws:arch-amazon-rds") });
    assert_eq!(changed(DOC, &out).len(), 2);
    assert!(out.contains("    service db(aws:arch-amazon-rds)[DB] in vpc\n"));
    let out = edit(DOC, |m| ModelCommand::SetProperty { ids: vec![eid(m, "vpc")], key: "label".into(), value: s("VPC [10.0.0.0/16]") });
    assert!(out.contains("    group vpc[\"VPC [10.0.0.0/16]\"] in cloud\n"), "{out}");
}

#[test]
fn edge_label_sides_and_arrows() {
    let out = edit(DOC, |m| ModelCommand::SetProperty { ids: vec![edge(m, 1)], key: "label".into(), value: s("SQL") });
    assert!(out.contains("    web:B -[SQL]- T:db\n"), "{out}");
    let out = edit(DOC, |m| ModelCommand::SetProperty { ids: vec![edge(m, 1)], key: "to_arrow".into(), value: PropValue::Bool(true) });
    assert!(out.contains("    web:B --> T:db\n"));
    let out = edit(DOC, |m| ModelCommand::SetProperty { ids: vec![edge(m, 1)], key: "from_port".into(), value: s("L") });
    assert!(out.contains("    web:L -- T:db\n"));
}

#[test]
fn add_service_goes_after_the_last_service() {
    let out = edit(DOC, |m| ModelCommand::AddElement {
        kind: ElementKind::new("service"),
        id_hint: None,
        props: vec![("label".into(), s("Cache Cluster")), ("icon".into(), s("aws:arch-amazon-elasticache"))],
        parent: Some(eid(m, "vpc")),
    });
    assert!(out.contains("    service users(aws:res-users)[Users]\n    service cache_cluster(aws:arch-amazon-elasticache)[Cache Cluster] in vpc\n    junction j"), "{out}");
    assert_eq!(changed(DOC, &out).len(), 1);
}

#[test]
fn add_into_an_empty_family_and_ids_avoid_mermaid_traps() {
    let src = "architecture-beta\n    service a\n";
    let out = edit(src, |_| ModelCommand::AddElement { kind: ElementKind::new("group"), id_hint: Some("Region".into()), props: vec![("label".into(), s("Title area"))], parent: None });
    // `Region` would be split by Mermaid's lexer; the label gives `title_area`, also a trap.
    assert_eq!(out, "architecture-beta\n    group n_title_area[Title area]\n    service a\n");
    let out = edit(src, |_| ModelCommand::AddElement { kind: ElementKind::new("junction"), id_hint: Some("hub".into()), props: vec![], parent: None });
    assert_eq!(out, "architecture-beta\n    service a\n    junction hub\n");
}

#[test]
fn connect_and_reconnect() {
    let out = edit(DOC, |m| ModelCommand::Connect {
        from: eid(m, "users"),
        to: eid(m, "db"),
        props: vec![("to_arrow".into(), PropValue::Bool(true)), ("label".into(), s("reads"))],
    });
    assert!(out.contains("    web:R -- L:j\n    users:R -[reads]-> L:db\n    align"), "{out}");
    let out = edit(DOC, |m| ModelCommand::Reconnect { edge: edge(m, 1), end: EdgeEnd::To, to: eid(m, "users") });
    assert_eq!(changed(DOC, &out), ["+    web:B -- T:users", "-    web:B -- T:db"]);
}

#[test]
fn remove_service_takes_its_edges_and_align() {
    let out = edit(DOC, |m| ModelCommand::RemoveElements { ids: vec![eid(m, "j")], keep_children: false });
    assert_eq!(changed(DOC, &out), ["-    junction j in vpc", "-    web:R -- L:j", "-    align row web j"]);
}

#[test]
fn remove_group_with_or_without_contents() {
    let out = edit(DOC, |m| ModelCommand::RemoveElements { ids: vec![eid(m, "vpc")], keep_children: true });
    assert!(out.contains("    service web(aws:arch-amazon-ec2)[Web] in cloud %% front\n"), "{out}");
    assert!(!out.contains("group vpc"));
    let out = edit(DOC, |m| ModelCommand::RemoveElements { ids: vec![eid(m, "cloud")], keep_children: false });
    assert_eq!(out, "architecture-beta\n    %% the shop\n\n    service users(aws:res-users)[Users]\n\n");
}

#[test]
fn reparent() {
    let out = edit(DOC, |m| ModelCommand::Reparent { ids: vec![eid(m, "users")], parent: Some(eid(m, "cloud")) });
    assert_eq!(changed(DOC, &out), ["+    service users(aws:res-users)[Users] in cloud", "-    service users(aws:res-users)[Users]"]);
    // A group cannot go under a group declared after it, nor under itself.
    let (mut m, _) = parse(DOC);
    let cmd = ModelCommand::Reparent { ids: vec![eid(&m, "cloud")], parent: Some(eid(&m, "vpc")) };
    assert!(matches!(m.apply(&cmd), Err(ModelError::Invalid(_))));
}

#[test]
fn removing_the_last_line_without_a_newline() {
    let src = "architecture-beta\n    service a\n    service b\n    a:R -- L:b";
    let out = edit(src, |m| ModelCommand::RemoveElements { ids: vec![edge(m, 0)], keep_children: false });
    assert_eq!(out, "architecture-beta\n    service a\n    service b");
}

#[test]
fn refusals_leave_the_model_unchanged() {
    let (mut m, _) = parse(DOC);
    let before = m.clone();
    let bad = [
        ModelCommand::Connect { from: eid(&m, "web"), to: eid(&m, "vpc"), props: vec![] },
        ModelCommand::SetProperty { ids: vec![eid(&m, "web")], key: "icon".into(), value: s("bad icon!") },
        ModelCommand::SetProperty { ids: vec![edge(&m, 0)], key: "from_port".into(), value: s("X") },
        ModelCommand::Batch(vec![
            ModelCommand::SetProperty { ids: vec![eid(&m, "web")], key: "label".into(), value: s("ok") },
            ModelCommand::RemoveElements { ids: vec![ElementId(999)], keep_children: false },
        ]),
    ];
    for cmd in bad {
        assert!(m.apply(&cmd).is_err(), "{cmd:?}");
        assert_eq!(m.serialize(&Default::default()), before.serialize(&Default::default()));
    }
}

#[test]
fn crlf_documents_keep_crlf() {
    let src = "architecture-beta\r\n    service a\r\n";
    let out = edit(src, |_| ModelCommand::AddElement { kind: ElementKind::new("service"), id_hint: Some("b".into()), props: vec![], parent: None });
    assert_eq!(out, "architecture-beta\r\n    service a\r\n    service b\r\n");
}

//! Minimal-edit tests: one per planned command, asserting the exact output text.

use super::plan;
use super::tests::{eid, of_kind, parse, transitions};
use alp_core::{DiagramModel, EdgeEnd, ElementId, ElementKind, ModelCommand, PropValue};

const SRC: &str = "stateDiagram-v2\n    [*] --> Idle\n    Idle --> Busy : go\n    state Busy {\n        [*] --> Work\n        Work --> [*]\n    }\n    Busy --> [*]\n    note right of Idle : hello\n";

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.errors());
    let edits = plan::plan(&p.m, &p.cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    alp_mermaid_common::apply_edits(src, &edits).expect("edits apply")
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.into(), value: v }
}

fn add(kind: &str, props: &[(&str, &str)], parent: Option<ElementId>) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: props.iter().map(|(k, v)| ((*k).to_string(), s(v))).collect(),
        parent,
    }
}

fn remove(ids: Vec<ElementId>, keep_children: bool) -> ModelCommand {
    ModelCommand::RemoveElements { ids, keep_children }
}

#[test]
fn an_unchanged_model_needs_no_edit() {
    let p = parse(SRC);
    let idle = eid(&p.m, "Idle");
    let cmd = set(idle, "kind", s("normal"));
    assert_eq!(run(SRC, &cmd), SRC);
}

#[test]
fn changing_a_transition_label_replaces_only_the_label() {
    let p = parse(SRC);
    let t = transitions(&p.m)[1];
    assert_eq!(run(SRC, &set(t, "label", s("start"))), SRC.replace(": go", ": start"));
}

#[test]
fn adding_and_removing_a_transition_label() {
    let p = parse(SRC);
    let t = transitions(&p.m)[4];
    assert_eq!(run(SRC, &set(t, "label", s("done"))), SRC.replace("Busy --> [*]\n", "Busy --> [*] : done\n"));
    let t = transitions(&p.m)[1];
    assert_eq!(run(SRC, &set(t, "label", s(""))), SRC.replace("Idle --> Busy : go", "Idle --> Busy"));
}

#[test]
fn a_description_is_added_after_the_first_mention() {
    let p = parse(SRC);
    let out = run(SRC, &set(eid(&p.m, "Idle"), "label", s("Waiting")));
    assert_eq!(out, SRC.replace("    [*] --> Idle\n", "    [*] --> Idle\n    Idle : Waiting\n"));
}

#[test]
fn a_description_is_replaced_in_place_and_removed_with_its_line() {
    let src = "stateDiagram-v2\n    A --> B\n    A : old   text\n";
    let p = parse(src);
    let a = eid(&p.m, "A");
    assert_eq!(run(src, &set(a, "label", s("new"))), "stateDiagram-v2\n    A --> B\n    A : new\n");
    assert_eq!(run(src, &set(a, "label", s(""))), "stateDiagram-v2\n    A --> B\n");
}

#[test]
fn a_multi_line_label_becomes_several_description_lines() {
    let p = parse(SRC);
    let out = run(SRC, &set(eid(&p.m, "Idle"), "label", s("one\ntwo")));
    assert_eq!(out, SRC.replace("    [*] --> Idle\n", "    [*] --> Idle\n    Idle : one\n    Idle : two\n"));
}

#[test]
fn renaming_changes_every_mention() {
    let p = parse(SRC);
    let out = run(SRC, &set(eid(&p.m, "Idle"), "id", s("Wait")));
    assert_eq!(out, SRC.replace("Idle", "Wait"));
}

#[test]
fn a_kind_change_adds_a_stereotype_line_before_the_first_mention() {
    let p = parse(SRC);
    let out = run(SRC, &set(eid(&p.m, "Idle"), "kind", s("fork")));
    assert_eq!(out, SRC.replace("    [*] --> Idle\n", "    state Idle <<fork>>\n    [*] --> Idle\n"));
}

#[test]
fn note_text_and_side_edits_are_in_place() {
    let p = parse(SRC);
    let note = of_kind(&p.m, "note")[0];
    assert_eq!(run(SRC, &set(note, "label", s("bye"))), SRC.replace(": hello", ": bye"));
    assert_eq!(run(SRC, &set(note, "side", s("left"))), SRC.replace("note right of", "note left of"));
    let two = run(SRC, &set(note, "label", s("a\nb")));
    assert_eq!(two, SRC.replace("note right of Idle : hello\n", "note right of Idle\n        a\n        b\n    end note\n"));
}

#[test]
fn adding_a_state_appends_after_the_last_statement() {
    let out = run(SRC, &add("state", &[("label", "New")], None));
    assert_eq!(out, format!("{SRC}    s1 : New\n"));
    let out = run(SRC, &add("state", &[("kind", "choice")], None));
    assert_eq!(out, format!("{SRC}    state choice1 <<choice>>\n"));
}

#[test]
fn adding_into_a_composite_indents_like_its_members() {
    let p = parse(SRC);
    let out = run(SRC, &add("state", &[], Some(eid(&p.m, "Busy"))));
    assert_eq!(out, SRC.replace("        Work --> [*]\n", "        Work --> [*]\n        s1\n"));
}

#[test]
fn adding_a_composite_and_a_note() {
    let out = run(SRC, &add("composite", &[("label", "Group")], None));
    assert_eq!(out, format!("{SRC}    state \"Group\" as s1 {{\n    }}\n"));
    let out = run(SRC, &add("note", &[("label", "Remember")], None));
    assert_eq!(out, format!("{SRC}    note right of Idle : Remember\n"));
}

#[test]
fn start_and_end_add_a_state_and_a_transition() {
    let src = "stateDiagram-v2\n    A --> B\n";
    assert_eq!(run(src, &add("start", &[], None)), format!("{src}    [*] --> s1\n"));
    assert_eq!(run(src, &add("end", &[], None)), format!("{src}    s1 --> [*]\n"));
}

#[test]
fn a_second_start_in_one_scope_is_refused() {
    let p = parse(SRC);
    let mut m = p.m.clone();
    assert!(m.apply(&add("start", &[], None)).is_err());
}

#[test]
fn connecting_appends_a_transition_after_the_last_one() {
    let p = parse(SRC);
    let cmd = ModelCommand::Connect { from: eid(&p.m, "Busy"), to: eid(&p.m, "Idle"), props: Vec::new() };
    assert_eq!(run(SRC, &cmd), SRC.replace("    Busy --> [*]\n", "    Busy --> [*]\n    Busy --> Idle\n"));
}

#[test]
fn reconnecting_changes_one_end() {
    let p = parse(SRC);
    let t = transitions(&p.m)[1];
    let cmd = ModelCommand::Reconnect { edge: t, end: EdgeEnd::To, to: eid(&p.m, "Idle") };
    assert_eq!(run(SRC, &cmd), SRC.replace("Idle --> Busy : go", "Idle --> Idle : go"));
}

#[test]
fn removing_a_transition_keeps_its_states() {
    let p = parse(SRC);
    let t = transitions(&p.m)[1];
    assert_eq!(run(SRC, &remove(vec![t], false)), SRC.replace("    Idle --> Busy : go\n", ""));
}

#[test]
fn removing_a_state_removes_what_mentions_it() {
    let p = parse(SRC);
    let out = run(SRC, &remove(vec![eid(&p.m, "Idle")], false));
    assert_eq!(out, "stateDiagram-v2\n    state Busy {\n        [*] --> Work\n        Work --> [*]\n    }\n    Busy --> [*]\n");
}

#[test]
fn removing_a_composite_removes_its_block_and_what_mentions_it() {
    let p = parse(SRC);
    let out = run(SRC, &remove(vec![eid(&p.m, "Busy")], false));
    assert_eq!(out, "stateDiagram-v2\n    [*] --> Idle\n    note right of Idle : hello\n");
}

#[test]
fn removing_a_composite_but_keeping_its_children_lifts_them() {
    let p = parse(SRC);
    let out = run(SRC, &remove(vec![eid(&p.m, "Busy")], true));
    assert!(!out.contains("state Busy"), "{out}");
    assert!(out.contains("Work --> [*]") && out.contains("Idle"), "{out}");
    assert!(parse(&out).errors().is_empty());
}

#[test]
fn the_diagram_direction_is_inserted_then_replaced() {
    let cmd = ModelCommand::SetDiagramProperty { key: "direction".into(), value: s("LR") };
    let out = run(SRC, &cmd);
    assert_eq!(out, SRC.replacen("stateDiagram-v2\n", "stateDiagram-v2\n    direction LR\n", 1));
    let cmd = ModelCommand::SetDiagramProperty { key: "direction".into(), value: s("RL") };
    assert_eq!(run(&out, &cmd), out.replace("LR", "RL"));
}

#[test]
fn a_region_is_added_before_the_closing_brace_and_removed_with_its_divider() {
    let p = parse(SRC);
    let out = run(SRC, &add("region", &[], Some(eid(&p.m, "Busy"))));
    assert_eq!(out, SRC.replace("        Work --> [*]\n    }\n", "        Work --> [*]\n        --\n        s1\n    }\n"));
    let q = parse(&out);
    let regions = of_kind(&q.m, "region");
    assert_eq!(regions.len(), 2);
    assert_eq!(run(&out, &remove(vec![regions[1]], false)), SRC);
    assert_eq!(run(&out, &remove(vec![regions[0]], false)), SRC.replace("        [*] --> Work\n        Work --> [*]\n", "        s1\n"));
}

#[test]
fn moving_a_state_into_a_composite_moves_its_statements() {
    let src = "stateDiagram-v2\n    A --> B\n    state C {\n        x\n    }\n";
    let p = parse(src);
    let cmd = ModelCommand::Reparent { ids: vec![eid(&p.m, "B")], parent: Some(eid(&p.m, "C")) };
    let out = run(src, &cmd);
    let q = parse(&out);
    assert!(q.errors().is_empty(), "{out}");
    let b = q.m.d.refs.iter().find(|r| r.mermaid_id.as_deref() == Some("B")).unwrap();
    assert_eq!(b.parent, Some(eid(&q.m, "C")), "{out}");
}

#[test]
fn comments_and_spacing_elsewhere_stay_byte_identical() {
    let src = "%% top\nstateDiagram-v2\n    %% keep me\n    [*]   -->   Idle   %% trailing\n\n    Idle --> Busy : go\n    # hash\n    Busy --> [*]\n";
    let p = parse(src);
    let t = transitions(&p.m)[1];
    assert_eq!(run(src, &set(t, "label", s("run"))), src.replace(": go", ": run"));
    let out = run(src, &remove(vec![eid(&p.m, "Busy")], false));
    // A comment above a statement is that statement's leading trivia and goes with it.
    assert_eq!(out, "%% top\nstateDiagram-v2\n    %% keep me\n    [*]   -->   Idle   %% trailing\n");
}

#[test]
fn crlf_documents_keep_their_line_endings() {
    let src = "stateDiagram-v2\r\n    A --> B\r\n";
    let out = run(src, &add("state", &[], None));
    assert_eq!(out, "stateDiagram-v2\r\n    A --> B\r\n    s1\r\n");
}

#[test]
fn texts_mermaid_cannot_read_back_are_refused() {
    let p = parse(SRC);
    let mut m = p.m.clone();
    assert!(m.apply(&set(eid(&p.m, "Idle"), "label", s("a;b"))).is_err());
    assert!(m.apply(&set(eid(&p.m, "Idle"), "label", s("a::b"))).is_err());
    assert!(m.apply(&set(eid(&p.m, "Idle"), "id", s("has space"))).is_err());
    assert!(m.apply(&set(eid(&p.m, "Idle"), "id", s("state"))).is_err());
    assert!(m.apply(&set(eid(&p.m, "Idle"), "id", s("Busy"))).is_err());
    assert!(m.apply(&set(eid(&p.m, "Idle"), "label", s("see #35; ok"))).is_ok());
}

#[test]
fn a_failed_command_leaves_the_model_untouched() {
    let p = parse(SRC);
    let mut m = p.m.clone();
    let before = m.serialize(&Default::default());
    let _ = m.apply(&ModelCommand::Batch(vec![set(eid(&p.m, "Idle"), "label", s("fine")), set(eid(&p.m, "Idle"), "id", s("bad id"))]));
    assert_eq!(m.serialize(&Default::default()), before);
}

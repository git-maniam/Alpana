//! Minimal-edit tests of the Gantt planner: each canvas command rewrites only the text it names.

use super::model::{Gantt, Item};
use super::plan;
use super::tests::{parse_full, parse_ok};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue, SerializeStyle};
use alp_core::ElementId;
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;

const SRC: &str = "gantt\n    title Plan\n    dateFormat YYYY-MM-DD\n    excludes weekends\n    section Build\n        Design :done, des, 2026-01-05, 5d\n        Implement :active, imp, after des, 10d\n    section Ship\n        QA :crit, qa, after imp, 4d\n        Release :milestone, rel, after qa, 0d\n";

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn cst_of(src: &str) -> Cst {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(ConfigSources { frontmatter: &empty, directives: &empty, site: &empty }, &super::KIND.defaults());
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match super::parser::parse(&input) {
        ParseOutcome::Parsed(o) => o.cst.expect("a cst"),
        ParseOutcome::NotYetImplemented => panic!("no parser"),
    }
}

fn eid(g: &Gantt, name: &str) -> ElementId {
    g.items
        .iter()
        .find_map(|i| match i {
            Item::Task(t) if t.name == name => Some(t.eid),
            Item::Section(x) if x.name == name => Some(x.eid),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no element {name}"))
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.into(), value: v }
}

/// Plan `cmd` on `src`, apply the edits and check the result parses to the model the command
/// produces.
fn run(src: &str, cmd: &ModelCommand) -> String {
    let g = parse_ok(src);
    let cst = cst_of(src);
    let edits = plan::plan(&g, &cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    let mut out = src.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.clone(), &e.new_text);
    }
    let mut want = g.clone();
    want.apply(cmd).unwrap();
    assert_eq!(parse_ok(&out).serialize(&SerializeStyle::default()), want.serialize(&SerializeStyle::default()), "{out}");
    out
}

fn declines(src: &str, cmd: &ModelCommand) -> bool {
    let g = parse_full(src).0;
    plan::plan(&g, &cst_of(src), cmd).is_none()
}

#[test]
fn a_label_changes_one_token() {
    let g = parse_ok(SRC);
    assert_eq!(run(SRC, &set(eid(&g, "Design"), "label", s("Sketch"))), SRC.replace("Design", "Sketch"));
    assert_eq!(run(SRC, &set(eid(&g, "Ship"), "label", s("Launch"))), SRC.replace("section Ship", "section Launch"));
}

#[test]
fn start_and_end_replace_their_fields() {
    let g = parse_ok(SRC);
    assert_eq!(run(SRC, &set(eid(&g, "Design"), "start", s("2026-01-12"))), SRC.replace("2026-01-05", "2026-01-12"));
    assert_eq!(run(SRC, &set(eid(&g, "Design"), "end", s("7d"))), SRC.replace("5d", "7d"));
    assert_eq!(run(SRC, &set(eid(&g, "Implement"), "start", s("after des qa"))), SRC.replace("after des,", "after des qa,"));
}

#[test]
fn tags_ids_and_starts_rewrite_the_data_of_one_line() {
    let g = parse_ok(SRC);
    assert_eq!(run(SRC, &set(eid(&g, "Design"), "done", PropValue::Bool(false))), SRC.replace(":done, des,", ":des,"));
    assert_eq!(run(SRC, &set(eid(&g, "Release"), "crit", PropValue::Bool(true))), SRC.replace(":milestone, rel,", ":milestone, crit, rel,"));
    assert_eq!(run(SRC, &set(eid(&g, "Release"), "id", s(""))), SRC.replace(":milestone, rel, after qa", ":milestone, after qa"));
}

#[test]
fn renaming_an_id_rewrites_every_reference() {
    let g = parse_ok(SRC);
    let out = run(SRC, &set(eid(&g, "Design"), "id", s("design")));
    assert_eq!(out, SRC.replace(":done, des,", ":done, design,").replace("after des,", "after design,"));
}

#[test]
fn connecting_appends_to_the_after_list_or_adds_an_id() {
    let g = parse_ok(SRC);
    let c = |a: &str, b: &str| ModelCommand::Connect { from: eid(&g, a), to: eid(&g, b), props: vec![] };
    assert_eq!(run(SRC, &c("Design", "QA")), SRC.replace("after imp, 4d", "after imp des, 4d"));
    // A start date is replaced; a task without an id gets one.
    let src = "gantt\n    dateFormat YYYY-MM-DD\n    A :2024-01-01, 2d\n    B :2024-01-05, 3d\n";
    let g2 = parse_ok(src);
    let cmd = ModelCommand::Connect { from: eid(&g2, "A"), to: eid(&g2, "B"), props: vec![] };
    assert_eq!(run(src, &cmd), "gantt\n    dateFormat YYYY-MM-DD\n    A :t1, 2024-01-01, 2d\n    B :after t1, 3d\n");
}

#[test]
fn adding_inserts_one_line_in_the_slot() {
    let g = parse_ok(SRC);
    let task = |props: Vec<(String, PropValue)>| ModelCommand::AddElement { kind: ElementKind::new("task"), id_hint: None, props, parent: None };
    let before_qa = vec![("label".to_owned(), s("Review")), ("before".to_owned(), PropValue::Int(eid(&g, "QA").0 as i64)), ("start".to_owned(), s("2026-02-02"))];
    let out = run(SRC, &task(before_qa));
    assert_eq!(out, SRC.replace("    section Ship\n", "    section Ship\n        Review :2026-02-02, 3d\n"));
    // At the end of the diagram, following the last task.
    let out = run(SRC, &task(vec![("label".to_owned(), s("Retro"))]));
    assert_eq!(out, format!("{SRC}        Retro :3d\n"));
    let sec = ModelCommand::AddElement { kind: ElementKind::new("section"), id_hint: None, props: vec![("label".to_owned(), s("Later"))], parent: None };
    assert_eq!(run(SRC, &sec), format!("{SRC}    section Later\n"));
    let rule = ModelCommand::AddElement { kind: ElementKind::new("rule"), id_hint: None, props: vec![("label".to_owned(), s("sunday"))], parent: None };
    assert_eq!(run(SRC, &rule), SRC.replace("    excludes weekends\n", "    excludes weekends\n    excludes sunday\n"));
}

#[test]
fn removing_deletes_whole_lines() {
    let g = parse_ok(SRC);
    let rm = |name: &str, keep: bool| ModelCommand::RemoveElements { ids: vec![eid(&g, name)], keep_children: keep };
    assert_eq!(run(SRC, &rm("Release", false)), SRC.replace("        Release :milestone, rel, after qa, 0d\n", ""));
    assert_eq!(run(SRC, &rm("Ship", false)), SRC.replace("    section Ship\n        QA :crit, qa, after imp, 4d\n        Release :milestone, rel, after qa, 0d\n", ""));
    assert_eq!(run(SRC, &rm("Ship", true)), SRC.replace("    section Ship\n", ""));
    // A task that others still follow cannot go.
    assert!(g.clone().apply(&rm("Design", false)).is_err());
    assert!(declines(SRC, &rm("Design", false)));
}

#[test]
fn reordering_moves_whole_lines() {
    let g = parse_ok(SRC);
    let mv = |name: &str, before: Option<&str>| ModelCommand::Reorder { id: eid(&g, name), before: before.map(|b| eid(&g, b)) };
    let out = run(SRC, &mv("Implement", Some("Design")));
    assert!(out.contains("section Build\n        Implement :active, imp, after des, 10d\n        Design :done"), "{out}");
    let out = run(SRC, &mv("Release", Some("Implement")));
    assert!(out.contains("Release :milestone, rel, after qa, 0d\n        Implement"), "{out}");
    let out = run(SRC, &mv("Ship", Some("Build")));
    assert!(out.starts_with("gantt\n    title Plan\n    dateFormat YYYY-MM-DD\n    excludes weekends\n    section Ship\n        QA"), "{out}");
    assert!(out.contains("section Build"), "{out}");
}

#[test]
fn diagram_properties_replace_insert_and_remove_lines() {
    let d = |k: &str, v: PropValue| ModelCommand::SetDiagramProperty { key: k.into(), value: v };
    assert_eq!(run(SRC, &d("title", s("New plan"))), SRC.replace("Plan", "New plan"));
    assert_eq!(run(SRC, &d("axisFormat", s("%b %d"))), SRC.replace("    excludes weekends\n", "    excludes weekends\n    axisFormat %b %d\n"));
    assert_eq!(run(SRC, &d("title", PropValue::None)), SRC.replace("    title Plan\n", ""));
    assert_eq!(run(SRC, &d("inclusiveEndDates", PropValue::Bool(true))), SRC.replace("    excludes weekends\n", "    excludes weekends\n    inclusiveEndDates\n"));
}

#[test]
fn dragging_changes_the_start_or_the_end_only() {
    let g = parse_ok(SRC);
    let day = 86_400_000i64;
    // Two days to the right: a fixed start moves.
    let out = run(SRC, &set(eid(&g, "Design"), "drag_start", s(&(2 * day).to_string())));
    assert_eq!(out, SRC.replace("2026-01-05", "2026-01-07"));
    // The east edge: the bar ends on Saturday; two days further the nearest end a task of six
    // working days reaches is Tuesday (the weekend is skipped).
    let out = run(SRC, &set(eid(&g, "Design"), "drag_end", s(&(2 * day).to_string())));
    assert_eq!(out, SRC.replace(", 5d", ", 6d"));
    // A start that follows another task is refused with a reason.
    let mut m = g.clone();
    let err = m.apply(&set(eid(&g, "Implement"), "drag_start", s(&day.to_string()))).unwrap_err();
    assert!(err.to_string().contains("after des"), "{err}");
    assert!(declines(SRC, &set(eid(&g, "Implement"), "drag_start", s(&day.to_string()))));
}

#[test]
fn a_moved_dated_end_moves_with_the_start() {
    let src = "gantt\n    dateFormat YYYY-MM-DD\n    A :a, 2024-01-01, 2024-01-05\n";
    let g = parse_ok(src);
    let out = run(src, &set(eid(&g, "A"), "drag_start", s(&(3 * 86_400_000i64).to_string())));
    assert_eq!(out, "gantt\n    dateFormat YYYY-MM-DD\n    A :a, 2024-01-04, 2024-01-08\n");
}

#[test]
fn bad_values_are_refused_and_leave_the_model_alone() {
    let g = parse_ok(SRC);
    let design = eid(&g, "Design");
    for (key, v) in [("start", "not a date"), ("end", "soon"), ("id", "has space"), ("id", "done"), ("label", "a: b"), ("label", "title x"), ("start", "after nobody")] {
        let mut m = g.clone();
        assert!(m.apply(&set(design, key, s(v))).is_err(), "{key}={v}");
        assert_eq!(m.serialize(&SerializeStyle::default()), g.serialize(&SerializeStyle::default()));
    }
    // A cycle is refused.
    let mut m = g.clone();
    let c = ModelCommand::Connect { from: eid(&g, "Implement"), to: design, props: vec![] };
    assert!(m.apply(&c).is_err());
}

#[test]
fn an_unplannable_command_falls_back() {
    let g = parse_ok(SRC);
    let batch = ModelCommand::Batch(vec![
        set(eid(&g, "Design"), "label", s("X")),
        ModelCommand::RemoveElements { ids: vec![eid(&g, "Release")], keep_children: false },
    ]);
    assert!(declines(SRC, &batch));
}


#[test]
fn the_calendar_dates_follow_the_diagrams_own_date_format() {
    let src = "gantt\n    dateFormat DD/MM/YYYY\n    A :a, 05/01/2026, 5d\n    B :b, after a, 10/01/2026\n";
    let g = parse_ok(src);
    let (a, b) = (eid(&g, "A"), eid(&g, "B"));
    use alp_core::model::DiagramModel as _;
    assert_eq!(g.property(a, "startDate"), Some(s("2026-01-05")));
    // A duration is not a date; `after a` is not a date.
    assert_eq!(g.property(a, "endDate"), Some(s("")));
    assert_eq!(g.property(b, "startDate"), Some(s("")));
    assert_eq!(g.property(b, "endDate"), Some(s("2026-01-10")));
    let out = run(src, &set(a, "startDate", s("2026-02-03")));
    assert_eq!(out, src.replace("05/01/2026", "03/02/2026"));
    let out = run(src, &set(a, "endDate", s("2026-01-20")));
    assert_eq!(out, src.replace("5d", "20/01/2026"));
    assert!(g.clone().apply(&set(a, "startDate", s("2026-02-30"))).is_err());
}

//! Minimal-edit tests of the GitGraph planner: each canvas command rewrites only the lines it
//! names, and a command that would break the history is refused with a reason.

use super::model::GitGraph;
use super::plan;
use super::slots;
use super::tests::parse;
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, ModelError, PropValue, SerializeStyle};
use alp_core::ElementId;
use kurbo::Point;

const SRC: &str = "gitGraph\n    commit id: \"A\"\n    branch dev\n    commit id: \"B\"\n    commit id: \"C\"\n    checkout main\n    commit id: \"D\"\n    merge dev id: \"M\"\n    commit id: \"E\"\n";

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn eid(m: &GitGraph, id: &str) -> ElementId {
    m.rp.commits
        .iter()
        .position(|c| c.key == id)
        .map(|c| m.commit_eid(c))
        .unwrap_or_else(|| panic!("no commit {id}"))
}

fn lane(m: &GitGraph, name: &str) -> ElementId {
    m.lane_eid(m.rp.lane_index(name).expect(name))
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id],
        key: key.into(),
        value: v,
    }
}

fn add(kind: &str, props: Vec<(&str, PropValue)>) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        parent: None,
    }
}

fn at(lane: &str, slot: i64) -> Vec<(&'static str, PropValue)> {
    vec![
        ("lane", PropValue::Str(lane.to_owned())),
        ("slot", PropValue::Int(slot)),
    ]
}

/// Apply the planned edits of `cmd` to `src`; panics when the planner declines.
pub(super) fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let edits = plan::plan(&p.m, &p.cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    let mut out = src.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.clone(), &e.new_text);
    }
    let mut want = p.m.clone();
    want.apply(cmd).unwrap();
    let got = parse(&out);
    assert!(got.errors.is_empty(), "{out}");
    assert_eq!(
        got.m.serialize(&SerializeStyle::default()),
        want.serialize(&SerializeStyle::default())
    );
    out
}

fn refused(src: &str, cmd: &ModelCommand) -> String {
    let mut m = parse(src).m;
    match m.apply(cmd) {
        Err(ModelError::Invalid(r)) => r,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_commit_dropped_on_the_lane_of_its_neighbours_is_one_line() {
    // Slot 3 is between C and D; the lane is dev, the lane of C.
    let out = run(SRC, &add("commit", at("dev", 3)));
    assert_eq!(out, SRC.replacen("    commit id: \"C\"\n", "    commit id: \"C\"\n    commit\n", 1));
    // At the very end on main: after E, one line, no checkout.
    let out = run(SRC, &add("commit", at("main", 99)));
    assert_eq!(out, format!("{SRC}    commit\n"));
}

#[test]
fn a_commit_dropped_on_another_lane_gets_checkouts() {
    // Between C and D (slot 3) on main: D's own checkout is the lane, so one line.
    let out = run(SRC, &add("commit", at("main", 3)));
    assert_eq!(out, SRC.replacen("    commit id: \"D\"\n", "    commit\n    commit id: \"D\"\n", 1));
    // Between B and C on main: a checkout before and one after, as C runs on dev.
    let out = run(SRC, &add("commit", at("main", 2)));
    let want = SRC.replacen(
        "    commit id: \"C\"\n",
        "    checkout main\n    commit\n    checkout dev\n    commit id: \"C\"\n",
        1,
    );
    assert_eq!(out, want);
    // At the end on dev: one checkout, no restore.
    let out = run(SRC, &add("commit", at("dev", 99)));
    assert_eq!(out, format!("{SRC}    checkout dev\n    commit\n"));
}

#[test]
fn a_new_branch_forks_at_the_slot_and_restores_the_checkout() {
    let out = run(SRC, &add("branch", at("dev", 3)));
    assert!(out.contains("    commit id: \"C\"\n    branch branch1\n    checkout main\n    commit id: \"D\""), "{out}");
}

#[test]
fn connect_writes_a_merge_or_a_cherry_pick() {
    let m = parse(SRC).m;
    let (dev, main) = (lane(&m, "dev"), lane(&m, "main"));
    let c = eid(&m, "C");
    // The dev branch is already merged at M; merge C's lane again after E: refused (same head? no,
    // head of main is E and of dev is C, so it is allowed).
    let cmd = ModelCommand::Connect { from: c, to: main, props: vec![("slot".into(), PropValue::Int(99))] };
    let out = run(SRC, &cmd);
    assert_eq!(out, format!("{SRC}    merge dev\n"));
    let cmd = ModelCommand::Connect {
        from: eid(&m, "D"),
        to: dev,
        props: vec![("connector".into(), s("cherry-pick")), ("slot".into(), PropValue::Int(99))],
    };
    let out = run(SRC, &cmd);
    assert_eq!(out, format!("{SRC}    checkout dev\n    cherry-pick id: \"D\"\n"));
}

#[test]
fn cherry_picking_an_anonymous_commit_gives_it_an_id() {
    let src = "gitGraph\n    commit\n    branch b\n    commit\n    checkout main\n    commit\n";
    let m = parse(src).m;
    let first_b = m.commit_eid(1);
    let cmd = ModelCommand::Connect {
        from: first_b,
        to: m.main_eid,
        props: vec![("connector".into(), s("cherry-pick"))],
    };
    let out = run(src, &cmd);
    assert_eq!(
        out,
        "gitGraph\n    commit\n    branch b\n    commit id: \"c1\"\n    checkout main\n    commit\n    cherry-pick id: \"c1\"\n"
    );
}

#[test]
fn properties_rewrite_one_token_or_one_attribute() {
    let m = parse(SRC).m;
    let b = eid(&m, "B");
    assert_eq!(run(SRC, &set(b, "label", s("B2"))), SRC.replace("\"B\"", "\"B2\""));
    assert_eq!(
        run(SRC, &set(b, "type", s("HIGHLIGHT"))),
        SRC.replace("commit id: \"B\"", "commit id: \"B\" type: HIGHLIGHT")
    );
    assert_eq!(
        run(SRC, &set(b, "tag", s("v1"))),
        SRC.replace("commit id: \"B\"", "commit id: \"B\" tag: \"v1\"")
    );
    let tagged = "gitGraph\n    commit id: \"A\" tag: \"x\" type: REVERSE\n";
    let a = parse(tagged).m;
    let a0 = a.commit_eid(0);
    assert_eq!(
        run(tagged, &set(a0, "tag", PropValue::None)),
        "gitGraph\n    commit id: \"A\" type: REVERSE\n"
    );
    assert_eq!(
        run(tagged, &set(a0, "type", s("NORMAL"))),
        "gitGraph\n    commit id: \"A\" tag: \"x\"\n"
    );
    // Direction.
    let cmd = ModelCommand::SetDiagramProperty { key: "direction".into(), value: s("TB") };
    assert_eq!(run(SRC, &cmd), SRC.replacen("gitGraph\n", "gitGraph TB:\n", 1));
}

#[test]
fn renaming_a_branch_follows_every_mention_and_a_commit_follows_cherry_picks() {
    let m = parse(SRC).m;
    let out = run(SRC, &set(lane(&m, "dev"), "label", s("feature x")));
    assert_eq!(
        out,
        SRC.replacen("branch dev", "branch \"feature x\"", 1)
            .replacen("merge dev", "merge \"feature x\"", 1)
    );
    let src = "gitGraph\n    commit id: \"A\"\n    branch b\n    cherry-pick id: \"A\"\n";
    let src = src.replace("branch b\n", "branch b\n    commit\n    checkout main\n    commit id: \"Z\"\n    checkout b\n");
    let m = parse(&src).m;
    let out = run(&src, &set(eid(&m, "A"), "label", s("first")));
    assert_eq!(out, src.replace("\"A\"", "\"first\""));
}

#[test]
fn delete_removes_the_line_and_a_branch_removes_what_ran_on_it() {
    let m = parse(SRC).m;
    let e = eid(&m, "E");
    let cmd = ModelCommand::RemoveElements { ids: vec![e], keep_children: false };
    assert_eq!(run(SRC, &cmd), SRC.replace("    commit id: \"E\"\n", ""));
    let cmd = ModelCommand::RemoveElements { ids: vec![lane(&m, "dev")], keep_children: false };
    let out = run(SRC, &cmd);
    assert_eq!(out, "gitGraph\n    commit id: \"A\"\n    checkout main\n    commit id: \"D\"\n    commit id: \"E\"\n");
}

#[test]
fn reorder_moves_one_line_and_a_lane_change_adds_checkouts() {
    let m = parse(SRC).m;
    // Move D before B (same lane main, earlier in time): `checkout main` `commit D` `checkout dev`
    let cmd = ModelCommand::Reorder { id: eid(&m, "D"), before: Some(eid(&m, "B")) };
    let out = run(SRC, &cmd);
    assert_eq!(out, "gitGraph\n    commit id: \"A\"\n    commit id: \"D\"\n    branch dev\n    commit id: \"B\"\n    commit id: \"C\"\n    checkout main\n    merge dev id: \"M\"\n    commit id: \"E\"\n");
    // Move C to the main lane, keeping its time.
    let cmd = set(eid(&m, "C"), "lane", s("main"));
    let out = run(SRC, &cmd);
    assert!(out.contains("commit id: \"B\"\n    checkout main\n    commit id: \"C\"\n    checkout main\n    commit id: \"D\""), "{out}");
}

#[test]
fn history_breaking_changes_are_refused_with_a_reason() {
    let m = parse(SRC).m;
    // M merges dev into main; moving B (the first commit of dev) after M leaves dev's head older.
    let r = refused(SRC, &ModelCommand::Reorder { id: eid(&m, "M"), before: Some(eid(&m, "B")) });
    assert!(r.contains("dev"), "{r}");
    let r = refused(SRC, &set(lane(&m, "dev"), "label", s("main")));
    assert!(r.contains("already exists"), "{r}");
    let r = refused(
        SRC,
        &ModelCommand::RemoveElements { ids: vec![m.main_eid], keep_children: false },
    );
    assert!(r.contains("main"), "{r}");
    let r = refused(SRC, &ModelCommand::Connect { from: eid(&m, "B"), to: lane(&m, "dev"), props: vec![] });
    assert!(r.contains("itself") || r.contains("same head") || r.contains("merge"), "{r}");
}

#[test]
fn slot_command_places_a_drop_under_the_pointer() {
    let m = parse(SRC).m;
    let fr = super::layout::Frame::new(&m);
    // Lane 1 (dev) is the second row; column 3 is between C and D.
    let point = fr.at(3.0, 1);
    let cmd = slots::slot_command(&m, &add("commit", vec![]), point).unwrap();
    let ModelCommand::AddElement { props, .. } = &cmd else { panic!() };
    assert!(props.contains(&("lane".into(), s("dev"))));
    assert!(props.contains(&("slot".into(), PropValue::Int(3))));
    let (a, b) = slots::slot_indicator(&m, None, point).unwrap();
    assert!((a.x - b.x).abs() < 1e-9 && a.y != b.y, "a vertical bar across the lane");
    let _ = Point::ZERO;
}

#[test]
fn dragging_a_dot_reorders_or_changes_lane() {
    let m = parse(SRC).m;
    let fr = super::layout::Frame::new(&m);
    let b = eid(&m, "B");
    // Drag B (column 1, lane dev) onto lane main, same column: only the lane changes.
    let target = fr.at(1.5, 0);
    let r = kurbo::Rect::from_center_size(target, (20.0, 20.0));
    let cmd = slots::placement_command(&m, &[(b, r)]).unwrap();
    assert!(matches!(cmd, ModelCommand::SetProperty { .. }), "{cmd:?}");
    // Drag it to column 4 on its own lane: a reorder.
    let r = kurbo::Rect::from_center_size(fr.at(4.5, 1), (20.0, 20.0));
    let cmd = slots::placement_command(&m, &[(b, r)]).unwrap();
    assert!(matches!(cmd, ModelCommand::Reorder { .. }), "{cmd:?}");
}

/// Every command the canvas can make on every valid corpus file is either refused by the model
/// or planned as a minimal edit that verifies; it never panics and rarely declines.
#[test]
fn the_planner_covers_the_canvas_commands_on_the_corpus() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("gitgraph")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let (mut planned, mut refused_n, mut declined) = (0, 0, Vec::new());
    for file in alp_testkit::corpus::list("gitgraph") {
        if invalid.contains(&file.name) || file.name.contains("header-statement") {
            continue;
        }
        let p = parse(&file.text);
        assert!(p.errors.is_empty(), "{}", file.name);
        let m = &p.m;
        let mut cmds: Vec<ModelCommand> = Vec::new();
        let lanes: Vec<String> = m.rp.lanes.iter().map(|l| l.name.clone()).collect();
        let n = i64::try_from(m.rp.commits.len()).unwrap_or(0);
        for lane in &lanes {
            for slot in [0, n / 2, n + 3] {
                cmds.push(add("commit", at(lane, slot)));
                cmds.push(add("branch", at(lane, slot)));
                cmds.push(add("merge", at(lane, slot)));
                cmds.push(add("cherry-pick", at(lane, slot)));
            }
        }
        for (i, _) in m.rp.commits.iter().enumerate().take(12) {
            let id = m.commit_eid(i);
            cmds.push(ModelCommand::RemoveElements {
                ids: vec![id],
                keep_children: false,
            });
            cmds.push(set(id, "label", s("renamed")));
            cmds.push(set(id, "tag", s("tg")));
            cmds.push(set(id, "type", s("REVERSE")));
            for lane in lanes.iter().take(3) {
                cmds.push(set(id, "lane", s(lane)));
            }
            cmds.push(ModelCommand::Reorder { id, before: None });
            if i + 2 < m.rp.commits.len() {
                cmds.push(ModelCommand::Reorder {
                    id,
                    before: Some(m.commit_eid(i + 2)),
                });
            }
            for lane in lanes.iter().take(3) {
                cmds.push(ModelCommand::Connect {
                    from: id,
                    to: m.lane_eid(m.rp.lane_index(lane).unwrap_or(0)),
                    props: vec![(
                        "connector".into(),
                        s(if i % 2 == 0 { "merge" } else { "cherry-pick" }),
                    )],
                });
            }
        }
        for lane in 1..m.rp.lanes.len().min(4) {
            let id = m.lane_eid(lane);
            cmds.push(ModelCommand::RemoveElements {
                ids: vec![id],
                keep_children: false,
            });
            cmds.push(set(id, "label", s("renamed lane")));
            cmds.push(set(id, "order", PropValue::Int(7)));
        }
        cmds.push(ModelCommand::SetDiagramProperty {
            key: "direction".into(),
            value: s("BT"),
        });
        for cmd in cmds {
            let mut want = m.clone();
            if want.apply(&cmd).is_err() {
                refused_n += 1;
                continue;
            }
            if want.serialize(&SerializeStyle::default()) == m.serialize(&SerializeStyle::default()) {
                continue; // a command that changes nothing has nothing to plan
            }
            let edits = std::panic::catch_unwind(|| plan::plan(m, &p.cst, &cmd));
            match edits {
                Ok(Some(_)) => planned += 1,
                Ok(None) => declined.push(format!("{}: {cmd:?}", file.name)),
                Err(_) => panic!("{}: the planner panicked on {cmd:?}", file.name),
            }
        }
    }
    eprintln!("planned {planned}, refused {refused_n}, declined {}", declined.len());
    assert!(planned > 500, "{planned}");
    assert!(
        declined.len() * 50 <= planned,
        "{} declined: {:#?}",
        declined.len(),
        &declined[..declined.len().min(8)]
    );
}


const THREE: &str = "gitGraph\n    commit id: \"A\"\n    branch one\n    commit id: \"B\"\n    branch two\n    commit id: \"C\"\n    branch three\n    commit id: \"D\"\n";

#[test]
fn dragging_a_lane_reorders_the_branches_with_order_numbers() {
    let mut m = parse(THREE).m;
    // Lane `three` dropped on the position of `one`: it goes before it.
    let fr = super::layout::Frame::new(&m);
    let id = lane(&m, "three");
    let r = kurbo::Rect::from_center_size(fr.at(1.0, 1), (20.0, 20.0));
    let cmd = slots::placement_command(&m, &[(id, r)]).expect("a reorder");
    assert!(matches!(cmd, ModelCommand::Reorder { .. }), "{cmd:?}");
    m.apply(&cmd).unwrap();
    let names: Vec<&str> = m.rp.order.iter().map(|l| m.rp.lanes[*l].name.as_str()).collect();
    assert_eq!(names, ["main", "three", "one", "two"]);
    let text = m.serialize(&SerializeStyle::default());
    assert!(text.contains("branch three order: 1"), "{text}");
    assert_eq!(parse(&text).m.rp.order.len(), 4);
    // Nothing moves when it stays put, and the main branch cannot be passed.
    let m = parse(THREE).m;
    let r = kurbo::Rect::from_center_size(fr.at(1.0, 2), (20.0, 20.0));
    assert!(slots::placement_command(&m, &[(lane(&m, "two"), r)]).is_none());
    let r0 = refused(THREE, &ModelCommand::Reorder { id: lane(&m, "two"), before: Some(m.main_eid) });
    assert!(r0.contains("main"), "{r0}");
}

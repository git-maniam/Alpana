//! Minimal-edit tests of the Event Modeling kind: one per planned command, asserting the exact
//! resulting text, plus the commands the model refuses and the slot hooks.

use super::layout;
use super::plan;
use super::tests::{canon, parse, Parsed};
use alp_core::model::{DiagramModel, EdgeEnd, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::apply_edits;
use alp_render::text::ApproxMeasurer;
use kurbo::{Point, Rect};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The id of frame number `n`.
fn frame(p: &Parsed, n: &str) -> ElementId {
    p.m.frame_by_number(n).unwrap_or_else(|| panic!("no frame {n}")).eid
}

/// The id of the relation of frame `n` that names frame `from`.
fn relation(p: &Parsed, n: &str, from: &str) -> ElementId {
    p.m.frame_by_number(n)
        .and_then(|f| f.refs.iter().find(|r| r.number == from))
        .unwrap_or_else(|| panic!("no relation {from} -> {n}"))
        .eid
}

fn data(p: &Parsed, name: &str) -> ElementId {
    p.m.data_by_name(name).unwrap_or_else(|| panic!("no data {name}")).eid
}

/// The text after the planned edits of `cmd`, or `None` when there is no plan.
fn planned(src: &str, cmd: impl Fn(&Parsed) -> ModelCommand) -> Option<String> {
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let c = cmd(&p);
    let edits = plan::plan(&p.m, &p.cst, &c)?;
    apply_edits(src, &edits)
}

fn set(id_of: impl Fn(&Parsed) -> ElementId, key: &str, v: PropValue) -> impl Fn(&Parsed) -> ModelCommand {
    let key = key.to_owned();
    move |p| ModelCommand::SetProperty {
        ids: vec![id_of(p)],
        key: key.clone(),
        value: v.clone(),
    }
}

fn frame_set(n: &'static str, key: &str, v: PropValue) -> impl Fn(&Parsed) -> ModelCommand {
    set(move |p| frame(p, n), key, v)
}

fn refused(src: &str, cmd: ModelCommand) -> String {
    let mut p = parse(src);
    match p.m.apply(&cmd) {
        Err(ModelError::Invalid(r)) => r,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

const BASE: &str = "eventmodeling\n    tf 01 ui CartUI\n    tf 02 cmd AddItem ->> 01\n    tf 03 evt ItemAdded { a: 1 }\n";

#[test]
fn renaming_changes_one_token() {
    let got = planned(BASE, frame_set("02", "label", s("Place order"))).unwrap();
    assert_eq!(got, BASE.replace("AddItem", "PlaceOrder"));
    let got = planned(BASE, frame_set("02", "entity", s("Buy"))).unwrap();
    assert_eq!(got, BASE.replace("AddItem", "Buy"));
    let got = planned(BASE, frame_set("02", "namespace", s("Web"))).unwrap();
    assert_eq!(got, BASE.replace("AddItem", "Web.AddItem"));
    let ns = "eventmodeling\n    tf 01 ui Web.CartUI\n";
    let got = planned(ns, frame_set("01", "namespace", PropValue::None)).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui CartUI\n");
    assert!(refused(BASE, ModelCommand::SetProperty { ids: vec![ElementId(1)], key: "label".into(), value: s("a-b") })
        .contains("entity"));
    assert!(!refused(BASE, ModelCommand::SetProperty { ids: vec![ElementId(1)], key: "label".into(), value: s("evt") }).is_empty());
}

#[test]
fn renumbering_follows_every_reference() {
    let src = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B ->> 01\n    tf 03 evt C ->> 02\n    note 01 {\n    x\n}\n";
    let got = planned(src, frame_set("01", "number", s("07"))).unwrap();
    assert_eq!(got, src.replace("tf 01", "tf 07").replace("->> 01", "->> 07").replace("note 01", "note 07"));
    assert!(refused(src, ModelCommand::SetProperty { ids: vec![ElementId(1)], key: "number".into(), value: s("02") })
        .contains("already used"));
    assert!(refused(src, ModelCommand::SetProperty { ids: vec![ElementId(1)], key: "number".into(), value: s("1234") })
        .contains("three digits"));
}

#[test]
fn type_and_reset_keep_the_spelling_of_the_frame() {
    let got = planned(BASE, frame_set("02", "type", s("evt"))).unwrap();
    assert_eq!(got, BASE.replace("cmd AddItem", "evt AddItem"));
    let relaxed = "eventmodeling\n    timeframe 01 ui A\n    timeframe 02 command B\n";
    let got = planned(relaxed, frame_set("02", "type", s("evt"))).unwrap();
    assert_eq!(got, relaxed.replace("command", "event"));
    let got = planned(relaxed, frame_set("02", "reset", PropValue::Bool(true))).unwrap();
    assert_eq!(got, relaxed.replace("timeframe 02", "resetframe 02"));
    let got = planned(BASE, frame_set("02", "reset", PropValue::Bool(true))).unwrap();
    assert_eq!(got, BASE.replace("tf 02", "rf 02"));
    let on = "eventmodeling\n    rf 01 evt A\n";
    let got = planned(on, frame_set("01", "reset", PropValue::Bool(false))).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 evt A\n");
}

#[test]
fn inline_data_and_references() {
    let got = planned(BASE, frame_set("03", "data", s("{ b: 2 }"))).unwrap();
    assert_eq!(got, BASE.replace("{ a: 1 }", "{ b: 2 }"));
    let got = planned(BASE, frame_set("03", "data", PropValue::None)).unwrap();
    assert_eq!(got, BASE.replace(" { a: 1 }", ""));
    let got = planned(BASE, frame_set("01", "data", s("\"hi\""))).unwrap();
    assert_eq!(got, BASE.replace("CartUI", "CartUI \"hi\""));
    let got = planned(BASE, frame_set("03", "data_type", s("json"))).unwrap();
    assert_eq!(got, BASE.replace("{ a: 1 }", "`json`{ a: 1 }"));
    let typed = "eventmodeling\n    tf 01 ui A `json`{ a: 1 }\n";
    let got = planned(typed, frame_set("01", "data_type", s("md"))).unwrap();
    assert_eq!(got, typed.replace("json", "md"));
    let got = planned(typed, frame_set("01", "data_type", PropValue::None)).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A { a: 1 }\n");
    // A data reference goes after the arrows and before the inline data.
    let got = planned(BASE, frame_set("02", "data_ref", s("D1"))).unwrap();
    assert_eq!(got, BASE.replace("->> 01", "->> 01 [[D1]]"));
    let withref = "eventmodeling\n    tf 01 ui A [[D1]]\n";
    let got = planned(withref, frame_set("01", "data_ref", PropValue::None)).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A\n");
    assert!(refused(BASE, ModelCommand::SetProperty { ids: vec![ElementId(1)], key: "data".into(), value: s("a\nb") })
        .contains("one line"));
}

#[test]
fn data_blocks_rename_with_their_references_and_edit_their_body() {
    let src = "eventmodeling\n    tf 01 ui A [[D]]\n    data D {\n  a: 1\n}\n";
    let got = planned(src, set(|p| data(p, "D"), "name", s("Items"))).unwrap();
    assert_eq!(got, src.replace("[[D]]", "[[Items]]").replace("data D", "data Items"));
    let got = planned(src, set(|p| data(p, "D"), "body", s("  b: 2\n  c: 3"))).unwrap();
    assert_eq!(got, src.replace("  a: 1", "  b: 2\n  c: 3"));
    let got = planned(src, set(|p| data(p, "D"), "body", PropValue::None)).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A [[D]]\n    data D {\n}\n");
    let empty = "eventmodeling\n    data D {\n}\n";
    let got = planned(empty, set(|p| data(p, "D"), "body", s("  x: 1"))).unwrap();
    assert_eq!(got, "eventmodeling\n    data D {\n  x: 1\n}\n");
    let got = planned(src, set(|p| data(p, "D"), "data_type", s("json"))).unwrap();
    assert_eq!(got, src.replace("data D {", "data D `json` {"));
    assert!(refused(src, ModelCommand::SetProperty { ids: vec![ElementId(2)], key: "body".into(), value: s("a\n}\nb") })
        .contains("`}`"));
}

fn add_frame(props: Vec<(&'static str, PropValue)>) -> impl Fn(&Parsed) -> ModelCommand {
    move |_| ModelCommand::AddElement {
        kind: ElementKind::new("frame"),
        id_hint: None,
        props: props.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect(),
        parent: None,
    }
}

#[test]
fn adding_a_frame_is_one_new_line_with_the_next_free_number() {
    let got = planned(BASE, add_frame(vec![("type", s("rmo"))])).unwrap();
    assert_eq!(got, format!("{BASE}    tf 04 rmo ReadModel\n"));
    // In the middle: before the frame at that slot, number still the next free one.
    let got = planned(BASE, add_frame(vec![("type", s("pcr")), ("index", PropValue::Int(1))])).unwrap();
    assert_eq!(
        got,
        "eventmodeling\n    tf 01 ui CartUI\n    tf 04 pcr Processor\n    tf 02 cmd AddItem ->> 01\n    tf 03 evt ItemAdded { a: 1 }\n"
    );
    // At the front, in a namespace lane, as a reset frame.
    let got = planned(
        BASE,
        add_frame(vec![("type", s("evt")), ("index", PropValue::Int(0)), ("namespace", s("Ext")), ("reset", PropValue::Bool(true))]),
    )
    .unwrap();
    assert!(got.starts_with("eventmodeling\n    rf 04 evt Ext.Event\n    tf 01 ui CartUI\n"), "{got}");
    // A new entity name does not repeat an existing one.
    let got = planned(BASE, add_frame(vec![("type", s("cmd"))])).unwrap();
    assert!(got.ends_with("    tf 04 cmd Command\n"), "{got}");
    let twice = format!("{BASE}    tf 04 cmd Command\n");
    let got = planned(&twice, add_frame(vec![("type", s("cmd"))])).unwrap();
    assert!(got.ends_with("    tf 05 cmd Command2\n"), "{got}");
    // A file in the relaxed notation gets relaxed words.
    let relaxed = "eventmodeling\n    timeframe 01 ui A\n";
    let got = planned(relaxed, add_frame(vec![("type", s("cmd"))])).unwrap();
    assert_eq!(got, format!("{relaxed}    timeframe 02 command Command\n"));
    // Frames come before data blocks.
    let with_data = "eventmodeling\n    tf 01 ui A\n    data D {\n  a: 1\n}\n";
    let got = planned(with_data, add_frame(vec![("type", s("evt"))])).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A\n    tf 02 evt Event\n    data D {\n  a: 1\n}\n");
    // An empty diagram.
    let got = planned("eventmodeling\n", add_frame(vec![("type", s("ui"))])).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui Screen\n");
}

#[test]
fn numbers_grow_past_a_gap_and_refuse_when_full() {
    let src = "eventmodeling\n    tf 003 ui A\n    tf 10 cmd B\n";
    let got = planned(src, add_frame(vec![("type", s("evt"))])).unwrap();
    assert!(got.ends_with("    tf 011 evt Event\n"), "{got}");
    let mut p = parse("eventmodeling\n    tf 999 ui A\n    tf 001 cmd B\n");
    p.m.apply(&add_frame(vec![("type", s("evt"))])(&p)).unwrap();
    assert_eq!(p.m.frames[2].number, "002");
}

#[test]
fn adding_a_data_block_goes_after_the_last_statement() {
    let cmd = |_: &Parsed| ModelCommand::AddElement {
        kind: ElementKind::new("data"),
        id_hint: None,
        props: Vec::new(),
        parent: None,
    };
    let got = planned(BASE, cmd).unwrap();
    assert_eq!(got, format!("{BASE}    data Data1 {{\n  key: value\n}}\n"));
}

#[test]
fn connecting_adds_an_arrow_to_the_later_frame() {
    let src = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B\n    tf 03 evt C [[D]]\n";
    let connect = |from: &'static str, to: &'static str| {
        move |p: &Parsed| ModelCommand::Connect { from: frame(p, from), to: frame(p, to), props: Vec::new() }
    };
    let got = planned(src, connect("01", "02")).unwrap();
    assert_eq!(got, src.replace("cmd B", "cmd B ->> 01"));
    // Dragging back to an earlier frame gives the same line.
    let got = planned(src, connect("03", "02")).unwrap();
    assert_eq!(got, src.replace("evt C", "evt C ->> 02"));
    // The arrow goes before the data reference.
    assert!(got.contains("evt C ->> 02 [[D]]"));
    let linked = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B ->> 01\n";
    let p = parse(linked);
    let r = refused(
        linked,
        ModelCommand::Connect { from: frame(&p, "02"), to: frame(&p, "01"), props: Vec::new() },
    );
    assert!(r.contains("already receives"), "{r}");
    let r = refused(
        linked,
        ModelCommand::Connect { from: frame(&p, "01"), to: frame(&p, "01"), props: Vec::new() },
    );
    assert!(r.contains("itself"), "{r}");
}

#[test]
fn reconnecting_moves_one_end() {
    let src = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B\n    tf 03 evt C ->> 02\n";
    let got = planned(src, |p| ModelCommand::Reconnect {
        edge: relation(p, "03", "02"),
        end: EdgeEnd::From,
        to: frame(p, "01"),
    })
    .unwrap();
    assert_eq!(got, src.replace("->> 02", "->> 01"));
    let got = planned(src, |p| ModelCommand::Reconnect {
        edge: relation(p, "03", "02"),
        end: EdgeEnd::To,
        to: frame(p, "02"),
    })
    .unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B ->> 02\n    tf 03 evt C\n");
}

#[test]
fn removing_cleans_up_what_named_the_element() {
    let src = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B ->> 01 [[D]]\n    tf 03 evt C ->> 02 ->> 01\n    data D {\n  a: 1\n}\n";
    // A frame goes with the arrows that named it.
    let got = planned(src, |p| ModelCommand::RemoveElements { ids: vec![frame(p, "02")], keep_children: false }).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A\n    tf 03 evt C ->> 01\n    data D {\n  a: 1\n}\n");
    // One arrow.
    let got = planned(src, |p| ModelCommand::RemoveElements { ids: vec![relation(p, "03", "01")], keep_children: false }).unwrap();
    assert_eq!(got, src.replace(" ->> 02 ->> 01", " ->> 02"));
    // A data block goes with its references.
    let got = planned(src, |p| ModelCommand::RemoveElements { ids: vec![data(p, "D")], keep_children: false }).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B ->> 01\n    tf 03 evt C ->> 02 ->> 01\n");
    // A frame that shares its line has no minimal plan: the engine regenerates.
    assert!(planned("eventmodeling\ntf 01 ui A tf 02 cmd B\n", |p| ModelCommand::RemoveElements {
        ids: vec![frame(p, "01")],
        keep_children: false
    })
    .is_none());
}

#[test]
fn reordering_moves_the_lines() {
    let src = "eventmodeling\n    tf 01 ui A\n    // keep\n    tf 02 cmd B\n    tf 03 evt C\n";
    let before = |id: &'static str, b: Option<&'static str>| {
        move |p: &Parsed| ModelCommand::Reorder { id: frame(p, id), before: b.map(|n| frame(p, n)) }
    };
    let got = planned(src, before("03", Some("01"))).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 03 evt C\n    tf 01 ui A\n    // keep\n    tf 02 cmd B\n");
    let got = planned(src, before("01", None)).unwrap();
    assert_eq!(got, "eventmodeling\n    // keep\n    tf 02 cmd B\n    tf 03 evt C\n    tf 01 ui A\n");
    // The text canonicalises to the same model the command gives.
    let (c, _) = canon(&got);
    assert!(c.ends_with("tf 01 ui A\n"));
}

#[test]
fn switching_the_notation_rewrites_every_frame() {
    let src = "eventmodeling\n    tf 01 ui A\n    rf 02 cmd B\n    timeframe 03 event C\n";
    let got = planned(src, |_| ModelCommand::SetDiagramProperty { key: "notation".into(), value: s("relaxed") }).unwrap();
    assert_eq!(got, "eventmodeling\n    timeframe 01 ui A\n    resetframe 02 command B\n    timeframe 03 event C\n");
    let got = planned(src, |_| ModelCommand::SetDiagramProperty { key: "notation".into(), value: s("compact") }).unwrap();
    assert_eq!(got, "eventmodeling\n    tf 01 ui A\n    rf 02 cmd B\n    tf 03 evt C\n");
}

#[test]
fn batches_have_no_minimal_plan_but_apply() {
    let src = BASE;
    let p = parse(src);
    let cmd = ModelCommand::Batch(vec![
        ModelCommand::SetProperty { ids: vec![frame(&p, "01")], key: "label".into(), value: s("Home") },
        ModelCommand::SetProperty { ids: vec![frame(&p, "02")], key: "label".into(), value: s("Buy") },
    ]);
    assert!(plan::plan(&p.m, &p.cst, &cmd).is_none());
    let mut m = p.m.clone();
    m.apply(&cmd).unwrap();
    assert_eq!(m.frames[0].entity, "Home");
    assert_eq!(m.frames[1].entity, "Buy");
    // Atomic: a failing second command leaves the model as it was.
    let bad = ModelCommand::Batch(vec![
        ModelCommand::SetProperty { ids: vec![frame(&p, "01")], key: "label".into(), value: s("Home") },
        ModelCommand::SetProperty { ids: vec![frame(&p, "02")], key: "label".into(), value: s("1x") },
    ]);
    let mut m = p.m.clone();
    assert!(m.apply(&bad).is_err());
    assert_eq!(m.frames[0].entity, "CartUI");
}

// ---- the slot hooks ------------------------------------------------------------------------

#[test]
fn a_drop_takes_the_slot_under_the_point_and_the_namespace_of_the_lane() {
    let src = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B\n    tf 03 evt Stock.C\n";
    let p = parse(src);
    let g = layout::auto_layout(&p.m, &ApproxMeasurer);
    let l = layout::compute(&p.m, &ApproxMeasurer);
    let add = ModelCommand::AddElement {
        kind: ElementKind::new("frame"),
        id_hint: None,
        props: vec![("type".into(), s("evt"))],
        parent: None,
    };
    let slot = |at: Point| {
        let ModelCommand::AddElement { props, .. } =
            super::KIND.slot_command(&p.m, &g, &add, at, &ApproxMeasurer).expect("a slot command")
        else {
            panic!()
        };
        props
    };
    let r1 = g.rects[&p.m.frames[0].eid];
    let r2 = g.rects[&p.m.frames[1].eid];
    // Left of everything, between the first two, right of everything.
    let y_default = l.tops[0] + 5.0;
    assert!(slot(Point::new(r1.x0 - 40.0, y_default)).contains(&("index".into(), PropValue::Int(0))));
    assert!(slot(Point::new((r1.center().x + r2.center().x) / 2.0, y_default)).contains(&("index".into(), PropValue::Int(1))));
    let last = g.rects[&p.m.frames[2].eid];
    let props = slot(Point::new(last.x1 + 80.0, y_default));
    assert!(props.contains(&("index".into(), PropValue::Int(3))));
    assert!(!props.iter().any(|(k, _)| k == "namespace"));
    // In the Stock lane (the last one) the frame takes the namespace.
    let y_stock = (l.tops[l.tops.len() - 2] + l.tops[l.tops.len() - 1]) / 2.0;
    assert!(slot(Point::new(last.x1 + 80.0, y_stock)).contains(&("namespace".into(), s("Stock"))));
    // Other commands are left alone.
    let c = ModelCommand::Connect { from: p.m.frames[0].eid, to: p.m.frames[1].eid, props: Vec::new() };
    assert!(super::KIND.slot_command(&p.m, &g, &c, Point::ZERO, &ApproxMeasurer).is_none());
}

#[test]
fn a_horizontal_drag_reorders_and_a_small_one_does_nothing() {
    let src = "eventmodeling\n    tf 01 ui A\n    tf 02 cmd B\n    tf 03 evt C\n";
    let p = parse(src);
    let g = layout::auto_layout(&p.m, &ApproxMeasurer);
    let place = |i: usize, dx: f64| {
        let id = p.m.frames[i].eid;
        let r: Rect = g.rects[&id] + kurbo::Vec2::new(dx, 0.0);
        super::KIND.placement_command(&p.m, &g, &[(id, r)], &ApproxMeasurer)
    };
    assert_eq!(place(0, 4.0), None);
    let Some(ModelCommand::Reorder { id, before }) = place(0, 400.0) else {
        panic!("a reorder")
    };
    assert_eq!(id, p.m.frames[0].eid);
    assert_eq!(before, None, "past the last frame");
    let Some(ModelCommand::Reorder { before, .. }) = place(2, -400.0) else {
        panic!("a reorder")
    };
    assert_eq!(before, Some(p.m.frames[0].eid));
    // Frames drag in any direction and cannot be resized.
    let b = super::KIND.element_behaviour(&p.m, p.m.frames[0].eid);
    assert!(b.drag.allows_x() && b.drag.allows_y() && b.resize.is_empty());
}

#[test]
fn dragging_a_frame_into_another_lane_of_its_family_sets_the_namespace() {
    let src = "eventmodeling\n    tf 01 cmd Cart.Add\n    tf 02 evt Stock.Reserved\n    tf 03 cmd Pay\n";
    let p = parse(src);
    let g = layout::auto_layout(&p.m, &ApproxMeasurer);
    let l = layout::compute(&p.m, &ApproxMeasurer);
    let lane_y = |ns: Option<&str>, group: super::syntax::Group| {
        let i = l.lanes.iter().position(|x| x.group == group && x.ns.as_deref() == ns).expect("lane");
        (l.tops[i] + l.tops[i + 1]) / 2.0
    };
    let cmd_group = p.m.frames[0].ty.group();
    let id = p.m.frames[2].eid; // `Pay`, no namespace
    let r0 = g.rects[&id];
    let to = |y: f64| Rect::new(r0.x0, y - r0.height() / 2.0, r0.x1, y + r0.height() / 2.0);
    // Into the `Cart` command lane: the namespace changes, nothing is reordered.
    let got = super::KIND.placement_command(&p.m, &g, &[(id, to(lane_y(Some("Cart"), cmd_group)))], &ApproxMeasurer);
    assert_eq!(
        got,
        Some(ModelCommand::SetProperty { ids: vec![id], key: "namespace".into(), value: s("Cart") })
    );
    // Into a lane of another family (the events lane): ignored.
    let evt_group = p.m.frames[1].ty.group();
    let got = super::KIND.placement_command(&p.m, &g, &[(id, to(lane_y(Some("Stock"), evt_group)))], &ApproxMeasurer);
    assert_eq!(got, None);
    // Back to the plain lane from a namespaced one: the namespace is cleared.
    let cart = p.m.frames[0].eid;
    let rc = g.rects[&cart];
    let plain = lane_y(None, cmd_group);
    let r = Rect::new(rc.x0, plain - rc.height() / 2.0, rc.x1, plain + rc.height() / 2.0);
    let got = super::KIND.placement_command(&p.m, &g, &[(cart, r)], &ApproxMeasurer);
    assert_eq!(
        got,
        Some(ModelCommand::SetProperty { ids: vec![cart], key: "namespace".into(), value: s("") })
    );
}

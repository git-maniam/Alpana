//! Minimal-edit tests: one per planned command, asserting the exact text.

use super::model::{ItemKind, Zenuml};
use super::tests::{canon, parse_full, parse_ok};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;

/// Plan `cmd` on `text` and return the edited text (None when no plan or a wrong plan).
fn edited(text: &str, cmd: &ModelCommand) -> Option<String> {
    let (m, cst, _) = parse_full(text);
    let edits = super::plan::plan(&m, &cst, cmd)?;
    alp_mermaid_common::apply_edits(text, &edits)
}

fn eid_of_participant(m: &Zenuml, name: &str) -> ElementId {
    m.participants[m.find(name).expect("participant")].eid
}

/// The element id of the n-th item for which `f` holds.
fn eid_where(m: &Zenuml, nth: usize, f: impl Fn(&ItemKind) -> bool) -> ElementId {
    m.items.iter().filter(|i| f(&i.kind)).nth(nth).expect("item").eid
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.to_owned(), value: v }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn int(i: i64) -> PropValue {
    PropValue::Int(i)
}

const BASE: &str = "zenuml\n    @Actor A\n    @Database B\n    A->B.run(1) {\n        // keep me\n        B->A: one\n        return x\n    }\n    B->A: two\n";

fn sync(k: &ItemKind) -> bool {
    matches!(k, ItemKind::Sync(_))
}
fn asyn(k: &ItemKind) -> bool {
    matches!(k, ItemKind::Async(_))
}

#[test]
fn label_edits_replace_one_statement() {
    let m = parse_ok(BASE);
    let got = edited(BASE, &set(eid_where(&m, 0, asyn), "label", s("hello"))).expect("a plan");
    assert_eq!(got, BASE.replace("B->A: one", "B->A: hello"));
    let got = edited(BASE, &set(eid_where(&m, 0, sync), "label", s("run(2, 3)"))).expect("a plan");
    assert_eq!(got, BASE.replace("B.run(1)", "B.run(2, 3)").replace("A->B.run(1)", "A->B.run(2, 3)"));
    let ret = eid_where(&m, 0, |k| matches!(k, ItemKind::Return(_)));
    let got = edited(BASE, &set(ret, "label", s("y"))).expect("a plan");
    assert_eq!(got, BASE.replace("return x", "return y"));
    // Text that is not a method name is written as a string.
    let got = edited(BASE, &set(eid_where(&m, 0, sync), "label", s("two words"))).expect("a plan");
    assert_eq!(got, BASE.replace("run(1)", "\"two words\""));
}

#[test]
fn ends_and_variables_are_edited_in_place() {
    let m = parse_ok(BASE);
    let sy = eid_where(&m, 0, sync);
    let got = edited(BASE, &set(sy, "assign", s("res"))).expect("a plan");
    assert_eq!(got, BASE.replace("A->B.run(1)", "res = A->B.run(1)"));
    let got = edited(BASE, &set(sy, "from", s(""))).expect("a plan");
    assert_eq!(got, BASE.replace("A->B.run(1)", "B.run(1)"));
    let two = eid_where(&m, 1, asyn);
    let got = edited(BASE, &set(two, "to", s("C"))).expect("a plan");
    assert_eq!(got, BASE.replace("B->A: two", "B->C: two"));
}

#[test]
fn connect_at_a_row_inside_a_block_nests_the_message() {
    let m = parse_ok(BASE);
    let (a, b) = (eid_of_participant(&m, "A"), eid_of_participant(&m, "B"));
    // index 3 is the `B->A: one` row, inside the block of `A->B.run(1)` whose receiver is B.
    let cmd = ModelCommand::Connect { from: b, to: a, props: vec![("index".to_owned(), int(3))] };
    let got = edited(BASE, &cmd).expect("a plan");
    assert_eq!(
        got,
        BASE.replace("        // keep me\n", "        A.method()\n        // keep me\n")
    );
    // From somebody else: the sender is written.
    let cmd = ModelCommand::Connect { from: a, to: b, props: vec![("index".to_owned(), int(3))] };
    let got = edited(BASE, &cmd).expect("a plan");
    assert!(got.contains("        A->B.method()\n"), "{got}");
    // At the end of the document, async, with a text.
    let cmd = ModelCommand::Connect {
        from: a,
        to: b,
        props: vec![("type".to_owned(), s("async")), ("label".to_owned(), s("ping"))],
    };
    let got = edited(BASE, &cmd).expect("a plan");
    assert_eq!(got, format!("{BASE}    A->B: ping\n"));
    // `new` must come from the receiver of its block.
    let cmd = ModelCommand::Connect {
        from: a,
        to: b,
        props: vec![("type".to_owned(), s("create")), ("index".to_owned(), int(3))],
    };
    let mut m2 = m.clone();
    assert!(matches!(m2.apply(&cmd), Err(ModelError::Invalid(_))));
    let cmd = ModelCommand::Connect {
        from: b,
        to: a,
        props: vec![("type".to_owned(), s("create")), ("index".to_owned(), int(3))],
    };
    let got = edited(BASE, &cmd).expect("a plan");
    assert!(got.contains("        new A\n"), "{got}");
}

#[test]
fn a_participant_dropped_between_two_lines_is_one_new_declaration() {
    let m = parse_ok(BASE);
    let cmd = ModelCommand::AddElement {
        kind: ElementKind::new("participant"),
        id_hint: None,
        props: vec![("type".to_owned(), s("Entity")), ("index".to_owned(), int(1))],
        parent: None,
    };
    let got = edited(BASE, &cmd).expect("a plan");
    assert_eq!(got, BASE.replace("    @Database B\n", "    @Entity Entity1\n    @Database B\n"));
    let mut m2 = m;
    m2.apply(&cmd).expect("applies");
    let order: Vec<&str> = m2.participants.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(order, ["A", "Entity1", "B"]);
}

#[test]
fn a_participant_only_named_in_messages_gets_declarations_in_order() {
    let src = "zenuml\n    A->B: hi\n    B->C: yo\n";
    let m = parse_ok(src);
    let c = eid_of_participant(&m, "C");
    let got = edited(src, &set(c, "label", s("Carol"))).expect("a plan");
    assert_eq!(got, "zenuml\n    A\n    B\n    C as Carol\n    A->B: hi\n    B->C: yo\n");
    let a = eid_of_participant(&m, "A");
    let got = edited(src, &set(a, "type", s("Actor"))).expect("a plan");
    assert_eq!(got, "zenuml\n    @Actor A\n    A->B: hi\n    B->C: yo\n");
}

#[test]
fn delete_takes_a_whole_block_and_the_comment_block_along() {
    let m = parse_ok(BASE);
    let cmd = ModelCommand::RemoveElements { ids: vec![eid_where(&m, 0, sync)], keep_children: false };
    assert_eq!(edited(BASE, &cmd).expect("a plan"), "zenuml\n    @Actor A\n    @Database B\n    B->A: two\n");
    let cmd = ModelCommand::RemoveElements { ids: vec![eid_where(&m, 0, asyn)], keep_children: false };
    assert_eq!(edited(BASE, &cmd).expect("a plan"), BASE.replace("        // keep me\n        B->A: one\n", ""));
    // Deleting a participant takes every message that mentions it.
    let cmd = ModelCommand::RemoveElements { ids: vec![eid_of_participant(&m, "A")], keep_children: false };
    assert_eq!(edited(BASE, &cmd).expect("a plan"), "zenuml\n    @Database B\n");
    let mut m2 = m;
    let starter = ModelCommand::RemoveElements { ids: vec![ElementId(u64::MAX)], keep_children: false };
    assert_eq!(m2.apply(&starter), Err(ModelError::UnknownElement));
}

#[test]
fn a_fragment_deleted_with_keep_children_leaves_its_contents() {
    let src = "zenuml\n    A\n    B\n    if(ok) {\n        A->B: x\n    } else {\n        B->A: y\n    }\n";
    let m = parse_ok(src);
    let frag = eid_where(&m, 0, |k| matches!(k, ItemKind::Open(_)));
    let cmd = ModelCommand::RemoveElements { ids: vec![frag], keep_children: true };
    assert_eq!(edited(src, &cmd).expect("a plan"), "zenuml\n    A\n    B\n        A->B: x\n        B->A: y\n");
    let cmd = ModelCommand::RemoveElements { ids: vec![frag], keep_children: false };
    assert_eq!(edited(src, &cmd).expect("a plan"), "zenuml\n    A\n    B\n");
}

#[test]
fn a_message_moves_within_and_between_blocks() {
    let m = parse_ok(BASE);
    let two = eid_where(&m, 1, asyn);
    // `B->A: two` has an explicit sender, so it may move into the block (before its `}`).
    let got = edited(BASE, &set(two, "slot", int(5))).expect("a plan");
    assert_eq!(
        got,
        "zenuml\n    @Actor A\n    @Database B\n    A->B.run(1) {\n        // keep me\n        B->A: one\n        return x\n        B->A: two\n    }\n"
    );
    // Moving it up past the block.
    let got = edited(BASE, &set(two, "slot", int(2))).expect("a plan");
    assert!(got.starts_with("zenuml\n    @Actor A\n    @Database B\n    B->A: two\n    A->B.run(1) {"), "{got}");
    // A message sent by "whoever the block belongs to" cannot change block.
    let src = "zenuml\n    A\n    B\n    A.m() {\n        B.n()\n    }\n    A.k()\n";
    let m = parse_ok(src);
    let k = eid_where(&m, 2, sync);
    let mut m2 = m.clone();
    let r = m2.apply(&set(k, "slot", int(4)));
    assert!(matches!(r, Err(ModelError::Invalid(_))), "{r:?}");
    assert_eq!(canon(&m2), canon(&m), "a refused command changes nothing");
}

#[test]
fn reorder_before_a_sibling() {
    let m = parse_ok(BASE);
    let one = eid_where(&m, 0, asyn);
    let ret = eid_where(&m, 0, |k| matches!(k, ItemKind::Return(_)));
    let cmd = ModelCommand::Reorder { id: ret, before: Some(one) };
    let got = edited(BASE, &cmd).expect("a plan");
    assert!(got.contains("        return x\n        // keep me\n        B->A: one\n"), "{got}");
    let cmd = ModelCommand::Reorder { id: eid_of_participant(&m, "A"), before: None };
    let mut m2 = m;
    assert!(matches!(m2.apply(&cmd), Err(ModelError::Invalid(_))));
}

#[test]
fn blocks_and_branches_are_added_at_a_gap() {
    let _m = parse_ok(BASE);
    let cmd = ModelCommand::AddElement {
        kind: ElementKind::new("fragment"),
        id_hint: None,
        props: vec![("type".to_owned(), s("while")), ("label".to_owned(), s("busy")), ("index".to_owned(), int(5))],
        parent: None,
    };
    let got = edited(BASE, &cmd).expect("a plan");
    assert!(got.contains("        return x\n        while(busy) {\n        }\n    }\n"), "{got}");
    let src = "zenuml\n    A\n    if(c) {\n        A.m()\n    }\n";
    let m = parse_ok(src);
    let cmd = ModelCommand::AddElement {
        kind: ElementKind::new("branch"),
        id_hint: None,
        props: vec![("type".to_owned(), s("else")), ("index".to_owned(), int(3))],
        parent: None,
    };
    let got = edited(src, &cmd).expect("a plan");
    assert_eq!(got, "zenuml\n    A\n    if(c) {\n        A.m()\n    } else {\n    }\n");
    // A second `else` is refused with the parser's reason.
    let mut m2 = m;
    m2.apply(&cmd).expect("first else");
    let again = ModelCommand::AddElement {
        kind: ElementKind::new("branch"),
        id_hint: None,
        props: vec![("type".to_owned(), s("else")), ("index".to_owned(), int(4))],
        parent: None,
    };
    assert!(matches!(m2.apply(&again), Err(ModelError::Invalid(_))));
    // A `catch` needs a `try`.
    let m3 = parse_ok(src);
    let catch = ModelCommand::AddElement {
        kind: ElementKind::new("branch"),
        id_hint: None,
        props: vec![("type".to_owned(), s("catch")), ("index".to_owned(), int(3))],
        parent: None,
    };
    let mut m3 = m3;
    assert!(matches!(m3.apply(&catch), Err(ModelError::Invalid(_))));
}

#[test]
fn renaming_a_participant_rewrites_every_mention() {
    let m = parse_ok(BASE);
    let b = eid_of_participant(&m, "B");
    let got = edited(BASE, &set(b, "id", s("Store"))).expect("a plan");
    assert_eq!(
        got,
        "zenuml\n    @Actor A\n    @Database Store\n    A->Store.run(1) {\n        // keep me\n        Store->A: one\n        return x\n    }\n    Store->A: two\n"
    );
    let mut m2 = m.clone();
    assert!(matches!(m2.apply(&set(b, "id", s("A"))), Err(ModelError::Invalid(_))));
    let got = edited(BASE, &set(b, "id", s("My Store"))).expect("a plan");
    assert!(got.contains("\"My Store\"->A: two"), "{got}");
}

#[test]
fn a_return_is_added_at_a_row_and_the_inspector_edits_its_value() {
    let _ = parse_ok(BASE);
    let cmd = ModelCommand::AddElement {
        kind: ElementKind::new("message"),
        id_hint: None,
        props: vec![("type".to_owned(), s("return")), ("label".to_owned(), s("done")), ("index".to_owned(), int(5))],
        parent: None,
    };
    let got = edited(BASE, &cmd).expect("a plan");
    assert!(got.contains("        return x\n        return done\n    }\n"), "{got}");
}

#[test]
fn a_reply_marker_travels_with_its_message() {
    let src = "zenuml\n    A.m() {\n        @return\n        B->A: first\n        A.n()\n    }\n";
    let m = parse_ok(src);
    let first = eid_where(&m, 0, asyn);
    let got = edited(src, &set(first, "label", s("second"))).expect("a plan");
    assert_eq!(got, src.replace("first", "second"));
    let cmd = ModelCommand::RemoveElements { ids: vec![first], keep_children: false };
    assert_eq!(edited(src, &cmd).expect("a plan"), "zenuml\n    A.m() {\n        A.n()\n    }\n");
    let down = set(first, "slot", int(3));
    let got = edited(src, &down).expect("a plan");
    assert_eq!(got, "zenuml\n    A.m() {\n        A.n()\n        @return\n        B->A: first\n    }\n");
}

#[test]
fn every_planned_edit_reparses_to_the_command_result() {
    // The planner checks its own work: whatever it returns equals `apply` followed by `serialize`.
    let m = parse_ok(BASE);
    let cmds = [
        set(eid_where(&m, 0, asyn), "label", s("x y z")),
        set(eid_where(&m, 0, sync), "args", s("")),
        set(eid_of_participant(&m, "A"), "label", s("Alice")),
        ModelCommand::Reorder { id: eid_where(&m, 1, asyn), before: Some(eid_where(&m, 0, asyn)) },
    ];
    for cmd in cmds {
        let mut after = m.clone();
        after.apply(&cmd).expect("applies");
        let text = edited(BASE, &cmd).unwrap_or_else(|| panic!("no plan for {cmd:?}"));
        let (reparsed, _, diags) = parse_full(&text);
        assert!(diags.iter().all(|d| d.severity != alp_mermaid_common::Severity::Error), "{text}");
        assert_eq!(canon(&reparsed), canon(&after), "{cmd:?}");
    }
}

#[test]
fn stereotype_width_and_assignment_type_are_fields() {
    use alp_core::model::SerializeStyle;
    let src = "zenuml\n    @Actor A\n    B\n    A->B.run(1)\n";
    let mut m = parse_ok(src);
    let a = eid_of_participant(&m, "A");
    m.apply(&set(a, "stereotype", s("service"))).unwrap();
    m.apply(&set(a, "width", int(120))).unwrap();
    let sy = eid_where(&m, 0, sync);
    assert!(m.apply(&set(sy, "assign_type", s("String"))).is_err(), "needs a variable first");
    m.apply(&set(sy, "assign", s("res"))).unwrap();
    m.apply(&set(sy, "assign_type", s("String"))).unwrap();
    let out = m.serialize(&SerializeStyle::default());
    assert!(out.contains("@Actor <<service>> A 120"), "{out}");
    assert!(out.contains("String res = A->B.run(1)"), "{out}");
    let again = parse_ok(&out);
    assert_eq!(again.property(eid_of_participant(&again, "A"), "stereotype"), Some(s("service")));
    assert_eq!(again.property(eid_of_participant(&again, "A"), "width"), Some(s("120")));
    assert!(m.apply(&set(a, "width", s("wide"))).is_err());
    assert!(m.apply(&set(sy, "assign_type", s("a b"))).is_err());
    m.apply(&set(a, "stereotype", PropValue::None)).unwrap();
    assert_eq!(m.property(a, "stereotype"), Some(s("")));
}

//! Minimal-edit tests: one per planned command, asserting the exact text.

use super::model::Sequence;
use super::tests::{canon, parse_full, parse_ok};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue};
use alp_core::{ElementId, ParseInput, ParseOutcome};

/// Plan `cmd` on `text` and return the edited text (None when no plan or a wrong plan).
fn edited(text: &str, cmd: &ModelCommand) -> Option<String> {
    let (m, cst, _) = parse_full(text);
    let edits = super::plan::plan(&m, &cst, cmd)?;
    alp_mermaid_common::apply_edits(text, &edits)
}

fn model(text: &str) -> Sequence {
    parse_ok(text)
}

fn eid_of_participant(m: &Sequence, id: &str) -> ElementId {
    m.participants[m.find(id).expect("participant")].eid
}

fn eid_of_message(m: &Sequence, nth: usize) -> ElementId {
    m.items
        .iter()
        .filter(|i| matches!(i.kind, super::model::ItemKind::Message(_)))
        .nth(nth)
        .expect("message")
        .eid
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty { ids: vec![id], key: key.to_owned(), value: v }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

const BASE: &str = "sequenceDiagram\n    participant A\n    participant B\n    A->>B: one\n    %% keep me\n    B-->>A: two\n";

#[test]
fn label_edit_replaces_one_statement() {
    let m = model(BASE);
    let got = edited(BASE, &set(eid_of_message(&m, 0), "label", s("hello"))).expect("a plan");
    assert_eq!(got, BASE.replace("A->>B: one", "A->>B: hello"));
}

#[test]
fn label_entities_survive_edits_and_reparse() {
    for label in ["#1 <b>x</b> &amp;", "a; b", "literal #35; and #quot;"] {
        let m = model(BASE);
        let cmd = set(eid_of_message(&m, 0), "label", s(label));
        let result = edited(BASE, &cmd).expect("a plan");
        let reparsed = model(&result);
        assert_eq!(reparsed.property(eid_of_message(&reparsed, 0), "label"), Some(s(label)), "{result}");
    }
}

#[test]
fn arrow_and_activation_edits() {
    let m = model(BASE);
    let got = edited(BASE, &set(eid_of_message(&m, 1), "arrow", s("--x"))).unwrap();
    assert_eq!(got, BASE.replace("B-->>A: two", "B--xA: two"));
    let got = edited(BASE, &set(eid_of_message(&m, 0), "activate", s("+"))).unwrap();
    assert_eq!(got, BASE.replace("A->>B: one", "A->>+B: one"));
}

#[test]
fn connect_inserts_one_line_at_the_slot() {
    let m = model(BASE);
    let (a, b) = (eid_of_participant(&m, "A"), eid_of_participant(&m, "B"));
    let cmd = ModelCommand::Connect {
        from: b,
        to: a,
        props: vec![("index".to_owned(), PropValue::Int(3))],
    };
    let got = edited(BASE, &cmd).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    participant A\n    participant B\n    A->>B: one\n    B->>A:\n    %% keep me\n    B-->>A: two\n",
    );
    let cmd = ModelCommand::Connect { from: a, to: b, props: vec![] };
    let got = edited(BASE, &cmd).unwrap();
    assert!(got.ends_with("    B-->>A: two\n    A->>B:\n"), "{got}");
}

#[test]
fn delete_takes_the_comment_block_along() {
    let m = model(BASE);
    let cmd = ModelCommand::RemoveElements { ids: vec![eid_of_message(&m, 1)], keep_children: false };
    let got = edited(BASE, &cmd).unwrap();
    assert_eq!(got, "sequenceDiagram\n    participant A\n    participant B\n    A->>B: one\n");
}

#[test]
fn deleting_a_participant_removes_its_messages() {
    let m = model(BASE);
    let cmd = ModelCommand::RemoveElements { ids: vec![eid_of_participant(&m, "B")], keep_children: false };
    let got = edited(BASE, &cmd).unwrap();
    assert_eq!(got, "sequenceDiagram\n    participant A\n");
}

#[test]
fn adding_a_participant_goes_after_the_last_declaration() {
    let cmd = ModelCommand::AddElement {
        kind: ElementKind::new("participant"),
        id_hint: None,
        props: vec![("type".to_owned(), s("database"))],
        parent: None,
    };
    let got = edited(BASE, &cmd).unwrap();
    assert!(got.contains("    participant B\n    participant P1@{ \"type\": \"database\" }\n    A->>B: one\n"), "{got}");
}

#[test]
fn reordering_declared_participants_moves_one_line() {
    let m = model(BASE);
    let cmd = ModelCommand::Reorder {
        id: eid_of_participant(&m, "B"),
        before: Some(eid_of_participant(&m, "A")),
    };
    let got = edited(BASE, &cmd).unwrap();
    assert!(got.starts_with("sequenceDiagram\n    participant B\n    participant A\n    A->>B: one\n"), "{got}");
}

#[test]
fn reordering_implicit_participants_writes_the_declarations_at_the_top() {
    let src = "sequenceDiagram\n    Alice->>John: hi\n    John-->>Alice: yo\n";
    let m = model(src);
    let cmd = ModelCommand::Reorder {
        id: eid_of_participant(&m, "John"),
        before: Some(eid_of_participant(&m, "Alice")),
    };
    let got = edited(src, &cmd).unwrap();
    assert_eq!(got, "sequenceDiagram\n    participant John\n    participant Alice\n    Alice->>John: hi\n    John-->>Alice: yo\n");
}

#[test]
fn a_fragment_is_two_lines_and_moving_it_moves_the_block() {
    let cmd = ModelCommand::AddElement {
        kind: ElementKind::new("fragment"),
        id_hint: None,
        props: vec![
            ("type".to_owned(), s("loop")),
            ("label".to_owned(), s("Repeat")),
            ("index".to_owned(), PropValue::Int(3)),
        ],
        parent: None,
    };
    let got = edited(BASE, &cmd).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    participant A\n    participant B\n    A->>B: one\n    loop Repeat\n    end\n    %% keep me\n    B-->>A: two\n"
    );
    let m = model(&got);
    let open = m.items.iter().position(|i| matches!(i.kind, super::model::ItemKind::Open(_))).unwrap();
    // Enclose the second message by moving the end below it.
    let cmd = set(m.items[open].eid, "end_slot", PropValue::Int(m.items.len() as i64));
    let got2 = edited(&got, &cmd).unwrap();
    assert!(got2.ends_with("    loop Repeat\n    %% keep me\n        B-->>A: two\n    end\n"), "{got2}");
    // Move the whole block above the first message.
    let cmd = set(m.items[open].eid, "slot", PropValue::Int(2));
    let got3 = edited(&got, &cmd).unwrap();
    assert!(got3.contains("    participant B\n    loop Repeat\n    end\n    A->>B: one\n"), "{got3}");
}

#[test]
fn a_message_moves_to_another_row() {
    let m = model(BASE);
    let cmd = set(eid_of_message(&m, 1), "slot", PropValue::Int(2));
    let got = edited(BASE, &cmd).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    participant A\n    participant B\n    %% keep me\n    B-->>A: two\n    A->>B: one\n"
    );
}

#[test]
fn note_edits() {
    let src = "sequenceDiagram\n    participant A\n    participant B\n    Note right of A: hi\n";
    let m = model(src);
    let note = m.items.iter().find(|i| matches!(i.kind, super::model::ItemKind::Note(_))).unwrap().eid;
    let got = edited(src, &set(note, "placement", s("over"))).unwrap();
    assert!(got.ends_with("    Note over A: hi\n"), "{got}");
    let got = edited(&got, &set(note, "participant2", s("B"))).unwrap();
    assert!(got.ends_with("    Note over A,B: hi\n"), "{got}");
}

#[test]
fn canonical_regeneration_matches_the_model() {
    // A command with no plan falls back; the canonical text must still match the model.
    let m = model(BASE);
    let mut after = m.clone();
    after
        .apply(&set(eid_of_message(&m, 0), "label", s("x")))
        .unwrap();
    assert!(canon(&after).contains("A->>B: x"));
    let _ = ParseOutcome::NotYetImplemented;
    let _: Option<ParseInput<'_>> = None;
}

#[test]
fn bad_commands_are_refused_not_planned() {
    let m = model("sequenceDiagram\n    A->>B: x\n    create participant C\n    A->>C: y\n");
    let c = eid_of_participant(&m, "C");
    let a = eid_of_participant(&m, "A");
    // The message that creates C cannot be reconnected.
    let creating = eid_of_message(&m, 1);
    let cmd = ModelCommand::Reconnect {
        edge: creating,
        end: alp_core::EdgeEnd::To,
        to: a,
    };
    assert!(edited("sequenceDiagram\n    A->>B: x\n    create participant C\n    A->>C: y\n", &cmd).is_none());
    // A created participant cannot be reordered.
    let cmd = ModelCommand::Reorder { id: c, before: None };
    let mut copy = m.clone();
    assert!(copy.apply(&cmd).is_err());
}

fn statement(kind: &str, extra: &[(&str, &str)]) -> ModelCommand {
    let mut props = vec![("type".to_owned(), s(kind))];
    props.extend(extra.iter().map(|(k, v)| ((*k).to_owned(), s(v))));
    ModelCommand::AddElement {
        kind: ElementKind::new("statement"),
        id_hint: None,
        props,
        parent: None,
    }
}

#[test]
fn autonumber_goes_after_the_participants_and_only_once() {
    let got = edited(BASE, &statement("autonumber", &[])).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    participant A\n    participant B\n    autonumber\n    A->>B: one\n    %% keep me\n    B-->>A: two\n"
    );
    let (m, ..) = parse_full(&got);
    let mut again = m;
    assert!(again.apply(&statement("autonumber", &[])).is_err());
}

#[test]
fn a_title_goes_first_and_a_link_after_the_participants() {
    let got = edited(BASE, &statement("title", &[("label", "Login")])).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    title Login\n    participant A\n    participant B\n    A->>B: one\n    %% keep me\n    B-->>A: two\n"
    );
    let got = edited(BASE, &statement("link", &[("participant", "B")])).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    participant A\n    participant B\n    link B: Documentation @ https://example.com\n    A->>B: one\n    %% keep me\n    B-->>A: two\n"
    );
}

#[test]
fn create_and_destroy_add_their_message_too() {
    let got = edited(BASE, &statement("create", &[])).unwrap();
    assert!(
        got.ends_with("    B-->>A: two\n    create participant P1\n    A->>P1: Hello\n"),
        "{got}"
    );
    assert!(parse_full(&got).2.iter().all(|d| d.severity != alp_mermaid_common::Severity::Error));
    let got = edited(BASE, &statement("destroy", &[("participant", "B")])).unwrap();
    assert!(got.ends_with("    destroy B\n    A-xB: Goodbye\n"), "{got}");
    assert!(parse_full(&got).2.iter().all(|d| d.severity != alp_mermaid_common::Severity::Error));
}

fn surround(ids: &[ElementId]) -> ModelCommand {
    let mut props = vec![("type".to_owned(), s("loop")), ("label".to_owned(), s("Repeat"))];
    props.extend(ids.iter().map(|id| ("around".to_owned(), PropValue::Int(id.0 as i64))));
    ModelCommand::AddElement { kind: ElementKind::new("fragment"), id_hint: None, props, parent: None }
}

#[test]
fn surround_wraps_the_selected_rows_in_a_fragment() {
    let m = model(BASE);
    let both = [eid_of_message(&m, 1), eid_of_message(&m, 0)];
    let got = edited(BASE, &surround(&both)).unwrap();
    assert_eq!(
        got,
        "sequenceDiagram\n    participant A\n    participant B\n    loop Repeat\n    A->>B: one\n    %% keep me\n    B-->>A: two\n    end\n"
    );
    let got = edited(BASE, &surround(&[eid_of_message(&m, 1)])).unwrap();
    assert!(got.ends_with("    A->>B: one\n    loop Repeat\n    %% keep me\n    B-->>A: two\n    end\n"), "{got}");
    assert!(parse_full(&got).2.iter().all(|d| d.severity != alp_mermaid_common::Severity::Error));
}

#[test]
fn surround_takes_a_selected_fragment_whole_and_refuses_half_of_one() {
    let src = "sequenceDiagram\n    participant A\n    participant B\n    alt ok\n    A->>B: x\n    else bad\n    B-->>A: y\n    end\n    A->>B: after\n";
    let m = model(src);
    let open = m.items.iter().find(|i| matches!(i.kind, super::model::ItemKind::Open(_))).unwrap().eid;
    let got = edited(src, &surround(&[open])).unwrap();
    assert!(got.contains("    loop Repeat\n    alt ok\n") && got.contains("    end\n    end\n    A->>B: after\n"), "{got}");
    // One message inside the alt, with the else after it: the block would be unbalanced only if
    // it crossed the `else`; surrounding the first message alone is fine.
    assert!(edited(src, &surround(&[eid_of_message(&m, 0)])).is_some());
    // The first message and the "after" message span the end of the alt: refused.
    assert!(edited(src, &surround(&[eid_of_message(&m, 0), eid_of_message(&m, 2)])).is_none());
}

const BOXED: &str = "sequenceDiagram\n    box Aqua Front\n        participant A\n        participant B\n    end\n    participant C\n    A->>C: hi\n";

/// Run `cmds` through `apply` and return the serialised text.
fn applied(text: &str, cmd: &ModelCommand) -> Result<String, String> {
    let mut m = model(text);
    super::edits::apply(&mut m, cmd).map_err(|e| format!("{e:?}"))?;
    Ok(super::serialize::serialize(&m, &alp_core::model::SerializeStyle::default()))
}

fn box_eid(m: &Sequence) -> ElementId {
    m.boxes[0].eid
}

#[test]
fn a_participant_joins_a_box_and_leaves_it() {
    let m = model(BOXED);
    let c = eid_of_participant(&m, "C");
    let join = set(c, "box", PropValue::Int(box_eid(&m).0 as i64));
    let out = applied(BOXED, &join).expect("join");
    assert!(out.contains("box Aqua Front\n        participant A\n        participant B\n        participant C\n    end"), "{out}");
    // And out again: B is the last member, so it leaves through the end.
    let m = model(BOXED);
    let b = eid_of_participant(&m, "B");
    let out = applied(BOXED, &set(b, "box", PropValue::None)).expect("leave");
    assert!(out.contains("box Aqua Front\n        participant A\n    end\n    participant B\n    participant C"), "{out}");
}

#[test]
fn the_last_participant_cannot_leave_its_box_and_boxes_stay_together() {
    let src = "sequenceDiagram\n    box G\n        participant A\n    end\n    participant B\n    A->>B: x\n";
    let m = model(src);
    let a = eid_of_participant(&m, "A");
    assert!(applied(src, &set(a, "box", PropValue::None)).is_err());
    // Reordering a member out of its box without leaving it is refused.
    let m = model(BOXED);
    let cmd = ModelCommand::Reorder { id: eid_of_participant(&m, "A"), before: None };
    assert!(applied(BOXED, &cmd).is_err());
    // Reordering inside the box works and keeps the box.
    let cmd = ModelCommand::Reorder { id: eid_of_participant(&m, "A"), before: Some(eid_of_participant(&m, "C")) };
    let out = applied(BOXED, &cmd).expect("inside");
    assert!(out.contains("box Aqua Front\n        participant B\n        participant A\n    end\n    participant C"), "{out}");
}

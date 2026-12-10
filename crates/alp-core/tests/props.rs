use alp_core::{demo, CmdError, Command, Doc, ElementId, Shape, ShapeKind, UndoStack};
use kurbo::Rect;
use proptest::prelude::*;

/// A random but always-valid command for `doc`, derived from `seed` bytes.
fn cmd_for(doc: &mut Doc, op: u8, a: usize, b: usize, v: f64) -> Command {
    let ids: Vec<ElementId> = doc.shapes().map(|s| s.id).collect();
    let pick = |i: usize| ids[i % ids.len()];
    if ids.is_empty() || op.is_multiple_of(6) {
        let id = doc.alloc_id();
        let rect = Rect::new(v, v, v + 10.0, v + 10.0);
        return Command::Add(vec![Shape {
            id,
            kind: ShapeKind::Rect,
            rect,
            label: format!("a{a}"),
            locked: false,
        }]);
    }
    match op % 6 {
        1 => Command::Remove(if ids.len() > 1 && a != b {
            vec![pick(a), pick(b)]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect()
        } else {
            vec![pick(a)]
        }),
        2 => Command::SetRects(vec![(pick(a), Rect::new(v, v, v + 5.0, v + 7.0))]),
        3 => Command::SetLabel(pick(a), format!("L{b}")),
        4 => Command::Batch(vec![
            Command::SetLabel(pick(a), "x".into()),
            Command::SetRects(vec![(pick(b), Rect::new(0.0, 0.0, v.abs() + 1.0, 3.0))]),
        ]),
        _ => Command::SetRects(vec![
            (pick(a), Rect::new(1.0, 2.0, 3.0, 4.0)),
            (pick(a), Rect::new(v, 2.0, v + 3.0, 4.0)),
        ]),
    }
}

fn arb_ops() -> impl Strategy<Value = Vec<(u8, usize, usize, f64)>> {
    prop::collection::vec(
        (any::<u8>(), 0usize..50, 0usize..50, -1000.0f64..1000.0),
        1..40,
    )
}

proptest! {
    #[test]
    fn apply_then_inverse_restores_doc(ops in arb_ops(), n in 0usize..12) {
        let mut doc = demo::grid(n);
        for (op, a, b, v) in ops {
            let before = doc.clone();
            let cmd = cmd_for(&mut doc, op, a, b, v);
            let inv = cmd.clone().apply(&mut doc).unwrap();
            let after = doc.clone();
            inv.apply(&mut doc).unwrap();
            prop_assert_eq!(&doc, &before);
            cmd.apply(&mut doc).unwrap();
            prop_assert_eq!(&doc, &after);
        }
    }

    #[test]
    fn undo_all_then_redo_all(ops in arb_ops(), n in 0usize..12) {
        let mut doc = demo::grid(n);
        let start = doc.clone();
        let mut stack = UndoStack::default();
        let mut states = vec![doc.clone()];
        for (op, a, b, v) in ops {
            let cmd = cmd_for(&mut doc, op, a, b, v);
            stack.exec(&mut doc, cmd, None).unwrap();
            states.push(doc.clone());
        }
        for expected in states.iter().rev().skip(1) {
            prop_assert!(stack.undo(&mut doc));
            prop_assert_eq!(&doc, expected);
        }
        prop_assert_eq!(&doc, &start);
        prop_assert!(!stack.undo(&mut doc));
        for expected in states.iter().skip(1) {
            prop_assert!(stack.redo(&mut doc));
            prop_assert_eq!(&doc, expected);
        }
        prop_assert!(!stack.redo(&mut doc));
    }

    #[test]
    fn rev_increases_on_every_successful_apply(ops in arb_ops()) {
        let mut doc = demo::grid(3);
        for (op, a, b, v) in ops {
            let r = doc.rev();
            let cmd = cmd_for(&mut doc, op, a, b, v);
            cmd.apply(&mut doc).unwrap();
            prop_assert!(doc.rev() > r);
        }
    }
}

#[test]
fn coalesced_edits_undo_in_one_step() {
    let mut doc = demo::grid(2);
    let id = doc.shapes().next().unwrap().id;
    let orig = doc.get(id).unwrap().rect;
    let mut st = UndoStack::default();
    for i in 1..=5 {
        let r = Rect::new(i as f64, 0.0, i as f64 + 10.0, 10.0);
        st.exec(&mut doc, Command::SetRects(vec![(id, r)]), Some(7))
            .unwrap();
    }
    assert_eq!(st.len(), 1);
    assert_eq!(doc.get(id).unwrap().rect.x0, 5.0);
    assert!(st.undo(&mut doc));
    assert_eq!(doc.get(id).unwrap().rect, orig);
    assert!(st.redo(&mut doc));
    assert_eq!(doc.get(id).unwrap().rect.x0, 5.0);
}

#[test]
fn different_or_missing_keys_do_not_coalesce() {
    let mut doc = demo::grid(2);
    let id = doc.shapes().next().unwrap().id;
    let mut st = UndoStack::default();
    let r = |x| Command::SetRects(vec![(id, Rect::new(x, 0.0, x + 1.0, 1.0))]);
    st.exec(&mut doc, r(1.0), Some(1)).unwrap();
    st.exec(&mut doc, r(2.0), Some(2)).unwrap();
    st.exec(&mut doc, r(3.0), None).unwrap();
    st.exec(&mut doc, r(4.0), None).unwrap();
    assert_eq!(st.len(), 4);
}

#[test]
fn history_is_capped_at_500_dropping_oldest() {
    let mut doc = demo::grid(1);
    let id = doc.shapes().next().unwrap().id;
    let mut st = UndoStack::default();
    for i in 0..600 {
        st.exec(&mut doc, Command::SetLabel(id, format!("v{i}")), None)
            .unwrap();
    }
    assert_eq!(st.len(), 500);
    while st.undo(&mut doc) {}
    // Oldest 100 steps are gone: we land on the state after edit 99.
    assert_eq!(doc.get(id).unwrap().label, "v99");
}

#[test]
fn new_edit_clears_redo() {
    let mut doc = demo::grid(1);
    let id = doc.shapes().next().unwrap().id;
    let mut st = UndoStack::new(10);
    st.exec(&mut doc, Command::SetLabel(id, "a".into()), None)
        .unwrap();
    st.undo(&mut doc);
    assert!(st.can_redo());
    st.exec(&mut doc, Command::SetLabel(id, "b".into()), None)
        .unwrap();
    assert!(!st.can_redo());
}

#[test]
fn failed_batch_rolls_back_and_leaves_rev_semantics_sane() {
    let mut doc = demo::grid(3);
    let ids: Vec<_> = doc.shapes().map(|s| s.id).collect();
    let before = doc.clone();
    let bad = Command::Batch(vec![
        Command::SetLabel(ids[0], "changed".into()),
        Command::Remove(vec![ids[1]]),
        Command::SetLabel(ElementId(9999), "nope".into()),
    ]);
    assert_eq!(
        bad.apply(&mut doc),
        Err(CmdError::UnknownElement(ElementId(9999)))
    );
    assert_eq!(doc, before);
}

#[test]
fn failed_nested_batch_rolls_back() {
    let mut doc = demo::grid(3);
    let ids: Vec<_> = doc.shapes().map(|s| s.id).collect();
    let before = doc.clone();
    let bad = Command::Batch(vec![
        Command::Batch(vec![
            Command::Remove(vec![ids[0]]),
            Command::SetLabel(ids[1], "z".into()),
        ]),
        Command::Remove(vec![ids[0]]), // already removed
    ]);
    assert!(bad.apply(&mut doc).is_err());
    assert_eq!(doc, before);
}

#[test]
fn remove_restores_original_z_order() {
    let mut doc = demo::grid(5);
    let ids: Vec<_> = doc.shapes().map(|s| s.id).collect();
    let before = doc.clone();
    let inv = Command::Remove(vec![ids[3], ids[0], ids[2]])
        .apply(&mut doc)
        .unwrap();
    assert_eq!(doc.len(), 2);
    inv.apply(&mut doc).unwrap();
    assert_eq!(doc, before);
    assert_eq!(doc.index_of(ids[3]), Some(3));
}

#[test]
fn duplicate_add_is_rejected_without_change() {
    let mut doc = demo::grid(2);
    let s = doc.shapes().next().unwrap().clone();
    let before = doc.clone();
    assert_eq!(
        Command::Add(vec![s.clone()]).apply(&mut doc),
        Err(CmdError::Duplicate(s.id))
    );
    assert_eq!(doc, before);
}

#[test]
fn command_serde_roundtrip() {
    let doc = demo::grid(3);
    let ids: Vec<_> = doc.shapes().map(|s| s.id).collect();
    let cmd = Command::Batch(vec![
        Command::Add(vec![doc.shapes().next().unwrap().clone()]),
        Command::Remove(ids.clone()),
        Command::Restore(vec![(1, doc.shapes().nth(1).unwrap().clone())]),
        Command::SetRects(vec![(ids[0], Rect::new(0.5, 1.5, 2.5, 3.5))]),
        Command::SetLabel(ids[2], "héllo \"q\"".into()),
        Command::Batch(vec![]),
    ]);
    let json = serde_json::to_string(&cmd).unwrap();
    let back: Command = serde_json::from_str(&json).unwrap();
    assert_eq!(cmd, back);
}

#[test]
fn bounds_and_alloc_after_restore() {
    let mut doc = demo::grid(2);
    let ids: Vec<_> = doc.shapes().map(|s| s.id).collect();
    let inv = Command::Remove(ids.clone()).apply(&mut doc).unwrap();
    assert!(doc.bounds().is_none());
    inv.apply(&mut doc).unwrap();
    assert!(doc.bounds().is_some());
    let fresh = doc.alloc_id();
    assert!(!ids.contains(&fresh));
}

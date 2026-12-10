//! Property test: any sequence of edits, undone and redone, restores the text byte for byte and
//! the sidecar exactly, and an unedited save is byte-identical.

mod support;

use alp_core::LayoutSidecar;
use alp_render::text::ApproxMeasurer;
use alp_sync::{DocumentEngine, EngineSettings, SourceChange};
use kurbo::Rect;
use proptest::prelude::*;
use support::*;

const M: ApproxMeasurer = ApproxMeasurer;

#[derive(Debug, Clone)]
enum Op {
    Add(u8),
    Rename(u8, u8),
    Remove(u8),
    Connect(u8, u8),
    Move(u8, i16, i16),
    TypeLine,
    TypeBroken,
    FixBroken,
    Paste(u8),
    Arrange,
    PreambleTitle(u8),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => any::<u8>().prop_map(Op::Add),
        2 => (any::<u8>(), any::<u8>()).prop_map(|(a, b)| Op::Rename(a, b)),
        2 => any::<u8>().prop_map(Op::Remove),
        3 => (any::<u8>(), any::<u8>()).prop_map(|(a, b)| Op::Connect(a, b)),
        3 => (any::<u8>(), -500i16..500, -500i16..500).prop_map(|(a, x, y)| Op::Move(a, x, y)),
        2 => Just(Op::TypeLine),
        1 => Just(Op::TypeBroken),
        1 => Just(Op::FixBroken),
        1 => any::<u8>().prop_map(Op::Paste),
        1 => Just(Op::Arrange),
        1 => any::<u8>().prop_map(Op::PreambleTitle),
        4 => Just(Op::Undo),
        3 => Just(Op::Redo),
    ]
}

#[derive(Clone)]
struct State {
    body: String,
    sidecar: LayoutSidecar,
}

fn snapshot(e: &DocumentEngine) -> State {
    State {
        body: e.body().to_owned(),
        sidecar: e.sidecar().clone(),
    }
}

fn check_invariants(e: &DocumentEngine) {
    if let Some(model) = e.model() {
        // Every node has a rectangle that is saved under its layout key.
        for el in e.elements().iter().filter(|el| el.ends.is_none()) {
            let r = e.geometry().rects.get(&el.id).expect("rect for every node");
            // While the code has errors the canvas shows the last valid model, whose elements the
            // sidecar may not know after an undo.
            if !e.has_errors() {
                assert_eq!(e.sidecar().positions.get(&el.layout_key), Some(r));
            }
        }
        assert_eq!(model.elements().len(), e.elements().len());
        // Ids are unique.
        let mut ids: Vec<_> = e.elements().iter().map(|el| el.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), e.elements().len());
    }
    let saved = e.save_text();
    assert!(saved.starts_with(e.body()));
    // Saved text opens to the same elements and positions.
    let again = DocumentEngine::new(resolver(), &saved, EngineSettings::default());
    assert_eq!(again.body().trim_end(), e.body().trim_end());
    if !e.has_errors() && e.model().is_some() {
        assert_eq!(again.elements().len(), e.elements().len());
        // Without a block the file carries no layout and the diagram is laid out afresh.
        let with_block = !again.tail().is_empty();
        for el in e
            .elements()
            .iter()
            .filter(|_| with_block)
            .filter(|el| el.ends.is_none())
        {
            assert_eq!(
                again.sidecar().positions.get(&el.layout_key),
                e.sidecar().positions.get(&el.layout_key)
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    #[test]
    fn undo_redo_restores_text_and_sidecar_exactly(ops in proptest::collection::vec(op(), 1..40)) {
        let mut e = DocumentEngine::new(resolver(), HAND, EngineSettings::default());
        let original = HAND.to_owned();
        let mut states = vec![snapshot(&e)];
        let mut cursor = 0usize;
        let mut typed = 0u32;
        let mut burst = 0u64;

        for o in ops {
            let rev = e.revision();
            let n = e.elements().iter().filter(|el| el.ends.is_none()).count().max(1);
            let nodes: Vec<_> = e.elements().iter().filter(|el| el.ends.is_none()).map(|el| el.id).collect();
            let pick = |i: u8| nodes.get(i as usize % n).copied();
            match o {
                Op::Undo => {
                    let did = e.undo().is_some();
                    prop_assert_eq!(did, cursor > 0);
                    if did { cursor -= 1; }
                    prop_assert_eq!(e.body(), states[cursor].body.as_str());
                    prop_assert_eq!(e.sidecar(), &states[cursor].sidecar);
                    check_invariants(&e);
                    continue;
                }
                Op::Redo => {
                    let did = e.redo().is_some();
                    prop_assert_eq!(did, cursor + 1 < states.len());
                    if did { cursor += 1; }
                    prop_assert_eq!(e.body(), states[cursor].body.as_str());
                    prop_assert_eq!(e.sidecar(), &states[cursor].sidecar);
                    check_invariants(&e);
                    continue;
                }
                Op::Add(i) => {
                    let _ = e.apply_command(add_node(&format!("p{i}"), &format!("P {i}")), &M);
                }
                Op::Rename(i, k) => {
                    if let Some(id) = pick(i) {
                        let _ = e.apply_command(rename(id, &format!("R{k}")), &M);
                    }
                }
                Op::Remove(i) => {
                    if let Some(id) = pick(i) {
                        let _ = e.apply_command(remove(&[id]), &M);
                    }
                }
                Op::Connect(i, j) => {
                    if let (Some(a), Some(b)) = (pick(i), pick(j)) {
                        let _ = e.apply_command(connect(a, b), &M);
                    }
                }
                Op::Move(i, x, y) => {
                    if let Some(id) = pick(i) {
                        let (x, y) = (f64::from(x), f64::from(y));
                        e.apply_layout(vec![(id, Rect::new(x, y, x + 90.0, y + 40.0))], None);
                    }
                }
                Op::TypeLine => {
                    typed += 1;
                    burst += 1;
                    let t = format!("{}    node t{typed} \"T{typed}\"\n", e.body());
                    e.replace_source(t, SourceChange::Typing { burst });
                }
                Op::TypeBroken => {
                    burst += 1;
                    let t = format!("{}bogus\n", e.body());
                    e.replace_source(t, SourceChange::Typing { burst });
                }
                Op::FixBroken => {
                    let t = e.body().replace("bogus\n", "");
                    e.replace_source(t, SourceChange::Paste);
                }
                Op::Paste(k) => {
                    let t = e.body().replace("Alpha", &format!("Al{k}"));
                    e.replace_source(t, SourceChange::Paste);
                }
                Op::Arrange => {
                    e.auto_arrange(&M);
                }
                Op::PreambleTitle(k) => {
                    let _ = e.edit_preamble(&["title"], Some(serde_json::json!(format!("T{k}"))));
                }
            }
            if e.revision() != rev {
                states.truncate(cursor + 1);
                states.push(snapshot(&e));
                cursor += 1;
                prop_assert!(e.can_undo());
            } else {
                prop_assert_eq!(e.body(), states[cursor].body.as_str());
                prop_assert_eq!(e.sidecar(), &states[cursor].sidecar);
            }
            check_invariants(&e);
        }

        // Undo everything: the original text and layout come back, and saving is byte-identical.
        while e.undo().is_some() {}
        prop_assert_eq!(e.body(), original.as_str());
        prop_assert_eq!(e.sidecar(), &states[0].sidecar);
        prop_assert_eq!(e.save_text(), original);
        prop_assert!(!e.dirty());
        // And redo everything: the final state.
        while e.redo().is_some() {}
        prop_assert_eq!(e.body(), states.last().map(|s| s.body.as_str()).unwrap_or_default());
        prop_assert_eq!(e.sidecar(), &states.last().unwrap().sidecar);
    }

    /// The engine never panics on arbitrary text and always saves what it holds.
    #[test]
    fn arbitrary_text_never_panics(text in "(toy\n)?([ \t]{0,4}(node [a-c] \"[A-Z]{0,3}\"|edge [a-c] [a-c]|%% x|bogus|)\n){0,12}") {
        let mut e = DocumentEngine::new(resolver(), &text, EngineSettings::default());
        prop_assert_eq!(e.save_text(), text.clone());
        e.replace_source(format!("{text}node z \"Z\"\n"), SourceChange::Paste);
        let _ = e.undo();
        prop_assert_eq!(e.body(), text.as_str());
        let _ = e.redo();
    }
}

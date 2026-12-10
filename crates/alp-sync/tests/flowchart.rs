//! The document engine on a real flowchart: layout, canvas edits as minimal text edits, undo,
//! and byte-identical saving (spec §16.3 release gates).

use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::text::ApproxMeasurer;
use alp_sync::{DocumentEngine, EngineSettings};

const SRC: &str =
    "%% my flow\nflowchart TD\n    A[Start] --> B{Ok?}\n    B -->|Yes| C[Done]\n    B -->|No| A\n";

fn engine() -> DocumentEngine {
    DocumentEngine::from_registry(SRC, EngineSettings::default())
}

fn id_of(e: &DocumentEngine, name: &str) -> ElementId {
    e.elements()
        .iter()
        .find(|r| r.mermaid_id.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name}"))
        .id
}

fn lines(s: &str) -> Vec<&str> {
    s.lines().collect()
}

fn changed_lines(a: &str, b: &str) -> usize {
    let (la, lb) = (lines(a), lines(b));
    let pre = la.iter().zip(&lb).take_while(|(x, y)| x == y).count();
    let suf = la[pre..]
        .iter()
        .rev()
        .zip(lb[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    (la.len() - pre - suf).max(lb.len() - pre - suf)
}

#[test]
fn opens_with_geometry_and_saves_byte_identical() {
    let e = engine();
    assert!(!e.has_errors());
    assert_eq!(e.elements().len(), 3 + 3);
    for r in e.elements() {
        if r.ends.is_none() {
            assert!(
                e.geometry().rects.contains_key(&r.id),
                "{:?} has no rect",
                r.mermaid_id
            );
        } else {
            assert!(
                e.geometry().routes.contains_key(&r.id),
                "edge without route"
            );
        }
    }
    assert_eq!(e.save_text(), SRC);
}

#[test]
fn canvas_edits_change_only_affected_lines_and_undo_restores() {
    let mut e = engine();
    let m = ApproxMeasurer;
    let a = id_of(&e, "A");
    let before = e.body().to_string();

    let r = e
        .apply_command(
            ModelCommand::SetProperty {
                ids: vec![a],
                key: "label".into(),
                value: PropValue::Str("Begin".into()),
            },
            &m,
        )
        .expect("label");
    assert!(!r.fell_back);
    assert_eq!(changed_lines(&before, e.body()), 1);
    assert!(e.body().contains("A[Begin] --> B{Ok?}"));
    assert!(e.body().starts_with("%% my flow\n"));

    let b = id_of(&e, "B");
    let c = id_of(&e, "C");
    let mid = e.body().to_string();
    let r = e
        .apply_command(
            ModelCommand::Connect {
                from: c,
                to: b,
                props: vec![],
            },
            &m,
        )
        .expect("connect");
    assert!(!r.fell_back);
    assert_eq!(changed_lines(&mid, e.body()), 1);
    assert_eq!(r.new_elements.len(), 1);

    let mid = e.body().to_string();
    let r = e
        .apply_command(
            ModelCommand::AddElement {
                kind: ElementKind::new("node"),
                id_hint: None,
                props: vec![("label".into(), PropValue::Str("New".into()))],
                parent: None,
            },
            &m,
        )
        .expect("add");
    assert!(!r.fell_back);
    assert_eq!(changed_lines(&mid, e.body()), 1);
    let new = r.new_elements[0];
    assert!(e.geometry().rects.contains_key(&new), "new node is placed");

    while e.can_undo() {
        e.undo();
    }
    assert_eq!(e.body(), before);
    assert_eq!(e.save_text(), SRC);
}

#[test]
fn moving_a_node_changes_only_the_layout_block() {
    let mut e = engine();
    let a = id_of(&e, "A");
    let r = *e.geometry().rects.get(&a).unwrap();
    e.apply_layout(vec![(a, r + kurbo::Vec2::new(40.0, 10.0))], None);
    assert_eq!(e.body(), SRC);
    let saved = e.save_text();
    assert!(saved.starts_with(SRC));
    assert!(saved.contains("%% @alpana v1"));
    // Re-open: the position comes back.
    let e2 = DocumentEngine::from_registry(&saved, EngineSettings::default());
    let a2 = id_of(&e2, "A");
    assert_eq!(e2.geometry().rects.get(&a2), e.geometry().rects.get(&a));
}

#[test]
fn code_edit_keeps_geometry_of_matched_elements() {
    let mut e = engine();
    let b = id_of(&e, "B");
    let rect = *e.geometry().rects.get(&b).unwrap();
    let new = SRC.replace("C[Done]", "C[Finished]");
    e.replace_source(new, alp_sync::SourceChange::Paste);
    assert!(!e.has_errors());
    assert_eq!(e.geometry().rects.get(&id_of(&e, "B")), Some(&rect));
}

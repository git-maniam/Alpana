//! The Use Case journey (M4 plan, K-UseCase): start from the first template, add two palette
//! items, connect them, rename one in place, delete one, check the Code text, then save and
//! reopen. Driven headlessly against the real kind through [`Editor`].

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect};
use std::collections::HashMap;

fn add(ed: &mut Editor, item: &str, at: (f64, f64)) -> ElementId {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(at.0, at.1),
            parent: None,
        })
        .unwrap_or_else(|e| panic!("add {item}: {e:?}"));
    assert_eq!(r.new_elements.len(), 1, "one element per palette drop");
    r.new_elements[0]
}

fn lines(s: &str) -> Vec<&str> {
    s.lines().collect()
}

/// Rectangle by Mermaid id (or the layout key for elements without one).
fn rects(ed: &Editor) -> HashMap<String, Rect> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none())
        .map(|e| {
            let key = e.mermaid_id.clone().unwrap_or_else(|| e.layout_key.clone());
            (key, ed.engine().geometry().rects[&e.id])
        })
        .collect()
}

fn template() -> String {
    let probe = Editor::new("usecase-beta\n");
    let kind = probe
        .engine()
        .kind()
        .expect("the usecase kind is registered");
    kind.templates()[0].source.to_string()
}

#[test]
fn journey_usecase_template_edit_save_and_reopen() {
    let src = template();
    let mut ed = Editor::new(&src);
    assert!(!ed.has_errors(), "the template parses");
    assert_eq!(ed.source(), src);
    let start = rects(&ed);
    for id in ["Customer", "Clerk", "Browse", "Order", "Pay", "Shop"] {
        assert!(start.contains_key(id), "{id} is on the canvas");
    }

    // Two palette drops: a hollow actor and a rectangular use case.
    let auditor = add(&mut ed, "actor:hollow", (-300.0, 200.0));
    let report = add(&mut ed, "usecase:rect", (-300.0, 400.0));
    let text = ed.source().to_owned();
    assert!(text.contains("type: hollow"), "{text}");
    assert!(text.contains("[\"Use case\"]"), "{text}");
    assert!(text.starts_with(&src), "existing text is untouched\n{text}");
    assert!(!ed.has_errors());

    // Connect them.
    ed.dispatch(CanvasAction::Connect {
        from: auditor,
        to: report,
        at: kurbo::Point::ZERO,
    })
    .unwrap();
    let connected = ed.source().to_owned();
    assert_eq!(
        lines(&connected).len(),
        lines(&text).len() + 1,
        "{connected}"
    );
    assert!(connected.contains(" --> "), "{connected}");

    // Rename the actor in place: one line changes.
    let before = ed.source().to_owned();
    ed.dispatch(CanvasAction::EditLabel {
        id: auditor,
        text: "Auditor".into(),
    })
    .unwrap();
    let after = ed.source().to_owned();
    let (b, a) = (lines(&before), lines(&after));
    assert_eq!(b.len(), a.len());
    let changed: Vec<usize> = (0..b.len()).filter(|i| b[*i] != a[*i]).collect();
    assert_eq!(changed.len(), 1, "{after}");
    assert!(a[changed[0]].contains("\"Auditor\""), "{after}");

    // Delete the use case: its line and the relationship line go, nothing else changes.
    ed.dispatch(CanvasAction::Delete(vec![report])).unwrap();
    let deleted = ed.source().to_owned();
    assert_eq!(lines(&deleted).len(), lines(&after).len() - 2, "{deleted}");
    assert!(!deleted.contains("Use case"), "{deleted}");
    assert!(deleted.contains("\"Auditor\""), "{deleted}");
    assert!(deleted.starts_with(&src), "{deleted}");
    assert!(!ed.has_errors());

    // Save and reopen: same text, same rectangles.
    let saved = ed.save_text();
    assert!(saved.contains("%% @alpana"), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), deleted);
    let (r1, r2) = (rects(&ed), rects(&reopened));
    assert_eq!(r1.len(), r2.len());
    for (k, a) in &r1 {
        let b = r2
            .get(k)
            .unwrap_or_else(|| panic!("{k} missing after reopen"));
        let close = (a.x0 - b.x0).abs() < 0.5
            && (a.y0 - b.y0).abs() < 0.5
            && (a.x1 - b.x1).abs() < 0.5
            && (a.y1 - b.y1).abs() < 0.5;
        assert!(close, "{k}: {a:?} vs {b:?}");
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn journey_usecase_undo_restores_the_text() {
    let src = template();
    let mut ed = Editor::new(&src);
    add(&mut ed, "actor:normal", (-300.0, 200.0));
    assert_ne!(ed.source(), src);
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), src);
}

//! The draw, edit, save and reopen journey for the Class diagram, driven headlessly through
//! [`Editor`] against the real class kind.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect};

fn add(ed: &mut Editor, item: &str, at: (f64, f64)) -> ElementId {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(at.0, at.1),
            parent: None,
        })
        .expect("add");
    assert_eq!(r.new_elements.len(), 1, "one element per palette drop");
    r.new_elements[0]
}

fn boxes(ed: &Editor) -> Vec<Rect> {
    let mut v: Vec<Rect> = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none() && !e.is_container)
        .map(|e| ed.engine().geometry().rects[&e.id])
        .collect();
    v.sort_by_key(|r| (r.x0 as i64, r.y0 as i64));
    v
}

fn same_rects(a: &[Rect], b: &[Rect]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            (p.x0 - q.x0).abs() < 0.5
                && (p.y0 - q.y0).abs() < 0.5
                && (p.x1 - q.x1).abs() < 0.5
                && (p.y1 - q.y1).abs() < 0.5
        })
}

#[test]
fn journey_class_draw_edit_save_and_reopen() {
    let mut ed = Editor::new("classDiagram\n");
    assert!(!ed.has_errors());

    let a = add(&mut ed, "classifier:class", (0.0, 0.0));
    ed.dispatch(CanvasAction::EditLabel {
        id: a,
        text: "Order".into(),
    })
    .unwrap();
    let b = add(&mut ed, "classifier:interface", (320.0, 0.0));
    ed.dispatch(CanvasAction::EditLabel {
        id: b,
        text: "Payable".into(),
    })
    .unwrap();

    let r = ed
        .dispatch(CanvasAction::Connect {
            from: a,
            to: b,
            at: kurbo::Point::ZERO,
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 1, "one relation");

    let src = ed.source().to_owned();
    assert!(src.starts_with("classDiagram\n"), "{src}");
    assert!(src.contains("Order"), "{src}");
    assert!(src.contains("<<Interface>>"), "{src}");
    assert_eq!(src.matches("-->").count(), 1, "{src}");
    assert!(!ed.has_errors(), "{src}");

    // A connection to a brand new element adds a class and a relation.
    let r = ed
        .dispatch(CanvasAction::ConnectToNew {
            from: a,
            item: "classifier:class".into(),
            at: Point::new(0.0, 260.0),
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 2, "a class and a relation");
    assert_eq!(boxes(&ed).len(), 3);

    // Deleting a class removes its relations and nothing else.
    ed.dispatch(CanvasAction::Delete(vec![b])).unwrap();
    let after = ed.source().to_owned();
    assert!(!after.contains("Payable"), "{after}");
    assert!(after.contains("Order"), "{after}");
    assert_eq!(after.matches("-->").count(), 1, "{after}");
    assert!(!ed.has_errors(), "{after}");

    // Undo brings it back.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert!(ed.source().contains("Payable"), "{}", ed.source());
    assert_eq!(ed.source().matches("-->").count(), 2, "{}", ed.source());

    // Saving writes the layout block; reopening restores the same rectangles.
    let text = ed.source().to_owned();
    let saved = ed.save_text();
    assert!(saved.contains("%% @alpana"), "{saved}");
    assert!(saved.starts_with(&text));
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), text);
    assert!(
        same_rects(&boxes(&ed), &boxes(&reopened)),
        "{:?} vs {:?}",
        boxes(&ed),
        boxes(&reopened)
    );
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn a_member_row_dragged_within_its_compartment_reorders_the_members() {
    let src = "classDiagram\n    class Animal {\n        +int age\n        +String name\n        +eat() void\n        +sleep() void\n    }\n";
    let mut ed = Editor::new(src);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let id = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.mermaid_id.as_deref() == Some("Animal"))
        .unwrap()
        .id;
    // Rows: 0 age, 1 name, 2 eat, 3 sleep. Move `sleep` above `eat`.
    ed.dispatch(CanvasAction::MoveRow {
        owner: id,
        from: 3,
        to: 2,
    })
    .unwrap();
    let s = ed.source().to_owned();
    assert!(
        s.find("+sleep()").unwrap() < s.find("+eat()").unwrap(),
        "{s}"
    );
    assert!(!ed.has_errors(), "{s}");
    // Moving an attribute below the methods is refused: the source stays.
    ed.dispatch(CanvasAction::MoveRow {
        owner: id,
        from: 0,
        to: 4,
    })
    .unwrap();
    assert_eq!(ed.source(), s);
    // One undo takes the first move back.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), src);
}

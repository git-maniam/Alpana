//! The Swimlanes journey, driven headlessly through [`Editor`] against the real kind
//! (M4 plan §7): create from the first template, add two palette items, connect them, edit a
//! label in place, delete one, check the Code text, save and reopen.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect};

fn template() -> String {
    let probe = Editor::new("swimlane-beta LR\n");
    let kind = probe
        .engine()
        .kind()
        .expect("the swimlane kind is registered");
    assert_eq!(kind.id().0, "swimlane");
    kind.templates()[0].source.to_string()
}

fn add_in(ed: &mut Editor, item: &str, at: (f64, f64), parent: Option<ElementId>) -> ElementId {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(at.0, at.1),
            parent,
        })
        .unwrap_or_else(|e| panic!("add {item}: {e}"));
    assert_eq!(r.new_elements.len(), 1, "one element per drop of {item}");
    assert!(!r.fell_back, "{item} was planned as a minimal edit");
    r.new_elements[0]
}

/// The rectangle of every element that is not an edge, keyed by layout key.
fn rects(ed: &Editor) -> Vec<(String, Rect)> {
    let mut v: Vec<(String, Rect)> = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_none())
        .map(|e| (e.layout_key.clone(), ed.engine().geometry().rects[&e.id]))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn close(a: Rect, b: Rect) -> bool {
    (a.x0 - b.x0).abs() < 0.5
        && (a.y0 - b.y0).abs() < 0.5
        && (a.x1 - b.x1).abs() < 0.5
        && (a.y1 - b.y1).abs() < 0.5
}

fn changed_lines(before: &str, after: &str) -> usize {
    let (b, a): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    assert_eq!(
        b.len(),
        a.len(),
        "line count changed:\n{before}\n--\n{after}"
    );
    (0..b.len()).filter(|i| b[*i] != a[*i]).count()
}

fn id_of(ed: &Editor, key: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.layout_key == key)
        .unwrap_or_else(|| panic!("no element {key}"))
        .id
}

#[test]
fn journey_create_add_connect_edit_delete_save_reopen() {
    let tpl = template();
    let mut ed = Editor::new(&tpl);
    assert!(!ed.has_errors());
    assert_eq!(ed.source(), tpl);
    for e in ed.engine().elements().iter().filter(|e| e.ends.is_none()) {
        assert!(
            ed.engine().geometry().rects.contains_key(&e.id),
            "{:?} has no rectangle",
            e.layout_key
        );
    }

    // A lane, then a task dropped into it.
    let lane = add_in(&mut ed, "lane:lane", (0.0, 400.0), None);
    assert!(
        ed.source()
            .ends_with("    subgraph lane1 [Lane]\n    end\n"),
        "{}",
        ed.source()
    );
    let task = add_in(&mut ed, "shape:rect", (40.0, 420.0), Some(lane));
    assert!(
        ed.source()
            .ends_with("    subgraph lane1 [Lane]\n        n1[Process]\n    end\n"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors());

    // Connect the new task to an existing one: one new edge line.
    let before = ed.source().to_owned();
    let fix = id_of(&ed, "fix");
    let r = ed
        .dispatch(CanvasAction::Connect {
            from: fix,
            to: task,
            at: kurbo::Point::ZERO,
        })
        .unwrap();
    assert_eq!(r.new_elements.len(), 1);
    assert!(!r.fell_back);
    assert_eq!(
        ed.source(),
        before.replacen(
            "    answer --> receive\n",
            "    answer --> receive\n    fix --> n1\n",
            1
        )
    );

    // Edit the label in place: exactly one line changes.
    let before = ed.source().to_owned();
    ed.dispatch(CanvasAction::EditLabel {
        id: task,
        text: "Archive".into(),
    })
    .unwrap();
    assert_eq!(changed_lines(&before, ed.source()), 1);
    assert!(
        ed.source().contains("        n1[Archive]\n"),
        "{}",
        ed.source()
    );

    // Deleting the task takes its edge with it.
    ed.dispatch(CanvasAction::Delete(vec![task])).unwrap();
    assert!(!ed.source().contains("n1"), "{}", ed.source());
    assert!(!ed.has_errors());

    // Save, reopen: same text and the same rectangles.
    let saved = ed.save_text();
    assert!(saved.contains("%% @alpana"), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), ed.source());
    let (before, after) = (rects(&ed), rects(&reopened));
    assert_eq!(before.len(), after.len());
    for ((ka, ra), (kb, rb)) in before.iter().zip(&after) {
        assert_eq!(ka, kb);
        assert!(close(*ra, *rb), "{ka}: {ra:?} vs {rb:?}");
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn undo_returns_to_the_template() {
    let tpl = template();
    let mut ed = Editor::new(&tpl);
    add_in(&mut ed, "lane:lane", (0.0, 400.0), None);
    assert_ne!(ed.source(), tpl);
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), tpl);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert!(ed.source().contains("subgraph lane1 [Lane]"));
}

#[test]
fn dragging_a_lane_past_its_neighbour_reorders_the_block() {
    let tpl = template();
    let mut ed = Editor::new(&tpl);
    let (customer, support) = (id_of(&ed, "customer"), id_of(&ed, "support"));
    let (rc, rs) = (
        ed.engine().geometry().rects[&customer],
        ed.engine().geometry().rects[&support],
    );
    // LR: lanes are rows. Drop the first lane so its centre is below the second one's.
    let moved = rc + kurbo::Vec2::new(0.0, rs.center().y - rc.center().y + 10.0);
    ed.dispatch(CanvasAction::SetRects(vec![(customer, moved)]))
        .unwrap();
    let src = ed.source();
    let (i_support, i_customer) = (
        src.find("subgraph support").unwrap(),
        src.find("subgraph customer").unwrap(),
    );
    assert!(i_support < i_customer, "{src}");
    assert!(!ed.has_errors());
}

#[test]
fn a_node_dropped_on_another_lane_moves_its_statement() {
    let src = "swimlane-beta LR\n    subgraph a\n        a1[First]\n    end\n    subgraph b\n        b1[Second]\n    end\n    loose[Loose]\n";
    let mut ed = Editor::new(src);
    let (loose, b) = (id_of(&ed, "loose"), id_of(&ed, "b"));
    let r = ed
        .dispatch(CanvasAction::Reparent {
            ids: vec![loose],
            parent: Some(b),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert_eq!(
        ed.source(),
        "swimlane-beta LR\n    subgraph a\n        a1[First]\n    end\n    subgraph b\n        b1[Second]\n        loose[Loose]\n    end\n"
    );
}

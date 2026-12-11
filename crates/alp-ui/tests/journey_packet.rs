//! The Packet journey (spec §12.22) driven headlessly against the real Packet kind through
//! [`Editor`]: start from the first template, drop two fields into slots, arrange them (drag to
//! reorder, resize the end-bit edge), rename in place, delete, check the code, save and reopen.
//! Packet geometry is derived from the code, so reopening gives the same rectangles.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::{DragAxis, ResizeEdges};
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};
use structured::*;

fn editor_on(template: usize) -> Editor {
    let boot = Editor::new("packet\n");
    let kind = boot.engine().kind().expect("the Packet kind is registered");
    assert_eq!(kind.id().as_str(), "packet");
    Editor::new(kind.templates()[template].source)
}

/// `(id, name, rect)` of every field in source order.
fn fields(ed: &Editor) -> Vec<(ElementId, String, Rect)> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "field")
        .map(|e| (e.id, e.label.clone(), ed.engine().geometry().rects[&e.id]))
        .collect()
}

fn names(ed: &Editor) -> Vec<String> {
    fields(ed).into_iter().map(|f| f.1).collect()
}

fn id_of(ed: &Editor, name: &str) -> ElementId {
    fields(ed)
        .into_iter()
        .find(|f| f.1 == name)
        .unwrap_or_else(|| panic!("no field {name}: {}", ed.source()))
        .0
}

fn assert_near(a: Rect, b: Rect, what: &str) {
    for (p, q) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
        assert!((p - q).abs() < 0.5, "{what}: {a:?} vs {b:?}");
    }
}

#[test]
fn journey_packet_template_drop_arrange_edit_delete_save_reopen() {
    let mut ed = editor_on(0);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_eq!(
        names(&ed),
        [
            "Source Port",
            "Destination Port",
            "Length",
            "Checksum",
            "Data (variable length)"
        ]
    );
    let template_text = ed.source().to_owned();

    // Drop an 8-bit field on the left of row 1: it goes in front of "Length".
    let r = drop_item(&mut ed, "field:8", Point::new(8.0, 70.0));
    let a = r.new_elements[0];
    assert_eq!(
        names(&ed),
        [
            "Source Port",
            "Destination Port",
            "Field",
            "Length",
            "Checksum",
            "Data (variable length)"
        ]
    );
    assert_eq!(
        lines_changed(&template_text, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("    +8: \"Field\"\n"),
        "{}",
        ed.source()
    );
    assert_one_undo_step(&mut ed, &template_text);
    ed.dispatch(CanvasAction::Redo).expect("redo");
    assert!(names(&ed).contains(&"Field".to_owned()));
    let _ = a;

    // Drop a 16-bit field below the last row: it is appended.
    let before = ed.source().to_owned();
    let r = drop_item(&mut ed, "field:16", Point::new(100.0, 400.0));
    let b = r.new_elements[0];
    assert_eq!(names(&ed).last().map(String::as_str), Some("Field"));
    assert_eq!(lines_changed(&before, ed.source()), (0, 1));
    assert!(
        ed.source().ends_with("    +16: \"Field\"\n"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors());

    // Both drops are on the grid and do not overlap.
    let rects: Vec<Rect> = fields(&ed).into_iter().map(|f| f.2).collect();
    for (i, p) in rects.iter().enumerate() {
        for q in &rects[i + 1..] {
            assert!(p.intersect(*q).area() < 1.0, "{p:?} overlaps {q:?}");
        }
    }

    // Arrange: drag "Length" up to the first row, left of everything; only its line moves.
    let length = id_of(&ed, "Length");
    let beh = behaviour_of(&ed, length);
    assert_eq!(beh.drag, DragAxis::Free);
    assert!(beh.resize.contains(ResizeEdges::E) && !beh.resize.contains(ResizeEdges::W));
    let before = ed.source().to_owned();
    drag_by(&mut ed, length, Vec2::new(-400.0, -47.0));
    assert_ne!(ed.source(), before);
    assert!(!ed.has_errors(), "{}", ed.source());
    let order = names(&ed);
    assert!(
        order.iter().position(|n| n == "Length") < order.iter().position(|n| n == "Source Port"),
        "{order:?}"
    );
    let mut old: Vec<&str> = before.lines().collect();
    let mut new: Vec<&str> = ed.source().lines().collect();
    old.sort_unstable();
    new.sort_unstable();
    assert_eq!(
        old, new,
        "a reorder of relative fields moves a line, it does not rewrite one"
    );

    // Resize the end-bit edge of the new 16-bit field by one cell: one line changes.
    let before = ed.source().to_owned();
    let rect = rect_of(&ed, b);
    let r = set_rect(
        &mut ed,
        b,
        Rect::new(rect.x0, rect.y0, rect.x1 + 32.0, rect.y1),
    );
    assert!(r.refused.is_none() && !r.fell_back);
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().ends_with("    +17: \"Field\"\n"),
        "{}",
        ed.source()
    );

    // Rename in place.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: b,
            text: "Flags".into(),
        })
        .expect("rename");
    assert!(!r.fell_back);
    assert!(
        ed.source().ends_with("    +17: \"Flags\"\n"),
        "{}",
        ed.source()
    );

    // Delete the first drop; undo brings it back.
    let before = ed.source().to_owned();
    let first_drop = id_of(&ed, "Field");
    ed.select(vec![first_drop]);
    let r = ed
        .dispatch(CanvasAction::Delete(vec![first_drop]))
        .expect("delete");
    assert!(!r.fell_back, "delete is a minimal edit");
    assert!(ed.selection().is_empty());
    assert_eq!(lines_changed(&before, ed.source()), (1, 0));
    assert!(!names(&ed).contains(&"Field".to_owned()));
    assert_one_undo_step(&mut ed, &before);
    ed.dispatch(CanvasAction::Redo).expect("redo");

    // The code: valid, title kept, every field relative, nothing regenerated.
    let src = ed.source().to_owned();
    assert!(!ed.has_errors(), "{src}");
    assert!(src.starts_with("packet\n    title UDP Packet\n"), "{src}");
    assert!(src.contains("\"Flags\""), "{src}");

    // Save and reopen: same text, same rectangles, and a second save is byte identical.
    let saved = ed.save_text();
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let (x, y) = (fields(&ed), fields(&reopened));
    assert_eq!(x.len(), y.len());
    for ((_, n1, r1), (_, n2, r2)) in x.iter().zip(&y) {
        assert_eq!(n1, n2);
        assert_near(*r1, *r2, n1);
    }
    assert_eq!(reopened.save_text(), saved);
}

#[test]
fn absolute_fields_are_rewritten_when_a_field_grows_or_is_dropped_in() {
    let mut ed = editor_on(1);
    assert!(!ed.has_errors());
    let before = ed.source().to_owned();
    let n = fields(&ed).len();
    // Grow "Reserved" (100-105) by two bits: it and every absolute field after it change.
    let id = id_of(&ed, "Reserved");
    let rect = rect_of(&ed, id);
    set_rect(
        &mut ed,
        id,
        Rect::new(rect.x0, rect.y0, rect.x1 + 64.0, rect.y1),
    );
    assert!(!ed.has_errors(), "{}", ed.source());
    assert!(
        ed.source().contains("100-107: \"Reserved\""),
        "{}",
        ed.source()
    );
    assert!(ed.source().contains("108: \"URG\""), "{}", ed.source());
    assert!(
        ed.source().contains("114-129: \"Window\""),
        "{}",
        ed.source()
    );
    let changed = lines_changed(&before, ed.source());
    assert_eq!(changed, (8, 8), "the grown field and the seven after it");
    assert_one_undo_step(&mut ed, &before);

    // Drop a 1-bit field on "ACK": a one-bit field has no left half, so it goes after it.
    let ack = rect_of(&ed, id_of(&ed, "ACK"));
    let at = ack.center();
    let r = drop_item(&mut ed, "field:1", at);
    assert!(!r.fell_back);
    assert_eq!(fields(&ed).len(), n + 1);
    let src = ed.source();
    assert!(src.contains("108: \"Field\""), "{src}");
    assert!(src.contains("109: \"PSH\""), "{src}");
    assert!(src.contains("113-128: \"Window\""), "{src}");
    assert!(!ed.has_errors());
}

#[test]
fn descending_order_resizes_at_the_west_edge_and_indicator_follows_the_pointer() {
    let mut ed = Editor::new(
        "---\nconfig:\n  packet:\n    bitOrder: descending\n    bitsPerRow: 16\n---\npacket\n    0-7: \"DATA\"\n    +4: \"TYPE\"\n    +4: \"END\"\n",
    );
    assert!(!ed.has_errors());
    let data = id_of(&ed, "DATA");
    let beh = behaviour_of(&ed, data);
    assert!(beh.resize.contains(ResizeEdges::W) && !beh.resize.contains(ResizeEdges::E));
    // Bit 0 is at the right: DATA is the right half of the row, 8 cells wide.
    let r = rect_of(&ed, data);
    assert!(
        r.x0 > 200.0 && (r.width() - (8.0 * 32.0 - 5.0)).abs() < 0.5,
        "{r:?}"
    );
    // Widen it towards the left by one cell: bits 0-8.
    set_rect(&mut ed, data, Rect::new(r.x0 - 32.0, r.y0, r.x1, r.y1));
    assert!(ed.source().contains("0-8: \"DATA\""), "{}", ed.source());
    // The indicator sits at a field boundary on the pointer's row.
    let (a, b) = ed
        .engine()
        .slot_indicator(None, Point::new(500.0, 20.0))
        .expect("an indicator");
    assert!((a.x - b.x).abs() < 1e-9 && a.y < b.y);
}

#[test]
fn bad_inspector_edits_are_refused_with_a_reason() {
    let mut ed = editor_on(0);
    let before = ed.source().to_owned();
    let id = id_of(&ed, "Length");
    let r = ed.dispatch(CanvasAction::EditLabel {
        id,
        text: "Length".into(),
    });
    assert!(r.is_ok());
    assert_eq!(ed.source(), before, "an unchanged name is not an edit");
    let r = ed.engine().model().expect("model").clone();
    let mut m = r.clone_box();
    let err = m
        .apply(&alp_core::ModelCommand::SetProperty {
            ids: vec![id],
            key: "start".into(),
            value: alp_core::PropValue::Int(3),
        })
        .expect_err("start is derived");
    assert!(err.to_string().contains("starts where"), "{err}");
}

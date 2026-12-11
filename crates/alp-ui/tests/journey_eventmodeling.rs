//! The Event Modeling journey (spec §2.3 applied to Event Modeling) driven headlessly against the
//! real kind through [`Editor`]: start from the first template, drop frames into slots, connect,
//! arrange, edit in place, delete, check the code, save and reopen. Positions are derived from
//! the code, so reopening gives the same rectangles without reading the sidecar.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::DragAxis;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use alp_ui::inspector::InspectorEdit;
use kurbo::{Point, Rect, Vec2};
use structured::*;

/// An editor on the first Event Modeling template.
fn template_editor() -> Editor {
    let boot = Editor::new("eventmodeling\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the Event Modeling kind is registered");
    assert_eq!(kind.id().as_str(), "eventmodeling");
    let template = kind
        .templates()
        .first()
        .expect("Event Modeling has a template");
    Editor::new(template.source)
}

/// The frames in timeline order: id, number, rectangle.
fn frames(ed: &Editor) -> Vec<(ElementId, String, Rect)> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "frame")
        .map(|e| {
            (
                e.id,
                e.mermaid_id.clone().unwrap_or_default(),
                rect_of(ed, e.id),
            )
        })
        .collect()
}

fn frame(ed: &Editor, number: &str) -> (ElementId, Rect) {
    frames(ed)
        .into_iter()
        .find(|f| f.1 == number)
        .map(|f| (f.0, f.2))
        .unwrap_or_else(|| panic!("no frame {number} in\n{}", ed.source()))
}

fn relations(ed: &Editor) -> usize {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_some())
        .count()
}

fn line_of(ed: &Editor, needle: &str) -> usize {
    ed.source()
        .lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line with {needle:?} in\n{}", ed.source()))
}

#[test]
fn journey_eventmodeling_template_drop_connect_arrange_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{}", ed.source());
    let start = frames(&ed).len();
    let rels = relations(&ed);
    assert!(start >= 9, "the template has frames");
    let template_text = ed.source().to_owned();

    // A drop between frames 02 and 03 in the default lane: one new line, the next free number,
    // placed in timeline order.
    let (_, r2) = frame(&ed, "02");
    let (_, r3) = frame(&ed, "03");
    let (_, r1) = frame(&ed, "01");
    let at = Point::new((r2.center().x + r3.center().x) / 2.0, r1.center().y);
    let before = ed.source().to_owned();
    let a = drop_item(&mut ed, "frame:cmd", at).new_elements[0];
    let src = ed.source().to_owned();
    assert_eq!(lines_changed(&before, &src), (0, 1), "{src}");
    assert!(src.contains("tf 10 cmd Command\n"), "{src}");
    assert!(
        line_of(&ed, "tf 10 ") == line_of(&ed, "tf 02 ") + 1,
        "placed after 02:\n{src}"
    );
    assert_one_undo_step(&mut ed, &before);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(ed.source(), src);
    let a = frames(&ed)
        .into_iter()
        .find(|f| f.1 == "10")
        .map_or(a, |f| f.0);

    // A drop at the far right in the lane of the `Cart` namespace takes that namespace.
    let (_, cart) = frame(&ed, "09");
    let at = Point::new(cart.x1 + 200.0, cart.center().y);
    let b = drop_item(&mut ed, "frame:evt", at).new_elements[0];
    let src = ed.source().to_owned();
    assert!(src.contains("    tf 11 evt Cart.Event\n"), "{src}");
    assert!(
        line_of(&ed, "tf 11 ") == line_of(&ed, "tf 09 ") + 1,
        "after the last frame:\n{src}"
    );
    assert_eq!(frames(&ed).len(), start + 2);
    let (_, r10) = frame(&ed, "10");
    let (_, r11) = frame(&ed, "11");
    assert!(r10.x0 < r11.x0, "timeline order is left to right");
    assert!(
        ed.engine()
            .geometry()
            .rects
            .values()
            .all(|r| r.width() > 0.0 && r.height() > 0.0),
        "every shape has a size"
    );

    // Connect: the later frame receives `->> 10`; one line changes.
    let before = ed.source().to_owned();
    let r = connect_at(&mut ed, a, b, Point::ZERO);
    assert_eq!(r.new_elements.len(), 1, "one relation");
    assert_eq!(relations(&ed), rels + 1);
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("tf 11 evt Cart.Event ->> 10\n"),
        "{}",
        ed.source()
    );

    // Arrange: frames drag sideways only; dropping one past a neighbour reorders the lines.
    assert_eq!(behaviour_of(&ed, a).drag, DragAxis::Horizontal);
    assert!(behaviour_of(&ed, a).resize.is_empty());
    let text = ed.source().to_owned();
    drag_by(&mut ed, a, Vec2::new(3.0, 40.0));
    assert_eq!(
        ed.source(),
        text,
        "a small sideways move and a vertical one change nothing"
    );
    let (_, r4) = frame(&ed, "04");
    let (_, r10) = frame(&ed, "10");
    let r = drag_by(
        &mut ed,
        a,
        Vec2::new(r4.center().x - r10.center().x + 20.0, 0.0),
    );
    assert!(!r.fell_back, "a move is a minimal edit");
    assert!(
        line_of(&ed, "tf 10 ") > line_of(&ed, "tf 04 ")
            && line_of(&ed, "tf 10 ") < line_of(&ed, "tf 05 "),
        "now between 04 and 05:\n{}",
        ed.source()
    );
    let order: Vec<String> = frames(&ed).into_iter().map(|f| f.1).collect();
    let (_, rm) = frame(&ed, "10");
    let (_, r04) = frame(&ed, "04");
    let (_, r05) = frame(&ed, "05");
    assert!(r04.x0 < rm.x0 && rm.x0 < r05.x0, "{order:?}");
    assert!(!ed.has_errors(), "{}", ed.source());

    // Edit the label in place; spaces become camel case, a bad name is refused.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: a,
            text: "Place order".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains("tf 10 cmd PlaceOrder\n"),
        "{}",
        ed.source()
    );
    assert!(ed
        .dispatch(CanvasAction::EditLabel {
            id: a,
            text: "a-b".into()
        })
        .is_err());
    assert!(ed.source().contains("PlaceOrder"));

    // The inspector edits the number (the arrow that names it follows) and the namespace.
    ed.apply_inspector_edit(InspectorEdit::Element {
        ids: vec![a],
        key: "number".into(),
        value: alp_core::PropValue::Str("20".into()),
    })
    .unwrap();
    assert!(
        ed.source().contains("tf 20 cmd PlaceOrder\n") && ed.source().contains("->> 20\n"),
        "{}",
        ed.source()
    );
    assert!(ed
        .apply_inspector_edit(InspectorEdit::Element {
            ids: vec![a],
            key: "number".into(),
            value: alp_core::PropValue::Str("01".into()),
        })
        .is_err());

    // Delete the frame: its line and the arrow that named it go, nothing else changes.
    ed.select(vec![a]);
    let r = ed.dispatch(CanvasAction::Delete(vec![a])).unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert!(ed.selection().is_empty());
    assert_eq!(relations(&ed), rels);
    assert!(
        !ed.source().contains("PlaceOrder") && !ed.source().contains("->> 20"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_eq!(
        lines_changed(&template_text, ed.source()),
        (0, 1),
        "only the Cart.Event line is left over"
    );

    // Undo brings it back, redo removes it again.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(frames(&ed).len(), start + 2);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(frames(&ed).len(), start + 1);

    // Save, reopen: same text, same rectangles, and a second save is byte identical.
    let src = ed.source().to_owned();
    let saved = ed.save_text();
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let (before, after) = (frames(&ed), frames(&reopened));
    assert_eq!(before.len(), after.len());
    for ((_, n1, r1), (_, n2, r2)) in before.iter().zip(&after) {
        assert_eq!(n1, n2);
        for (p, q) in [
            (r1.x0, r2.x0),
            (r1.y0, r2.y0),
            (r1.x1, r2.x1),
            (r1.y1, r2.y1),
        ] {
            assert!((p - q).abs() < 0.5, "{n1}: {r1:?} vs {r2:?}");
        }
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn every_palette_item_adds_something_valid() {
    let boot = Editor::new("eventmodeling\n");
    let kind = boot.engine().kind().unwrap();
    let items: Vec<_> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.clone())
        .collect();
    for item in &items {
        assert!(
            kind.icon_scene(&item.icon_shape)
                .is_some_and(|s| !s.is_empty()),
            "{}: icon",
            item.id
        );
        assert!(item.id.contains(':'), "{} is <section>:<item>", item.id);
    }
    let adds: Vec<_> = items.iter().filter(|i| !i.id.starts_with("rel:")).collect();
    assert!(adds.len() >= 7);
    for item in adds {
        let mut ed = Editor::new("eventmodeling\n");
        drop_item(&mut ed, &item.id, Point::new(300.0, 40.0));
        assert!(!ed.has_errors(), "{}: {}", item.id, ed.source());
    }
    // Each type lands in its own lane.
    let mut ed = Editor::new("eventmodeling\n");
    let mut ys = Vec::new();
    for (i, t) in ["ui", "cmd", "evt"].iter().enumerate() {
        let r = drop_item(
            &mut ed,
            &format!("frame:{t}"),
            Point::new(300.0 + 200.0 * i as f64, 0.0),
        );
        ys.push(rect_of(&ed, r.new_elements[0]).y0);
    }
    assert!(ys[0] < ys[1] && ys[1] < ys[2], "{ys:?}");
    assert_eq!(
        ed.source(),
        "eventmodeling\n    tf 01 ui Screen\n    tf 02 cmd Command\n    tf 03 evt Event\n"
    );
}

#[test]
fn drops_land_where_the_indicator_says() {
    let mut ed = template_editor();
    let kind = ed.engine().kind().unwrap();
    let model = ed.engine().model().unwrap().clone();
    let (_, r2) = frame(&ed, "02");
    let (_, r3) = frame(&ed, "03");
    let at = Point::new((r2.center().x + r3.center().x) / 2.0, r2.center().y);
    let (p0, p1) = kind
        .slot_indicator(&*model, ed.engine().geometry(), None, at)
        .expect("a drop indicator");
    assert_eq!(p0.x, p1.x, "a vertical bar");
    assert!(
        p0.x > r2.center().x && p0.x < r3.center().x,
        "between 02 and 03: {p0:?}"
    );
    assert!(p0.y < r2.y0 && p1.y > r3.y1, "spans the frames");
    drop_item(&mut ed, "frame:evt", at);
    let (_, new) = frame(&ed, "10");
    assert!(
        new.x0 > r2.x0 && new.x0 < frame(&ed, "03").1.x0,
        "the frame is where the bar was"
    );
}

#[test]
fn a_full_timeline_refuses_the_drop_with_a_reason() {
    let mut text = String::from("eventmodeling\n");
    for n in 1..=999 {
        text.push_str(&format!("    tf {n:03} evt E{n}\n"));
    }
    let mut ed = Editor::new(&text);
    let reason = drop_item_refused(&mut ed, "frame:evt", Point::new(100.0, 0.0));
    assert!(reason.contains("999"), "{reason}");
}

#[test]
fn compound_gestures_keep_the_document_valid() {
    let mut ed = template_editor();
    let start = frames(&ed).len();
    let (a, ra) = frame(&ed, "02");
    let (b, _) = frame(&ed, "03");

    // Connecting to a new frame: a new line, then the arrow on the later of the two.
    let at = Point::new(ra.center().x + 40.0, ra.center().y);
    let r = ed
        .dispatch(CanvasAction::ConnectToNew {
            from: a,
            item: "frame:evt".into(),
            at,
        })
        .unwrap();
    assert!(r.refused.is_none() && !r.fell_back, "{:?}", r);
    assert_eq!(frames(&ed).len(), start + 1);
    assert!(
        ed.source().contains("tf 10 evt Event ->> 02\n"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors(), "{}", ed.source());

    // Inserting a frame in an explicit relation replaces it by two.
    let (n10, _) = frame(&ed, "10");
    let rel = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.ends == Some((a, n10)))
        .map(|e| e.id)
        .expect("the new relation");
    let r = ed
        .dispatch(CanvasAction::InsertInEdge {
            item: "frame:rmo".into(),
            edge: rel,
        })
        .unwrap();
    assert!(r.refused.is_none(), "{:?}", r);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_eq!(frames(&ed).len(), start + 2);

    // Duplicating a frame and a data block copies them under new numbers and names.
    let n = frames(&ed).len();
    ed.dispatch(CanvasAction::Duplicate {
        ids: vec![b],
        offset: Vec2::new(30.0, 0.0),
    })
    .unwrap();
    assert_eq!(frames(&ed).len(), n + 1);
    let data = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.kind.0 == "data")
        .map(|e| e.id)
        .expect("the template has a data block");
    ed.dispatch(CanvasAction::Duplicate {
        ids: vec![data],
        offset: Vec2::ZERO,
    })
    .unwrap();
    assert!(ed.source().contains("data AddItem012 {"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
    let saved = ed.save_text();
    assert_eq!(Editor::new(&saved).source(), ed.source());
}

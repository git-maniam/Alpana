//! The Timeline journey (spec §12.17) driven headlessly through [`Editor`]: start from the first
//! template, drop a period and an event where the pointer is (slot drops), arrange by dragging a
//! period into another section, an event to another period and a section to the front, edit a
//! label in place, delete, check the Code text, save and reopen. Timeline geometry is derived,
//! so reopening gives the same rectangles.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::DragAxis;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Vec2};
use structured::*;

fn template_editor() -> Editor {
    let boot = Editor::new("timeline\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the Timeline kind is registered");
    assert_eq!(kind.id().as_str(), "timeline");
    let template = kind.templates().first().expect("Timeline has a template");
    Editor::new(template.source)
}

fn by_label(ed: &Editor, label: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.label == label)
        .unwrap_or_else(|| panic!("no element {label}"))
        .id
}

fn parent_label(ed: &Editor, id: ElementId) -> Option<String> {
    let p = ed.engine().element(id)?.parent?;
    Some(ed.engine().element(p)?.label.clone())
}

/// Labels of the children of `parent` of the given kind, in order.
fn children(ed: &Editor, parent: &str, kind: &str) -> Vec<String> {
    let p = by_label(ed, parent);
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == kind && e.parent == Some(p))
        .map(|e| e.label.clone())
        .collect()
}

fn sections(ed: &Editor) -> Vec<String> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "section")
        .map(|e| e.label.clone())
        .collect()
}

fn sorted_lines(t: &str) -> Vec<String> {
    let mut v: Vec<String> = t.lines().map(|l| l.trim().to_owned()).collect();
    v.sort();
    v
}

#[test]
fn journey_timeline_template_drop_arrange_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let template_text = ed.source().to_owned();
    assert_eq!(sections(&ed), ["2000s", "2010s"]);
    assert_eq!(children(&ed, "2000s", "period"), ["2002", "2004", "2005"]);

    // Drop a period in the gap between 2004 and 2005: it joins 2000s between them.
    let (r04, r05) = (
        rect_of(&ed, by_label(&ed, "2004")),
        rect_of(&ed, by_label(&ed, "2005")),
    );
    let before = ed.source().to_owned();
    let r = drop_item(
        &mut ed,
        "period:new",
        Point::new((r04.x1 + r05.x0) / 2.0, r04.center().y),
    );
    let new_period = r.new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert_eq!(parent_label(&ed, new_period).as_deref(), Some("2000s"));
    assert_eq!(
        children(&ed, "2000s", "period"),
        ["2002", "2004", "New period", "2005"]
    );

    // Drop an event on its column: it goes onto the period's line.
    let col = rect_of(&ed, new_period);
    let before = ed.source().to_owned();
    let r = drop_item(
        &mut ed,
        "event:new",
        Point::new(col.center().x, col.y1 + 90.0),
    );
    let new_event = r.new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("New period : New event\n"),
        "{}",
        ed.source()
    );
    assert_eq!(parent_label(&ed, new_event).as_deref(), Some("New period"));

    // A second event above the first goes in front of it, as a line of its own or on the line.
    let ev = rect_of(&ed, new_event);
    let before = ed.source().to_owned();
    drop_item(&mut ed, "event:new", Point::new(ev.center().x, ev.y0 + 2.0));
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert_eq!(
        children(&ed, "New period", "event"),
        ["New event", "New event"]
    );
    for line in template_text.lines() {
        assert!(
            ed.source().lines().any(|l| l == line) || line.contains("2005"),
            "template line `{line}` is untouched:\n{}",
            ed.source()
        );
    }

    // "Arrange" replaces "connect": drag 2002 into section 2010s, after Snapchat's period.
    let p02 = by_label(&ed, "2002");
    assert_eq!(behaviour_of(&ed, p02).drag, DragAxis::Horizontal);
    assert!(behaviour_of(&ed, p02).resize.is_empty());
    assert_eq!(behaviour_of(&ed, new_event).drag, DragAxis::Free);
    let (r02, r11) = (rect_of(&ed, p02), rect_of(&ed, by_label(&ed, "2011")));
    let before = ed.source().to_owned();
    let r = drag_by(
        &mut ed,
        p02,
        Vec2::new(r11.x1 - 10.0 - r02.center().x, 300.0),
    );
    assert!(!r.fell_back, "a period move is a minimal edit");
    assert_eq!(
        children(&ed, "2010s", "period"),
        ["2010", "2011", "2002"],
        "{}",
        ed.source()
    );
    assert_eq!(
        sorted_lines(&before),
        sorted_lines(ed.source()),
        "only a line moved"
    );
    assert!(
        ed.source().ends_with("        2002 : LinkedIn\n"),
        "{}",
        ed.source()
    );

    // Drag the event "Instagram" under the period 2005: it joins that period.
    let ig = by_label(&ed, "Instagram");
    let (rig, r05) = (rect_of(&ed, ig), rect_of(&ed, by_label(&ed, "2005")));
    let before = ed.source().to_owned();
    let r = drag_by(
        &mut ed,
        ig,
        Vec2::new(r05.center().x - rig.center().x, 150.0),
    );
    assert!(!r.fell_back, "an event move is a minimal edit");
    assert_eq!(
        parent_label(&ed, ig).as_deref(),
        Some("2005"),
        "{}",
        ed.source()
    );
    assert!(
        lines_changed(&before, ed.source()).0 <= 2,
        "{}",
        ed.source()
    );

    // Drag the section 2010s to the front. Its vertical component is dropped by the axis.
    let (s10, s00) = (by_label(&ed, "2010s"), by_label(&ed, "2000s"));
    assert_eq!(behaviour_of(&ed, s10).drag, DragAxis::Horizontal);
    let rect_before = rect_of(&ed, s10);
    let dx = rect_of(&ed, s00).x0 - rect_before.center().x;
    drag_by(&mut ed, s10, Vec2::new(dx, 400.0));
    assert_eq!(sections(&ed), ["2010s", "2000s"]);
    assert_eq!(rect_of(&ed, s10).y0, rect_before.y0);
    assert!(rect_of(&ed, s10).x0 < rect_of(&ed, s00).x0);

    // Edit a label in place; text the lexer would misread is refused.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: new_period,
            text: "2004 <br> autumn".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source()
            .contains("        2004 <br> autumn : New event : New event\n"),
        "{}",
        ed.source()
    );

    // Delete a period with its events: its lines go.
    let before = ed.source().to_owned();
    ed.select(vec![new_period]);
    let r = ed.dispatch(CanvasAction::Delete(vec![new_period])).unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert!(!ed.source().contains("autumn"), "{}", ed.source());
    assert!(lines_changed(&before, ed.source()).1 == 0);
    assert!(!ed.has_errors(), "{}", ed.source());

    // One undo restores the text from before the delete, and redo removes it again.
    assert_one_undo_step(&mut ed, &before);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert!(!ed.source().contains("autumn"));

    // Save and reopen: same text, same rectangles, byte-identical second save.
    let src = ed.source().to_owned();
    let saved = ed.save_text();
    assert!(saved.starts_with(&src), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let rects = |e: &Editor| {
        let mut v: Vec<(String, kurbo::Rect)> = e
            .engine()
            .elements()
            .iter()
            .map(|el| (el.layout_key.clone(), e.engine().geometry().rects[&el.id]))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let (a, b) = (rects(&ed), rects(&reopened));
    assert_eq!(a.len(), b.len());
    for ((k1, r1), (k2, r2)) in a.iter().zip(&b) {
        assert_eq!(k1, k2);
        for (p, q) in [
            (r1.x0, r2.x0),
            (r1.y0, r2.y0),
            (r1.x1, r2.x1),
            (r1.y1, r2.y1),
        ] {
            assert!((p - q).abs() < 0.5, "{k1}: {r1:?} vs {r2:?}");
        }
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn an_event_needs_a_period() {
    let mut ed = Editor::new("timeline\n");
    let reason = drop_item_refused(&mut ed, "event:new", Point::new(10.0, 10.0));
    assert!(reason.contains("period"), "{reason}");
    // A period and a section can always be added.
    drop_item(&mut ed, "period:new", Point::new(10.0, 10.0));
    drop_item(&mut ed, "event:new", Point::new(50.0, 200.0));
    assert_eq!(ed.source(), "timeline\n    New period : New event\n");
    drop_item(&mut ed, "section:new", Point::new(900.0, 10.0));
    assert!(
        ed.source().ends_with("    section New section\n"),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors(), "{}", ed.source());
}

#[test]
fn moving_a_period_in_place_changes_nothing() {
    let mut ed = template_editor();
    let p = by_label(&ed, "2004");
    let before = ed.source().to_owned();
    let r = drag_by(&mut ed, p, Vec2::new(1.0, 0.0));
    assert!(!r.body_changed);
    assert_eq!(ed.source(), before);
}

#[test]
fn an_event_dropped_past_the_end_of_a_period_is_appended_as_a_line() {
    let mut ed = template_editor();
    let p = rect_of(&ed, by_label(&ed, "2004"));
    let google = rect_of(&ed, by_label(&ed, "Google"));
    let before = ed.source().to_owned();
    drop_item(
        &mut ed,
        "event:new",
        Point::new(p.center().x, google.y1 + 40.0),
    );
    assert_eq!(
        children(&ed, "2004", "event"),
        ["Facebook", "Google", "New event"]
    );
    assert_eq!(lines_changed(&before, ed.source()), (0, 1));
    assert!(
        ed.source()
            .contains("             : Google\n             : New event\n"),
        "{}",
        ed.source()
    );
}

#[test]
fn top_to_bottom_drops_use_the_vertical_axis() {
    let mut ed = Editor::new("timeline TD\n    section S\n        a : x\n        b : y\n");
    let (ra, rb) = (
        rect_of(&ed, by_label(&ed, "a")),
        rect_of(&ed, by_label(&ed, "b")),
    );
    let b = by_label(&ed, "b");
    assert_eq!(behaviour_of(&ed, b).drag, DragAxis::Vertical);
    drop_item(
        &mut ed,
        "period:new",
        Point::new(ra.center().x, (ra.y1 + rb.y0) / 2.0),
    );
    assert_eq!(
        children(&ed, "S", "period"),
        ["a", "New period", "b"],
        "{}",
        ed.source()
    );
    // Drag b above a.
    let top = rect_of(&ed, by_label(&ed, "a"));
    let rb = rect_of(&ed, b);
    drag_by(&mut ed, b, Vec2::new(0.0, top.y0 - rb.center().y));
    assert_eq!(
        children(&ed, "S", "period"),
        ["b", "a", "New period"],
        "{}",
        ed.source()
    );
}

#[test]
fn every_palette_item_adds_something_valid() {
    let boot = Editor::new("timeline\n");
    let kind = boot.engine().kind().unwrap();
    let ids: Vec<String> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.id.clone()))
        .collect();
    assert_eq!(ids, ["section:new", "period:new", "event:new"]);
    for id in &ids {
        let mut ed = Editor::new("timeline\n    section S\n        2002 : x\n");
        let r = ed
            .dispatch(CanvasAction::AddFromPalette {
                item: id.clone(),
                at: Point::new(5.0, 5.0),
                parent: None,
            })
            .unwrap();
        assert!(!r.new_elements.is_empty() && !r.fell_back, "{id}");
        assert!(!ed.has_errors(), "{id}: {}", ed.source());
    }
}

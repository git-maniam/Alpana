//! The Sequence journey (spec §2.3 applied to Sequence diagrams) driven headlessly against the
//! real Sequence kind through [`Editor`]: start from the first template, drop into slots, connect,
//! edit in place, delete, save and reopen. Sequence is a derived-geometry kind: positions follow
//! the text, so a drop or a drag changes the text and the layout follows.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};
use structured::{
    assert_one_undo_step, behaviour_of, connect_at, drag_by, drag_by_refused, drop_item,
    lines_changed, rect_of,
};

fn template_editor(index: usize) -> Editor {
    let boot = Editor::new("sequenceDiagram\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the Sequence kind is registered");
    assert_eq!(kind.id().as_str(), "sequence");
    let template = kind.templates().get(index).expect("a template");
    Editor::new(template.source)
}

/// Elements of `kind` as (id, Mermaid id or layout key, label).
fn of_kind(ed: &Editor, kind: &str) -> Vec<(ElementId, String, String)> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == kind)
        .map(|e| {
            (
                e.id,
                e.mermaid_id.clone().unwrap_or_else(|| e.layout_key.clone()),
                e.label.clone(),
            )
        })
        .collect()
}

fn participant(ed: &Editor, id: &str) -> ElementId {
    of_kind(ed, "participant")
        .into_iter()
        .find(|(_, n, _)| n == id)
        .unwrap_or_else(|| panic!("no participant {id}"))
        .0
}

fn message(ed: &Editor, label: &str) -> ElementId {
    of_kind(ed, "message")
        .into_iter()
        .find(|(_, _, l)| l == label)
        .unwrap_or_else(|| panic!("no message {label}"))
        .0
}

fn mid_y(ed: &Editor, id: ElementId) -> f64 {
    let r = rect_of(ed, id);
    (r.y0 + r.y1) / 2.0
}

fn centre_x(ed: &Editor, id: ElementId) -> f64 {
    let r = rect_of(ed, id);
    (r.x0 + r.x1) / 2.0
}

fn assert_close(a: Rect, b: Rect, what: &str) {
    for (p, q) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
        assert!((p - q).abs() < 0.5, "{what}: {a:?} vs {b:?}");
    }
}

#[test]
fn journey_sequence_template_slots_connect_edit_delete_save_reopen() {
    let mut ed = template_editor(0);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let template_text = ed.source().to_owned();
    let (parts, msgs) = (
        of_kind(&ed, "participant").len(),
        of_kind(&ed, "message").len(),
    );
    assert!(
        parts >= 4 && msgs >= 5,
        "the template has participants and messages"
    );

    // A participant dropped between Web and API lands in that slot: one new declaration line,
    // and its column sits between theirs.
    let web = participant(&ed, "Web");
    let api = participant(&ed, "API");
    let between = (centre_x(&ed, web) + centre_x(&ed, api)) / 2.0;
    let top = rect_of(&ed, web).y0;
    let r = drop_item(&mut ed, "part:participant", Point::new(between, top + 10.0));
    assert_eq!(r.new_elements.len(), 1);
    let new_part = r.new_elements[0];
    let after_drop = ed.source().to_owned();
    assert_eq!(
        lines_changed(&template_text, &after_drop),
        (0, 1),
        "{after_drop}"
    );
    let nx = centre_x(&ed, new_part);
    assert!(
        centre_x(&ed, web) < nx && nx < centre_x(&ed, api),
        "the new column sits between Web and API"
    );
    assert!(!ed.has_errors(), "{after_drop}");

    // A second drop, a note over a participant, lands between two messages.
    let m1 = message(&ed, "Place order");
    let m2 = message(&ed, "POST /orders");
    let gap_y = (mid_y(&ed, m1) + mid_y(&ed, m2)) / 2.0;
    let before_note = ed.source().to_owned();
    let at = Point::new(centre_x(&ed, web), gap_y);
    let r = drop_item(&mut ed, "note:over", at);
    assert_eq!(r.new_elements.len(), 1);
    let src = ed.source().to_owned();
    let note_line = src
        .lines()
        .position(|l| l.trim_start().starts_with("Note over Web"))
        .expect("a note over Web");
    let order_line = src.lines().position(|l| l.contains("Place order")).unwrap();
    let post_line = src
        .lines()
        .position(|l| l.contains("POST /orders"))
        .unwrap();
    assert!(order_line < note_line && note_line < post_line, "{src}");
    assert_eq!(lines_changed(&before_note, &src), (0, 1), "{src}");

    // Draw a message between the new participant and Bank, released below the last message:
    // one new line at the end of the messages.
    let bank = participant(&ed, "Bank");
    let last = message(&ed, "Order confirmed");
    let before = ed.source().to_owned();
    let at = Point::new(nx, mid_y(&ed, last) + 5.0);
    let r = connect_at(&mut ed, new_part, bank, at);
    assert_eq!(r.new_elements.len(), 1, "one message");
    let new_msg = r.new_elements[0];
    let src = ed.source().to_owned();
    assert_eq!(lines_changed(&before, &src), (0, 1), "{src}");
    assert!(src.contains("->>Bank:") || src.contains("->>Bank"), "{src}");
    let ny = mid_y(&ed, new_msg);
    assert!(ny > mid_y(&ed, last), "the message is below the last one");

    // Edit the message text in place.
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: new_msg,
            text: "ping".into(),
        })
        .expect("label edit");
    assert!(!r.fell_back, "a label edit is a minimal edit");
    assert!(ed.source().contains(": ping"), "{}", ed.source());
    assert_eq!(lines_changed(&before, ed.source()), (1, 1));

    // Drag the message up by one row: it moves in the text and the layout follows.
    let m_post = message(&ed, "POST /orders");
    let up = mid_y(&ed, m_post) - mid_y(&ed, new_msg) - 2.0;
    let before = ed.source().to_owned();
    let r = drag_by(&mut ed, new_msg, Vec2::new(0.0, up));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_ne!(ed.source(), before);
    assert!(
        mid_y(&ed, new_msg) < mid_y(&ed, m_post) + 1.0,
        "it moved above POST"
    );
    assert_one_undo_step(&mut ed, &before);

    // Delete the new participant: its message goes with it, nothing else changes.
    let before_delete = ed.source().to_owned();
    ed.select(vec![new_part]);
    let r = ed.dispatch(CanvasAction::Delete(vec![new_part])).unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert!(ed.selection().is_empty());
    assert_eq!(of_kind(&ed, "participant").len(), parts);
    assert!(!ed.source().contains("ping"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before_delete);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(of_kind(&ed, "participant").len(), parts);

    // Save, reopen: same text, same rectangles, and a second save is byte identical.
    let src = ed.source().to_owned();
    let saved = ed.save_text();
    // Positions are derived from the text, so there is nothing but the camera to store.
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let keyed = |e: &Editor| {
        let mut v: Vec<_> = e
            .engine()
            .elements()
            .iter()
            .map(|x| (x.layout_key.clone(), e.engine().geometry().rects[&x.id]))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let (a, b) = (keyed(&ed), keyed(&reopened));
    assert_eq!(a.len(), b.len());
    for ((k1, r1), (k2, r2)) in a.iter().zip(&b) {
        assert_eq!(k1, k2);
        assert_close(*r1, *r2, k1);
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn fragments_wrap_the_slot_and_can_be_resized_and_dragged() {
    let mut ed = template_editor(1);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let before = ed.source().to_owned();
    let find = message(&ed, "Find user");
    let user = message(&ed, "POST /login");
    // Drop a loop between the first two messages.
    let y = (mid_y(&ed, find) + mid_y(&ed, user)) / 2.0;
    let u = participant(&ed, "U");
    let at = Point::new(centre_x(&ed, u) + 10.0, y);
    let r = drop_item(&mut ed, "frag:loop", at);
    assert_eq!(r.new_elements.len(), 1);
    let src = ed.source().to_owned();
    assert!(src.contains("loop ") && src.contains("end"), "{src}");
    assert!(!ed.has_errors(), "{src}");
    assert_eq!(
        lines_changed(&before, &src).0,
        0,
        "an empty fragment adds only lines:\n{src}"
    );
    let frag = r.new_elements[0];

    // Fragments drag vertically only and resize from the bottom edge.
    let b = behaviour_of(&ed, frag);
    assert!(!b.drag.allows_x() && b.drag.allows_y(), "{b:?}");
    assert!(b.resize.contains(alp_core::layout::ResizeEdges::S), "{b:?}");
    assert!(
        !b.resize.contains(alp_core::layout::ResizeEdges::E),
        "{b:?}"
    );

    // Pulling the bottom edge over "Find user" wraps that message in the loop.
    let before_resize = ed.source().to_owned();
    let find = message(&ed, "Find user");
    let mut rect = rect_of(&ed, frag);
    rect.y1 = mid_y(&ed, find) + 6.0;
    let r = structured::set_rect(&mut ed, frag, rect);
    assert!(r.refused.is_none(), "{:?}", r.refused);
    let src = ed.source().to_owned();
    let lp = src
        .lines()
        .position(|l| l.trim_start().starts_with("loop "))
        .unwrap();
    let fu = src.lines().position(|l| l.contains("Find user")).unwrap();
    let en = src
        .lines()
        .skip(lp)
        .position(|l| l.trim() == "end")
        .unwrap()
        + lp;
    assert!(lp < fu && fu < en, "{src}");
    assert!(!ed.has_errors(), "{src}");
    assert_one_undo_step(&mut ed, &before_resize);

    // A branch outside its owner is refused with a reason.
    let at = Point::new(centre_x(&ed, u), mid_y(&ed, find));
    let reason = structured::drop_item_refused(&mut ed, "frag:else", at);
    assert!(reason.contains("fragment"), "{reason}");
}

#[test]
fn participants_drag_horizontally_and_reorder() {
    let mut ed = template_editor(0);
    let web = participant(&ed, "Web");
    let bank = participant(&ed, "Bank");
    let b = behaviour_of(&ed, web);
    assert!(b.drag.allows_x() && !b.drag.allows_y(), "{b:?}");

    let before = ed.source().to_owned();
    let dx = centre_x(&ed, bank) - centre_x(&ed, web) + 20.0;
    let r = drag_by(&mut ed, web, Vec2::new(dx, 80.0));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert!(
        centre_x(&ed, web) > centre_x(&ed, bank),
        "Web now sits right of Bank"
    );
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before);
}

#[test]
fn a_drag_the_text_cannot_express_is_refused() {
    // Moving the message that creates a participant past the one that destroys it would break
    // the pair: the move is refused with a reason and the text is untouched.
    let mut ed = Editor::new(
        "sequenceDiagram\n    participant A\n    create participant B\n    A->>B: hello\n    destroy B\n    B-->>A: bye\n    A->>A: after\n",
    );
    assert!(!ed.has_errors(), "{}", ed.source());
    let hello = message(&ed, "hello");
    let after = message(&ed, "after");
    let dy = mid_y(&ed, after) - mid_y(&ed, hello) + 10.0;
    let reason = drag_by_refused(&mut ed, hello, Vec2::new(0.0, dy));
    assert!(!reason.is_empty());

    // Dragging a message a few rows keeps the text valid and is one undo step.
    let mut ed = template_editor(0);
    let m = message(&ed, "Place order");
    let target = message(&ed, "Authorise payment");
    let before = ed.source().to_owned();
    let dy = mid_y(&ed, target) - mid_y(&ed, m) + 4.0;
    let r = drag_by(&mut ed, m, Vec2::new(0.0, dy));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_ne!(ed.source(), before);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before);
}

/// Drop a palette item as a minimal edit. A statement (`stmt:*`) adds no element of its own.
fn drop_any(ed: &mut Editor, item: &str) {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(400.0, 200.0),
            parent: None,
        })
        .unwrap_or_else(|e| panic!("drop {item}: {e}"));
    assert!(r.refused.is_none(), "{item} refused: {:?}", r.refused);
    assert!(!r.fell_back, "{item} is a minimal edit, not a regeneration");
    assert!(
        item.starts_with("stmt:") && !matches!(item, "stmt:create" | "stmt:destroy")
            || !r.new_elements.is_empty(),
        "{item} adds an element"
    );
}

#[test]
fn every_palette_item_has_an_icon_and_adds_something_valid() {
    let boot = Editor::new("sequenceDiagram\n");
    let kind = boot.engine().kind().unwrap();
    let items: Vec<_> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.clone())
        .collect();
    assert!(items.iter().any(|i| i.id == "part:actor") && items.iter().any(|i| i.id == "frag:alt"));
    for item in &items {
        assert!(
            kind.icon_scene(&item.icon_shape)
                .is_some_and(|s| !s.is_empty()),
            "{}: icon",
            item.id
        );
    }
    for item in items.iter().filter(|i| {
        !i.id.starts_with("msg:")
            && !matches!(
                i.id.as_str(),
                "frag:else" | "frag:and" | "frag:option" | "stmt:autonumber" | "stmt:title"
            )
    }) {
        let mut ed = template_editor(1);
        drop_any(&mut ed, &item.id);
        assert!(!ed.has_errors(), "{}: {}", item.id, ed.source());
    }
}

#[test]
fn autonumber_and_title_are_added_once_to_a_diagram_without_them() {
    for id in ["stmt:autonumber", "stmt:title"] {
        let mut ed =
            Editor::new("sequenceDiagram\n    participant A\n    participant B\n    A->>B: hi\n");
        drop_any(&mut ed, id);
        assert!(!ed.has_errors(), "{id}: {}", ed.source());
        let word = id.trim_start_matches("stmt:");
        assert!(
            ed.source()
                .lines()
                .any(|l| l.trim_start().starts_with(word)),
            "{id}: {}",
            ed.source()
        );
    }
}

#[test]
fn branch_items_land_inside_their_fragment() {
    let mut ed = template_editor(1);
    // The template has an alt with an else; a second else dropped inside the alt is valid.
    let m = message(&ed, "200 token");
    let u = participant(&ed, "U");
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "frag:else".into(),
            at: Point::new(centre_x(&ed, u) + 5.0, mid_y(&ed, m) + 2.0),
            parent: None,
        })
        .expect("dispatch");
    assert!(!ed.has_errors(), "{}", ed.source());
    assert!(r.refused.is_none(), "{:?}", r.refused);
    if r.refused.is_none() {
        assert_eq!(ed.source().matches("else ").count(), 2, "{}", ed.source());
    }
}

#[test]
fn surround_with_wraps_the_selected_messages_in_a_loop() {
    let mut ed = template_editor(1);
    let m = message(&ed, "200 token");
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::SurroundWith(vec![m]))
        .expect("surround");
    assert!(r.refused.is_none() && !r.fell_back);
    assert!(!ed.has_errors(), "{}", ed.source());
    let after = ed.source().to_owned();
    assert_eq!(after.lines().count(), before.lines().count() + 2, "{after}");
    assert!(after.contains("loop"), "{after}");
}

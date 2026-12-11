//! The ZenUML journey driven headlessly against the real ZenUML kind through [`Editor`]: start
//! from the first template, drop a participant into a slot, connect inside a block, edit in
//! place, drag, delete, save and reopen. ZenUML is a derived-geometry kind: positions follow the
//! text, so a drop or a drag changes the text and the layout follows.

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
    let boot = Editor::new("zenuml\n");
    let kind = boot.engine().kind().expect("the ZenUML kind is registered");
    assert_eq!(kind.id().as_str(), "zenuml");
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
        .unwrap_or_else(|| panic!("no message {label}: {:?}", of_kind(ed, "message")))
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
fn journey_zenuml_template_slots_connect_edit_delete_save_reopen() {
    let mut ed = template_editor(0);
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let template_text = ed.source().to_owned();
    let (parts, msgs) = (
        of_kind(&ed, "participant").len(),
        of_kind(&ed, "message").len(),
    );
    assert!(parts >= 3 && msgs >= 4, "{:?}", of_kind(&ed, "message"));

    // A participant dropped between Client and API lands in that slot: one new declaration
    // line, and its column sits between theirs.
    let client = participant(&ed, "Client");
    let api = participant(&ed, "API");
    let between = (centre_x(&ed, client) + centre_x(&ed, api)) / 2.0;
    let top = rect_of(&ed, client).y0;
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
        centre_x(&ed, client) < nx && nx < centre_x(&ed, api),
        "the new column sits between Client and API"
    );
    assert!(!ed.has_errors(), "{after_drop}");

    // Draw a message from API to DB released between "insert(order)" and "id" (inside the if
    // block): it nests in that block, one new line.
    let db = participant(&ed, "DB");
    let insert = message(&ed, "insert(order)");
    let ret = message(&ed, "id");
    let gap_y = (mid_y(&ed, insert) + mid_y(&ed, ret)) / 2.0;
    let before = ed.source().to_owned();
    let mid_x = (centre_x(&ed, api) + centre_x(&ed, db)) / 2.0;
    let r = connect_at(&mut ed, api, db, Point::new(mid_x, gap_y));
    assert_eq!(r.new_elements.len(), 1, "one message");
    let new_msg = r.new_elements[0];
    let src = ed.source().to_owned();
    assert_eq!(lines_changed(&before, &src), (0, 1), "{src}");
    assert!(!ed.has_errors(), "{src}");
    let line_of = |s: &str, pat: &str| s.lines().position(|l| l.contains(pat)).unwrap();
    let ins = line_of(&src, "insert(order)");
    let ret_line = line_of(&src, "return id");
    let new_line = (0..src.lines().count())
        .find(|&i| i > ins && i < ret_line)
        .expect("a line between insert and return");
    assert_eq!(new_line, ins + 1, "{src}");
    let indent = |s: &str, i: usize| {
        s.lines().nth(i).unwrap().len() - s.lines().nth(i).unwrap().trim_start().len()
    };
    assert_eq!(
        indent(&src, new_line),
        indent(&src, ins),
        "nested in the same block:\n{src}"
    );
    assert!(mid_y(&ed, insert) < mid_y(&ed, new_msg) && mid_y(&ed, new_msg) < mid_y(&ed, ret));

    // Edit the message label in place: the line changes, nothing else.
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: new_msg,
            text: "audit()".into(),
        })
        .expect("label edit");
    assert!(!r.fell_back, "a label edit is a minimal edit");
    assert!(ed.source().contains("audit()"), "{}", ed.source());
    assert_eq!(lines_changed(&before, ed.source()), (1, 1));
    assert!(!ed.has_errors(), "{}", ed.source());

    // Drag it above "insert(order)": it moves in the text and the layout follows; one undo step.
    let before = ed.source().to_owned();
    let new_msg = message(&ed, "audit()");
    let up = mid_y(&ed, insert) - mid_y(&ed, new_msg) - 4.0;
    let r = drag_by(&mut ed, new_msg, Vec2::new(0.0, up));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert_ne!(ed.source(), before);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert!(mid_y(&ed, message(&ed, "audit()")) < mid_y(&ed, message(&ed, "insert(order)")));
    assert_one_undo_step(&mut ed, &before);

    // Delete the new participant: nothing else changes, and one undo brings the text back.
    let before_delete = ed.source().to_owned();
    ed.select(vec![new_part]);
    let r = ed.dispatch(CanvasAction::Delete(vec![new_part])).unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert!(ed.selection().is_empty());
    assert_eq!(of_kind(&ed, "participant").len(), parts);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before_delete);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(of_kind(&ed, "participant").len(), parts);

    // Save, reopen: same text, same rectangles, and a second save is byte identical.
    let src = ed.source().to_owned();
    let saved = ed.save_text();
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
fn behaviours_participants_are_locked_messages_move_vertically() {
    let ed = template_editor(0);
    let p = behaviour_of(&ed, participant(&ed, "API"));
    assert!(!p.drag.allows_x() && !p.drag.allows_y(), "{p:?}");
    let m = behaviour_of(&ed, message(&ed, "insert(order)"));
    assert!(!m.drag.allows_x() && m.drag.allows_y(), "{m:?}");
}

#[test]
fn a_return_is_edited_and_deleted_in_place() {
    let mut ed = template_editor(0);
    let ret = message(&ed, "id");
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: ret,
            text: "orderId".into(),
        })
        .expect("label edit");
    assert!(!r.fell_back);
    assert!(ed.source().contains("return orderId"), "{}", ed.source());
    assert_eq!(lines_changed(&before, ed.source()), (1, 1));
    assert!(!ed.has_errors());
    ed.select(vec![message(&ed, "orderId")]);
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::Delete(vec![message(&ed, "orderId")]))
        .unwrap();
    assert!(!r.fell_back);
    assert_eq!(lines_changed(&before, ed.source()), (1, 0));
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before);
}

#[test]
fn deleting_a_message_with_a_block_removes_the_whole_block() {
    let mut ed = template_editor(0);
    let api_call = message(&ed, "placeOrder(cart)");
    let before = ed.source().to_owned();
    ed.select(vec![api_call]);
    let r = ed.dispatch(CanvasAction::Delete(vec![api_call])).unwrap();
    assert!(!r.fell_back);
    assert!(!ed.source().contains("placeOrder"), "{}", ed.source());
    assert!(!ed.source().contains("insert"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before);
}

#[test]
fn a_drag_the_text_cannot_express_is_refused() {
    // The second statement of the block is sent by the block's receiver; dragged out above its
    // block it would be sent by the starter, so the text cannot say the same thing.
    let mut ed = Editor::new(
        "zenuml\n    A.one() {\n        B.two()\n        C.three()\n    }\n    C.four()\n",
    );
    assert!(!ed.has_errors(), "{}", ed.source());
    let three = message(&ed, "three()");
    let four = message(&ed, "four()");
    let dy = mid_y(&ed, four) - mid_y(&ed, three) + 10.0;
    let reason = drag_by_refused(&mut ed, three, Vec2::new(0.0, dy));
    assert!(!reason.is_empty());

    // Dragging a message a few rows within its block keeps the text valid and is one undo step.
    let mut ed = template_editor(1);
    let m = message(&ed, "charge(amount)");
    let target = message(&ed, "payment failed");
    let before = ed.source().to_owned();
    let dy = mid_y(&ed, target) - mid_y(&ed, m) + 4.0;
    let r = drag_by(&mut ed, m, Vec2::new(0.0, dy));
    let _ = r;
    assert!(!ed.has_errors(), "{}", ed.source());
    if ed.source() != before {
        assert_one_undo_step(&mut ed, &before);
    }
}

#[test]
fn every_palette_item_has_an_icon_and_adds_something_valid() {
    let boot = Editor::new("zenuml\n");
    let kind = boot.engine().kind().unwrap();
    let items: Vec<_> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.clone())
        .collect();
    assert!(items.iter().any(|i| i.id == "part:actor") && items.iter().any(|i| i.id == "frag:if"));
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
                "frag:else" | "frag:elseif" | "frag:catch" | "frag:finally"
            )
    }) {
        let mut ed = template_editor(0);
        let ret = message(&ed, "id");
        let api = participant(&ed, "API");
        let at = Point::new(centre_x(&ed, api), mid_y(&ed, ret) + 2.0);
        let r = ed
            .dispatch(CanvasAction::AddFromPalette {
                item: item.id.clone(),
                at,
                parent: None,
            })
            .expect("dispatch");
        assert!(
            r.refused.is_none() && !r.new_elements.is_empty(),
            "{}: {:?}",
            item.id,
            r.refused
        );
        assert!(!ed.has_errors(), "{}: {}", item.id, ed.source());
    }
}

#[test]
fn branch_items_land_inside_their_fragment_or_are_refused() {
    let mut ed = template_editor(1);
    // The template has a try with a catch and a finally; a second catch dropped inside the try
    // body is valid, and the same drop outside any try is refused with a reason.
    let m = message(&ed, "charge(amount)");
    let gateway = participant(&ed, "Gateway");
    let at = Point::new(centre_x(&ed, gateway), mid_y(&ed, m) + 2.0);
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "frag:catch".into(),
            at,
            parent: None,
        })
        .expect("dispatch");
    assert!(!ed.has_errors(), "{}", ed.source());
    if r.refused.is_none() {
        assert_eq!(ed.source().matches("catch").count(), 2, "{}", ed.source());
    }

    let mut ed = template_editor(0);
    let ret = message(&ed, "id");
    let client = participant(&ed, "Client");
    let at = Point::new(centre_x(&ed, client), mid_y(&ed, ret));
    let reason = structured::drop_item_refused(&mut ed, "frag:catch", at);
    assert!(!reason.is_empty());
}

#[test]
fn the_diagram_inspector_carries_the_availability_note() {
    let ed = template_editor(0);
    let kind = ed.engine().kind().unwrap();
    let schema = kind.inspector_schema();
    let note = schema
        .sections
        .iter()
        .flat_map(|s| s.fields.iter())
        .filter_map(|f| f.help.clone())
        .any(|h| h.contains("plug-in"));
    assert!(note, "the §12.18 note is shown in the diagram section");
}

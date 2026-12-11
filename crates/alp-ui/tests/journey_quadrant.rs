//! The Quadrant Chart journey driven headlessly through [`Editor`]:
//! start from the Starter 2×2 Grid template, drop a Dot and a Large Dot from the Palette,
//! move and resize a Dot, edit a label in-place, delete a Dot, save and reopen.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::{DragAxis, ResizeEdges};
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};
use structured::*;

fn editor_on(template: usize) -> Editor {
    let boot = Editor::new("quadrantChart\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the Quadrant Chart kind is registered");
    assert_eq!(kind.id().as_str(), "quadrant");
    Editor::new(kind.templates()[template].source)
}

fn points(ed: &Editor) -> Vec<(ElementId, String, Rect)> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "point")
        .map(|e| (e.id, e.label.clone(), ed.engine().geometry().rects[&e.id]))
        .collect()
}

#[test]
fn journey_quadrant_template_drop_move_resize_edit_delete_save_reopen() {
    let mut ed = editor_on(0);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_eq!(points(&ed).len(), 2);

    // Drop a plain Dot and a Large Dot into the grid.
    let r1 = drop_item(&mut ed, "point", Point::new(260.0, 220.0));
    let p1 = r1.new_elements[0];
    assert_eq!(points(&ed).len(), 3);

    let r2 = drop_item(&mut ed, "point:large", Point::new(340.0, 280.0));
    let p2 = r2.new_elements[0];
    assert_eq!(points(&ed).len(), 4);
    assert!(ed.source().contains("radius: 12"), "{}", ed.source());

    // Behaviour: points are freely draggable and resizable on all edges.
    let beh = behaviour_of(&ed, p1);
    assert_eq!(beh.drag, DragAxis::Free);
    assert_eq!(beh.resize, ResizeEdges::ALL);

    // Move p1 and resize p2.
    let before_move = ed.source().to_owned();
    drag_by(&mut ed, p1, Vec2::new(30.0, -30.0));
    assert_ne!(ed.source(), before_move);

    let old_rect = rect_of(&ed, p2);
    let bigger = Rect::from_center_size(old_rect.center(), old_rect.size() * 1.5);
    set_rect(&mut ed, p2, bigger);
    assert_ne!(rect_of(&ed, p2), old_rect);

    // Rename p1 in place.
    ed.dispatch(CanvasAction::EditLabel {
        id: p1,
        text: "Focus Feature".to_owned(),
    })
    .expect("rename");
    assert!(ed.source().contains("Focus Feature:"), "{}", ed.source());

    // Delete p2.
    ed.dispatch(CanvasAction::Delete(vec![p2])).expect("delete");
    assert_eq!(points(&ed).len(), 3);

    // Delete both X-axis labels, then re-add X-Axis from Palette.
    let x_ids: Vec<ElementId> = ed
        .engine()
        .elements()
        .iter()
        .filter(|e| {
            e.mermaid_id
                .as_deref()
                .is_some_and(|m| m.starts_with("x-axis-"))
        })
        .map(|e| e.id)
        .collect();
    assert_eq!(x_ids.len(), 2);
    ed.dispatch(CanvasAction::Delete(x_ids))
        .expect("delete x-axis");
    assert!(!ed.source().contains("x-axis"), "{}", ed.source());

    drop_item(&mut ed, "x_axis", Point::new(260.0, 260.0));
    assert!(
        ed.source().contains("x-axis Low --> High"),
        "{}",
        ed.source()
    );

    // Save and reopen preserves geometry.
    let saved = ed.save_text();
    let reopened = Editor::new(&saved);
    assert!(!reopened.has_errors(), "{saved}");
    assert_eq!(points(&reopened).len(), 3);
}

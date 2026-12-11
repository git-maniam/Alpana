//! Helpers for the journeys of structured kinds (M5): drops and drags that land in a slot.
//!
//! Include from a test crate with `#[path = "support/structured.rs"] mod structured;`.
//! Everything goes through [`Editor::dispatch`], the same path the canvas takes, so a kind's
//! `slot_command`, `placement_command` and `element_behaviour` are exercised the way a user
//! reaches them. A refusal is a successful no-op carrying a reason ([`ChangeReport::refused`]).

#![allow(dead_code)]

use alp_canvas::{CanvasAction, CanvasElement, CanvasSource};
use alp_core::layout::ElementBehaviour;
use alp_core::ElementId;
use alp_render::text::ApproxMeasurer;
use alp_sync::ChangeReport;
use alp_ui::editor::{Editor, SourceCache};
use kurbo::{Point, Rect, Vec2};

/// The rectangle of `id` in the current geometry (a node, or the row of a draggable edge).
pub fn rect_of(ed: &Editor, id: ElementId) -> Rect {
    *ed.engine()
        .geometry()
        .rects
        .get(&id)
        .unwrap_or_else(|| panic!("no rectangle for {id:?}"))
}

/// How the canvas lets the user drag and resize `id`, as the canvas sees it.
pub fn behaviour_of(ed: &Editor, id: ElementId) -> ElementBehaviour {
    canvas_elements(ed)
        .into_iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id:?} is not on the canvas"))
        .behaviour
}

/// The canvas's view of the document.
pub fn canvas_elements(ed: &Editor) -> Vec<CanvasElement> {
    let mut cache = SourceCache::new();
    let m = ApproxMeasurer;
    cache.source(ed.engine(), &m).elements().to_vec()
}

/// Drop a palette item with its centre at `at`. Asserts that it was applied as a minimal edit
/// and adds an element; returns the report.
pub fn drop_item(ed: &mut Editor, item: &str, at: Point) -> ChangeReport {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at,
            parent: None,
        })
        .unwrap_or_else(|e| panic!("drop {item} at {at:?}: {e}"));
    assert!(r.refused.is_none(), "{item} refused: {:?}", r.refused);
    assert!(!r.new_elements.is_empty(), "{item} adds an element");
    assert!(!r.fell_back, "{item} is a minimal edit, not a regeneration");
    r
}

/// Drop a palette item where the kind refuses it. Asserts nothing changed and returns the
/// reason the editor shows.
pub fn drop_item_refused(ed: &mut Editor, item: &str, at: Point) -> String {
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at,
            parent: None,
        })
        .unwrap_or_else(|e| panic!("drop {item} at {at:?}: {e}"));
    assert_eq!(ed.source(), before, "a refused drop changes nothing");
    assert!(r.new_elements.is_empty());
    let reason = r.refused.expect("a reason");
    assert_eq!(ed.last_error.as_deref(), Some(reason.as_str()));
    reason
}

/// Connect `from` to `to` with the connector released at `at`.
pub fn connect_at(ed: &mut Editor, from: ElementId, to: ElementId, at: Point) -> ChangeReport {
    let r = ed
        .dispatch(CanvasAction::Connect { from, to, at })
        .unwrap_or_else(|e| panic!("connect {from:?} to {to:?} at {at:?}: {e}"));
    assert!(r.refused.is_none(), "connect refused: {:?}", r.refused);
    assert!(!r.fell_back, "connect is a minimal edit");
    r
}

/// Drag `id` by `delta`, as the canvas would on release, honouring its drag axis: the component
/// the element's behaviour does not allow is dropped first.
pub fn drag_by(ed: &mut Editor, id: ElementId, delta: Vec2) -> ChangeReport {
    let axis = behaviour_of(ed, id).drag;
    let d = Vec2::new(
        if axis.allows_x() { delta.x } else { 0.0 },
        if axis.allows_y() { delta.y } else { 0.0 },
    );
    set_rect(ed, id, rect_of(ed, id) + d)
}

/// Resize `id` to `rect` (the canvas emits the same `SetRects`).
pub fn set_rect(ed: &mut Editor, id: ElementId, rect: Rect) -> ChangeReport {
    ed.dispatch(CanvasAction::SetRects(vec![(id, rect)]))
        .unwrap_or_else(|e| panic!("move {id:?}: {e}"))
}

/// Drag `id` by `delta` where the kind refuses the result. Asserts the text is unchanged and the
/// shape is back where it was; returns the reason.
pub fn drag_by_refused(ed: &mut Editor, id: ElementId, delta: Vec2) -> String {
    let (text, rect) = (ed.source().to_owned(), rect_of(ed, id));
    let r = drag_by(ed, id, delta);
    assert_eq!(ed.source(), text, "a refused drag changes nothing");
    assert_eq!(rect_of(ed, id), rect, "the shape snaps back");
    let reason = r.refused.expect("a reason");
    assert_eq!(ed.last_error.as_deref(), Some(reason.as_str()));
    reason
}

/// How many lines differ between two texts: lines removed and lines added once the common
/// leading and trailing lines are set aside.
pub fn lines_changed(before: &str, after: &str) -> (usize, usize) {
    let (b, a): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    let head = b.iter().zip(&a).take_while(|(x, y)| x == y).count();
    let tail = b[head..]
        .iter()
        .rev()
        .zip(a[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    (b.len() - head - tail, a.len() - head - tail)
}

/// Asserts that a single undo restores the text `before` exactly.
pub fn assert_one_undo_step(ed: &mut Editor, before: &str) {
    ed.dispatch(CanvasAction::Undo).expect("undo");
    assert_eq!(ed.source(), before, "one undo restores the text");
}

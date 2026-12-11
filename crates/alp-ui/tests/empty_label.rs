//! Clearing a label in the editor (inspector field and in-place canvas edit) gives an empty label,
//! not the id. The inspector sends `PropValue::None` for an emptied text field.

use alp_canvas::CanvasAction;
use alp_core::{ElementId, PropValue};
use alp_ui::editor::Editor;
use alp_ui::inspector::InspectorEdit;

const SRC: &str = "flowchart TD\n    A[Start] --> B[End]\n    B -->|Yes| C\n";

fn id_of(ed: &Editor, name: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|r| r.mermaid_id.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name}"))
        .id
}

fn label(ed: &Editor, id: ElementId) -> Option<PropValue> {
    ed.engine().model().and_then(|m| m.property(id, "label"))
}

#[test]
fn an_emptied_inspector_field_leaves_the_label_empty() {
    let mut ed = Editor::new(SRC);
    let a = id_of(&ed, "A");
    ed.apply_inspector_edit(InspectorEdit::Element {
        ids: vec![a],
        key: "label".into(),
        value: PropValue::None,
    })
    .unwrap();
    assert_eq!(ed.source(), SRC.replace("A[Start]", "A[\" \"]"));
    // What the field shows after the commit is empty, not the id.
    assert_eq!(label(&ed, a), Some(PropValue::Str(String::new())));
    // Typing again replaces only the blank label.
    ed.apply_inspector_edit(InspectorEdit::Element {
        ids: vec![a],
        key: "label".into(),
        value: PropValue::Str("Go".into()),
    })
    .unwrap();
    assert_eq!(ed.source(), SRC.replace("A[Start]", "A[Go]"));
}

#[test]
fn an_emptied_in_place_edit_leaves_the_label_empty_and_undoes() {
    let mut ed = Editor::new(SRC);
    let b = id_of(&ed, "B");
    ed.dispatch(CanvasAction::EditLabel {
        id: b,
        text: String::new(),
    })
    .unwrap();
    assert_eq!(ed.source(), SRC.replace("B[End]", "B[\" \"]"));
    assert_eq!(label(&ed, b), Some(PropValue::Str(String::new())));
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(ed.source(), SRC);
    assert_eq!(label(&ed, b), Some(PropValue::Str("End".into())));
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(label(&ed, b), Some(PropValue::Str(String::new())));
}

#[test]
fn clearing_an_edge_label_removes_it_without_leaving_pipes() {
    let mut ed = Editor::new(SRC);
    let labelled = ed
        .engine()
        .elements()
        .iter()
        .filter(|r| r.ends.is_some())
        .find(|r| label(&ed, r.id) == Some(PropValue::Str("Yes".into())))
        .map(|r| r.id)
        .expect("the labelled edge");
    ed.apply_inspector_edit(InspectorEdit::Element {
        ids: vec![labelled],
        key: "label".into(),
        value: PropValue::None,
    })
    .unwrap();
    assert_eq!(ed.source(), SRC.replace("-->|Yes| C", "--> C"));
}

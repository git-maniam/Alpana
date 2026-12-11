//! Clearing all the code leaves a blank slate: the palette stays and the first shape added
//! starts a new flowchart.

use alp_canvas::CanvasAction;
use alp_ui::editor::Editor;
use kurbo::Point;

#[test]
fn a_blank_document_accepts_the_first_shape() {
    let mut ed = Editor::new("");
    assert!(ed.engine().kind().is_none());
    let r = ed.dispatch(CanvasAction::AddFromPalette {
        item: "shape:rect".into(),
        at: Point::new(100.0, 100.0),
        parent: None,
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(ed.engine().body().starts_with("flowchart TD"));
    assert_eq!(
        ed.engine().kind().map(|k| k.id().as_str()),
        Some("flowchart")
    );
    assert!(!ed.engine().has_errors());
}

#[test]
fn clearing_the_code_of_an_existing_diagram_then_adding_works() {
    let mut ed = Editor::new("flowchart TD\n    a[A] --> b[B]\n");
    ed.set_source("", alp_sync::SourceChange::Paste);
    let r = ed.dispatch(CanvasAction::AddFromPalette {
        item: "shape:rect".into(),
        at: Point::new(0.0, 0.0),
        parent: None,
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(ed.engine().body().starts_with("flowchart TD"));
}

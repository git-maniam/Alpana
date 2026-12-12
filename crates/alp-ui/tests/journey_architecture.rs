//! Architecture palette journeys: a tile dropped on a group frame joins that group.

use alp_canvas::CanvasAction;
use alp_ui::editor::Editor;
use kurbo::Point;

const DOC: &str = "architecture-beta\n    group api(cloud)[API]\n\n    service a(server)[A] in api\n    service b(server)[B]\n\n    a:R -- L:b\n";

#[test]
fn dropping_a_vendor_icon_on_a_group_puts_it_in_the_group() {
    let mut ed = Editor::new(DOC);
    assert!(!ed.has_errors());
    let group = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.is_container)
        .expect("the group is a container")
        .id;
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: "aws:arch-amazon-ec2".into(),
            at: Point::new(10.0, 10.0),
            parent: Some(group),
        })
        .expect("drop");
    assert_eq!(r.new_elements.len(), 1);
    let src = ed.source();
    let line = src
        .lines()
        .find(|l| l.contains("aws:arch-amazon-ec2"))
        .expect("new service");
    assert!(line.ends_with("in api"), "{line}");
    assert!(!ed.has_errors());
}

#[test]
fn dropping_on_the_canvas_adds_a_top_level_service() {
    let mut ed = Editor::new(DOC);
    ed.dispatch(CanvasAction::AddFromPalette {
        item: "basic:service".into(),
        at: Point::new(400.0, 400.0),
        parent: None,
    })
    .expect("drop");
    let src = ed.source();
    let new = src
        .lines()
        .filter(|l| l.trim_start().starts_with("service"))
        .count();
    assert_eq!(new, 3);
    assert!(!src
        .lines()
        .any(|l| l.trim_start().starts_with("service s") && l.contains(" in ")));
}

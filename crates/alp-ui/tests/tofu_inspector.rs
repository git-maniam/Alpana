use alp_core::PropValue;
use alp_ui::{editor::Editor, inspector::InspectorEdit};

#[test]
fn aws_region_edits_generate_and_undo() {
    let mut editor = Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n");
    editor
        .apply_inspector_edit(InspectorEdit::Diagram {
            key: "tofu-region".into(),
            value: PropValue::Str("ap-south-1".into()),
        })
        .unwrap();
    let reopened = Editor::new(&editor.save_text());
    let generated = reopened.engine().tofu_generate().unwrap();
    assert!(generated.files[1].contains("ap-south-1"));
    assert!(!generated.provider_missing.contains(&"region".to_owned()));
    editor.dispatch(alp_canvas::CanvasAction::Undo).unwrap();
    assert!(editor.engine().tofu().is_none());
}

#[test]
fn aws_region_field_is_visible() {
    use egui_kittest::{kittest::Queryable, Harness};
    let mut h = Harness::new_ui_state(
        |ui, ed: &mut Editor| ed.ui(ui),
        Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n"),
    );
    h.run();
    h.get_by_label("AWS region");
}

#[test]
fn region_waits_for_layout_storage_and_disappears_on_document_switch() {
    use egui_kittest::{kittest::Queryable, Harness};
    let mut editor = Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n");
    editor.set_store_layout_in_file(false);
    let mut h = Harness::new_ui_state(|ui, ed: &mut Editor| ed.ui(ui), editor);
    h.run();
    assert!(h.query_by_label("AWS region").is_none());
    assert!(!h.state().store_layout_in_file());
    h.get_by_label("Store layout in file").click();
    h.run();
    h.get_by_label("AWS region");
    h.state_mut().open_text("flowchart TD\n A --> B\n");
    h.run();
    assert!(h.query_by_label("AWS region").is_none());
}

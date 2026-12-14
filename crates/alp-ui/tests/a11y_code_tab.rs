//! The Code tab's editor is a real multiline text input in the accessibility tree, so VoiceOver
//! can read and edit the Mermaid text.

use alp_ui::code_editor::{CodeEditor, CodeEditorCtx};
use egui::{vec2, Color32, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

#[test]
fn the_code_editor_is_exposed_with_its_text() {
    let lex = |_: &str| Vec::new();
    let colour = |_| Color32::WHITE;
    let mut h = Harness::builder()
        .with_size(vec2(640.0, 320.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, (editor, text): &mut (CodeEditor, String)| {
                let cx = CodeEditorCtx::new(&lex, &colour);
                editor.show(ui, text, &cx);
            },
            (
                CodeEditor::new("a11y"),
                "flowchart TD\n    A --> B\n".to_owned(),
            ),
        );
    h.run();
    let node = h.get_by_role(Role::MultilineTextInput);
    let value = node.accesskit_node().value().unwrap_or_default();
    assert!(value.contains("A --> B"), "value was {value:?}");
}

#[test]
fn the_code_editor_has_a_name() {
    let lex = |_: &str| Vec::new();
    let colour = |_| Color32::WHITE;
    let mut h = Harness::builder()
        .with_size(vec2(640.0, 320.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, (editor, text): &mut (CodeEditor, String)| {
                let cx = CodeEditorCtx::new(&lex, &colour);
                editor.show(ui, text, &cx);
            },
            (CodeEditor::new("a11y-name"), "flowchart TD\n".to_owned()),
        );
    h.run();
    let node = h.get_by_role(Role::MultilineTextInput);
    assert_eq!(
        node.accesskit_node().label().as_deref(),
        Some("Mermaid code")
    );
}

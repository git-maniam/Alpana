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

#[test]
fn the_folded_layout_data_is_named_once_opened() {
    let lex = |_: &str| Vec::new();
    let colour = |_| Color32::WHITE;
    let mut h = Harness::builder()
        .with_size(vec2(640.0, 320.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, (editor, text): &mut (CodeEditor, String)| {
                let cx =
                    CodeEditorCtx::new(&lex, &colour).folded_tail(Some("%% @alpana v1\n%% @end\n"));
                editor.show(ui, text, &cx);
            },
            (CodeEditor::new("a11y-tail"), "flowchart TD\n".to_owned()),
        );
    h.run();
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 1);
    h.get_by_label("canvas layout data").click();
    h.run();
    h.run();
    let names: Vec<Option<String>> = h
        .query_all_by_role(Role::MultilineTextInput)
        .map(|n| n.accesskit_node().label().map(|l| l.to_string()))
        .collect();
    assert!(
        names.contains(&Some("Alpana layout data, read-only".to_owned())),
        "{names:?}"
    );
}

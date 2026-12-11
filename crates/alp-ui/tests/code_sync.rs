//! Canvas <-> Code selection sync: the selected element's line becomes the current line of the
//! Code tab, and a caret in the code names the element to select back on the canvas.

use alp_core::ElementId;
use alp_sync::SourceChange;
use alp_ui::code_editor::{CodeEditor, CodeEditorCtx, CodeEditorOutput};
use alp_ui::editor::Editor;
use egui::{vec2, Color32};
use egui_kittest::Harness;

const TEXT: &str = "flowchart TD\n    A[Start] --> B{Ok?}\n    B -->|yes| C[Go]\n    subgraph S\n        D --> E\n    end\n";

struct Code {
    editor: CodeEditor,
    text: String,
    out: CodeEditorOutput,
}

fn no_spans(_: &str) -> Vec<alp_mermaid_common::HighlightSpan> {
    Vec::new()
}

fn plain(_: alp_mermaid_common::TokenClass) -> Color32 {
    Color32::WHITE
}

fn code_harness(text: &str) -> Harness<'static, Code> {
    let state = Code {
        editor: CodeEditor::new("code-sync"),
        text: text.to_owned(),
        out: CodeEditorOutput::default(),
    };
    Harness::builder()
        .with_size(vec2(640.0, 320.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, s: &mut Code| {
                let cx = CodeEditorCtx::new(&no_spans, &plain);
                s.out = s.editor.show(ui, &mut s.text, &cx);
            },
            state,
        )
}

fn line_of(text: &str, byte: usize) -> usize {
    text[..byte].matches('\n').count()
}

fn editor() -> Editor {
    let mut ed = Editor::new("flowchart TD\n");
    ed.set_source(TEXT, SourceChange::Paste);
    assert!(!ed.has_errors());
    ed
}

/// The element whose statement is `needle`'s line, found through the public selection API.
fn element_on_line(ed: &Editor, line: usize) -> ElementId {
    let at = TEXT.lines().take(line).map(|l| l.len() + 1).sum::<usize>() + 5;
    ed.element_at_source(at)
        .unwrap_or_else(|| panic!("an element on line {line}"))
}

#[test]
fn selecting_an_element_puts_the_caret_on_its_line() {
    let mut ed = editor();
    for line in [1, 2] {
        let id = element_on_line(&ed, line);
        ed.select(vec![id]);
        let focus = ed.code_focus().expect("a span for the selection");
        assert_eq!(line_of(TEXT, focus.start), line, "range {focus:?}");

        let mut h = code_harness(TEXT);
        h.state_mut().editor.set_selection(focus.clone());
        h.run();
        assert_eq!(line_of(TEXT, h.state().out.cursor_byte), line);
        if focus.is_empty() {
            assert_eq!(
                h.state().out.selection,
                None,
                "single line: current-line band"
            );
        }
    }
}

#[test]
fn the_primary_selection_wins_and_no_selection_keeps_the_caret() {
    let mut ed = editor();
    assert_eq!(ed.code_focus(), None, "nothing selected");
    let first = element_on_line(&ed, 1);
    let later = element_on_line(&ed, 2);
    ed.select(vec![later, first]);
    let focus = ed.code_focus().unwrap();
    assert_eq!(line_of(TEXT, focus.start), 2);
}

#[test]
fn a_multi_line_statement_selects_all_its_lines() {
    let mut ed = editor();
    let sub = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.is_container)
        .expect("the subgraph")
        .id;
    ed.select(vec![sub]);
    let focus = ed.code_focus().unwrap();
    assert_eq!(line_of(TEXT, focus.start), 3);
    assert_eq!(line_of(TEXT, focus.end), 5, "through `end`");
}

#[test]
fn a_caret_in_the_code_names_the_innermost_element() {
    let ed = editor();
    let d_line = TEXT.find("D -->").unwrap();
    let inner = ed.element_at_source(d_line + 1).expect("an element");
    let sub = ed
        .engine()
        .elements()
        .iter()
        .find(|e| e.is_container)
        .unwrap();
    assert_ne!(inner, sub.id, "the edge or node, not the subgraph");
    assert_eq!(
        ed.element_at_source(TEXT.find("subgraph").unwrap() + 1),
        Some(sub.id)
    );
}

#[test]
fn errors_and_empty_documents_are_a_no_op() {
    let mut ed = editor();
    let id = element_on_line(&ed, 1);
    ed.select(vec![id]);
    ed.set_source(
        "flowchart TD\n A[x --> \n",
        SourceChange::Typing { burst: 1 },
    );
    assert!(ed.has_errors());
    assert_eq!(ed.code_focus(), None);
    assert_eq!(ed.element_at_source(14), None);
    let blank = Editor::new("");
    assert_eq!(blank.code_focus(), None);
    assert_eq!(blank.element_at_source(0), None);
}

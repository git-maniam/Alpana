//! egui_kittest tests for the code editor: typing, soft tabs, auto-indent and outdent, folded
//! layout block, diagnostics, read-only mode and font zoom.

use alp_mermaid_common::{Diagnostic, HighlightSpan, QuickFix, Severity, TokenClass};
use alp_ui::code_editor::{CodeEditor, CodeEditorCtx, CodeEditorOutput};
use egui::{vec2, Color32, Key, Modifiers, Role};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

struct App {
    editor: CodeEditor,
    text: String,
    diags: Vec<Diagnostic>,
    tail: Option<String>,
    read_only: bool,
    out: CodeEditorOutput,
    clicked: Option<usize>,
    fix_chosen: Option<(usize, usize)>,
    keywords: Vec<&'static str>,
    ever_changed: bool,
    font: Option<f32>,
    assist: bool,
    undos: u32,
    redos: u32,
}

impl App {
    fn new(text: &str) -> Self {
        Self {
            editor: CodeEditor::new("test-editor"),
            text: text.to_owned(),
            diags: Vec::new(),
            tail: None,
            read_only: false,
            out: CodeEditorOutput::default(),
            clicked: None,
            fix_chosen: None,
            keywords: Vec::new(),
            ever_changed: false,
            font: None,
            assist: false,
            undos: 0,
            redos: 0,
        }
    }
}

/// A stub provider: after `ab` it offers `abc` and `abd`.
fn stub_complete(t: &str, at: usize) -> Option<alp_core::Completion> {
    t[..at].ends_with("ab").then(|| alp_core::Completion {
        replace: at - 2..at,
        items: ["abc", "abd"]
            .iter()
            .map(|l| alp_core::CompletionItem {
                label: (*l).to_owned(),
                detail: String::new(),
                insert: (*l).to_owned(),
                icon: None,
            })
            .collect(),
    })
}

fn lex(src: &str) -> Vec<HighlightSpan> {
    // A tiny lexer: `%%` comments and the words `subgraph`/`end`.
    let mut spans = Vec::new();
    let mut pos = 0;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        let off = pos + (line.len() - t.len());
        if t.starts_with("%%") {
            spans.push(HighlightSpan {
                span: off..pos + line.trim_end_matches('\n').len(),
                class: TokenClass::Comment,
            });
        } else if t.starts_with("subgraph") {
            spans.push(HighlightSpan {
                span: off..off + 8,
                class: TokenClass::Keyword,
            });
        }
        pos += line.len();
    }
    spans
}

fn color(c: TokenClass) -> Color32 {
    match c {
        TokenClass::Comment => Color32::from_gray(120),
        TokenClass::Keyword => Color32::from_gray(200),
        _ => Color32::from_gray(230),
    }
}

fn harness(app: App) -> Harness<'static, App> {
    Harness::builder()
        .with_size(vec2(640.0, 320.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut App| {
                let tail = app.tail.clone();
                let cx = CodeEditorCtx::new(&lex, &color)
                    .diagnostics(&app.diags)
                    .folded_tail(tail.as_deref())
                    .read_only(app.read_only)
                    .keywords(&app.keywords);
                let cx = if app.assist {
                    cx.assist(Some(&stub_complete), None)
                } else {
                    cx
                };
                let out = app.editor.show(ui, &mut app.text, &cx);
                app.ever_changed |= out.changed;
                if out.clicked_diagnostic.is_some() {
                    app.clicked = out.clicked_diagnostic;
                }
                if out.fix_chosen.is_some() {
                    app.fix_chosen = out.fix_chosen;
                }
                app.undos += u32::from(out.undo_requested);
                app.redos += u32::from(out.redo_requested);
                app.font = CodeEditor::stored_font_size(ui.ctx(), "test-editor");
                app.out = out;
            },
            app,
        )
}

fn focus(h: &mut Harness<'_, App>) {
    h.get_by_role(Role::MultilineTextInput).focus();
    h.run();
}

fn press(h: &mut Harness<'_, App>, key: Key) {
    h.key_press(key);
    h.run();
}

fn press_mod(h: &mut Harness<'_, App>, m: Modifiers, key: Key) {
    h.key_press_modifiers(m, key);
    h.run();
}

fn type_text(h: &mut Harness<'_, App>, s: &str) {
    h.get_by_role(Role::MultilineTextInput).type_text(s);
    h.run();
}

#[test]
fn typing_inserts_text_and_reports_cursor() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    type_text(&mut h, "flowchart TD");
    assert_eq!(h.state().text, "flowchart TD");
    assert!(h.state().ever_changed);
    assert_eq!(h.state().out.cursor_byte, 12);
    assert_eq!(h.state().out.selection, None);
}

#[test]
fn tab_inserts_spaces_and_shift_tab_outdents() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    press(&mut h, Key::Tab);
    assert_eq!(h.state().text, "    ");
    type_text(&mut h, "A");
    assert_eq!(h.state().text, "    A");
    press_mod(&mut h, Modifiers::SHIFT, Key::Tab);
    assert_eq!(h.state().text, "A");
    assert_eq!(h.state().out.cursor_byte, 1);
    // outdenting a line without indentation does nothing
    press_mod(&mut h, Modifiers::SHIFT, Key::Tab);
    assert_eq!(h.state().text, "A");
}

#[test]
fn shift_tab_and_tab_over_a_multi_line_selection() {
    let mut app = App::new("a\nb\nc");
    app.editor.set_selection(0..5);
    let mut h = harness(app);
    h.run();
    press(&mut h, Key::Tab);
    assert_eq!(h.state().text, "    a\n    b\n    c");
    assert_eq!(h.state().out.selection, Some(0..17));
    press_mod(&mut h, Modifiers::SHIFT, Key::Tab);
    assert_eq!(h.state().text, "a\nb\nc");
}

#[test]
fn auto_indent_after_block_openers_and_outdent_on_end() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    type_text(&mut h, "flowchart TD");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "flowchart TD\n");
    type_text(&mut h, "subgraph One");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "flowchart TD\nsubgraph One\n    ");
    type_text(&mut h, "A --> B");
    press(&mut h, Key::Enter);
    assert_eq!(
        h.state().text,
        "flowchart TD\nsubgraph One\n    A --> B\n    "
    );
    type_text(&mut h, "end");
    assert_eq!(
        h.state().text,
        "flowchart TD\nsubgraph One\n    A --> B\nend"
    );
    assert_eq!(h.state().out.cursor_byte, h.state().text.len());
    // after the closer, a new line is flat again
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text.rsplit('\n').next(), Some(""));
}

#[test]
fn closing_brace_outdents_and_nested_blocks_keep_their_indent() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    type_text(&mut h, "class A {");
    press(&mut h, Key::Enter);
    type_text(&mut h, "+x");
    press(&mut h, Key::Enter);
    type_text(&mut h, "}");
    assert_eq!(h.state().text, "class A {\n    +x\n}");
}

#[test]
fn enter_replaces_a_selection_and_keeps_the_rest_of_the_line() {
    let mut app = App::new("subgraph X B");
    app.editor.set_selection(10..11);
    let mut h = harness(app);
    h.run();
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "subgraph X\n    B");
}

#[test]
fn bracket_next_to_the_caret_does_not_disturb_editing() {
    let mut app = App::new("A[\"x (y)\"] --> B{z}");
    app.editor.set_cursor(7);
    let mut h = harness(app);
    h.run();
    assert_eq!(h.state().out.cursor_byte, 7);
    type_text(&mut h, "!");
    assert_eq!(h.state().text, "A[\"x (y!)\"] --> B{z}");
    assert_eq!(h.state().out.cursor_byte, 8);
}

#[test]
fn folded_layout_block_is_one_grey_line_and_expands_read_only() {
    let mut app = App::new("flowchart TD\nA --> B\n");
    app.tail = Some("%% @alpana v1\n%% eJxLTEoGAAJfAV8=\n%% @end".to_owned());
    let mut h = harness(app);
    h.run();
    h.get_by_label("canvas layout data");
    h.get_by_label("(3 lines)");
    // the block is not part of the buffer and not shown while folded
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 1);
    assert!(!h.state().text.contains("@alpana"));
    h.get_by_label("canvas layout data").click();
    h.run();
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 2);
    assert!(h
        .query_all_by_value("%% @alpana v1\n%% eJxLTEoGAAJfAV8=\n%% @end")
        .next()
        .is_some());
    h.get_by_label("canvas layout data").click();
    h.run();
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 1);
    assert!(!h.state().text.contains("@alpana"));
}

fn with_diags() -> App {
    let mut app = App::new("flowchart TD\nA -> B\nC --> D\n");
    let mut err = Diagnostic::new(
        Severity::Error,
        15..17,
        "bad-arrow",
        "Expected '-->' but found '->'",
    );
    err.fixes.push(QuickFix {
        title: "Replace with -->".into(),
        edits: vec![],
    });
    app.diags = vec![
        err,
        Diagnostic::new(Severity::Warning, 21..22, "unused", "Unused node 'C'"),
    ];
    app
}

#[test]
fn clicking_a_gutter_icon_reports_the_diagnostic_and_moves_the_caret() {
    let mut h = harness(with_diags());
    h.run();
    h.get_by_label("Expected '-->' but found '->'").click();
    h.run();
    assert_eq!(h.state().clicked, Some(0));
    assert_eq!(h.state().out.cursor_byte, 15);
    h.get_by_label("Unused node 'C'").click();
    h.run();
    assert_eq!(h.state().clicked, Some(1));
    assert_eq!(h.state().out.cursor_byte, 21);
}

#[test]
fn diagnostics_with_odd_spans_do_not_panic() {
    let mut app = App::new("é日本\n\n");
    app.diags = vec![
        Diagnostic::new(Severity::Error, 0..0, "a", "empty at start"),
        Diagnostic::new(Severity::Warning, 1..2, "b", "inside a multi-byte char"),
        Diagnostic::new(Severity::Info, 100..200, "c", "out of range"),
        Diagnostic::new(Severity::Error, 9..9, "d", "at the end"),
    ];
    let mut h = harness(app);
    h.run();
    h.state_mut().editor.set_cursor(1000);
    h.run();
    assert!(h.state().out.cursor_byte <= h.state().text.len());
}

#[test]
fn read_only_blocks_every_edit_but_keeps_the_text() {
    let mut app = App::new("subgraph X");
    app.read_only = true;
    let mut h = harness(app);
    focus(&mut h);
    type_text(&mut h, "zzz");
    press(&mut h, Key::Tab);
    press(&mut h, Key::Enter);
    press_mod(&mut h, Modifiers::COMMAND, Key::X);
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().text, "subgraph X");
    assert!(!h.state().ever_changed);
}

#[test]
fn command_plus_and_minus_change_the_font_size_only_while_focused() {
    let mut h = harness(App::new("x"));
    h.run();
    press_mod(&mut h, Modifiers::COMMAND, Key::Equals);
    assert_eq!(h.state().font, None); // not focused: ignored
    focus(&mut h);
    press_mod(&mut h, Modifiers::COMMAND, Key::Equals);
    assert_eq!(h.state().font, Some(13.0));
    press_mod(&mut h, Modifiers::COMMAND, Key::Plus);
    assert_eq!(h.state().font, Some(14.0));
    press_mod(&mut h, Modifiers::COMMAND, Key::Minus);
    assert_eq!(h.state().font, Some(13.0));
    for _ in 0..60 {
        press_mod(&mut h, Modifiers::COMMAND, Key::Minus);
    }
    assert_eq!(h.state().font, Some(alp_ui::code_editor::MIN_FONT_SIZE));
    assert_eq!(h.state().text, "x");
}

#[test]
fn set_cursor_and_scroll_to_work_on_long_documents() {
    let text: String = (0..400)
        .map(|i| format!("    node{i} --> node{}\n", i + 1))
        .collect();
    let mut app = App::new(&text);
    app.editor.set_cursor(text.len() / 2);
    let mut h = harness(app);
    h.run();
    assert!(h.state().out.cursor_byte.abs_diff(text.len() / 2) <= 1);
    h.state_mut().editor.scroll_to(0);
    h.run();
    assert!(h.state().out.cursor_byte.abs_diff(text.len() / 2) <= 1); // caret unchanged
}

#[test]
fn soft_wrap_and_multibyte_text_render_and_edit() {
    let mut app = App::new("");
    app.editor = CodeEditor::new("test-editor").soft_wrap(true).tab_width(2);
    let mut h = harness(app);
    focus(&mut h);
    type_text(&mut h, &"日本語 ".repeat(80));
    press(&mut h, Key::Tab);
    assert!(h.state().text.ends_with("  "));
    assert_eq!(h.state().out.cursor_byte, h.state().text.len());
}

#[test]
fn text_and_enter_in_the_same_frame_keep_their_order() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    // One frame carrying: text, Return, text, Return. Return is ours, so the editor must apply
    // the first text before it, and later events after it.
    h.event(egui::Event::Text("subgraph X".into()));
    h.key_down(Key::Enter);
    h.key_up(Key::Enter);
    h.event(egui::Event::Text("a".into()));
    h.key_down(Key::Enter);
    h.key_up(Key::Enter);
    h.event(egui::Event::Text("b".into()));
    h.run();
    assert_eq!(h.state().text, "subgraph X\n    a\n    b");
}

#[test]
fn long_lines_scroll_sideways_unless_soft_wrap_is_on() {
    let long = "A --> B ".repeat(60); // 480 columns
    let width_of = |h: &Harness<'_, App>| h.get_by_role(Role::MultilineTextInput).rect().width();

    let mut h = harness(App::new(&long));
    h.run();
    assert!(
        width_of(&h) > 1000.0,
        "no-wrap editor must be wider than the viewport"
    );

    let mut app = App::new(&long);
    app.editor = CodeEditor::new("test-editor").soft_wrap(true);
    let mut h = harness(app);
    h.run();
    assert!(width_of(&h) < 640.0, "wrapped editor must fit the viewport");
}

fn assist_app() -> App {
    let mut a = App::new("");
    a.assist = true;
    a
}

#[test]
fn completion_popup_takes_enter_and_replaces_the_token() {
    let mut h = harness(assist_app());
    focus(&mut h);
    type_text(&mut h, "x ab");
    h.run();
    // Down picks the second entry, Enter accepts it instead of inserting a newline.
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "x abd");
    assert_eq!(h.state().out.cursor_byte, 5);
    // The popup closed: Enter now is an ordinary newline.
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "x abd\n");
}

#[test]
fn escape_closes_the_popup_and_tab_accepts() {
    let mut h = harness(assist_app());
    focus(&mut h);
    type_text(&mut h, "ab");
    h.run();
    press(&mut h, Key::Escape);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "ab\n", "Enter after Esc is a newline");
    let mut h = harness(assist_app());
    focus(&mut h);
    type_text(&mut h, "ab");
    h.run();
    press(&mut h, Key::Tab);
    assert_eq!(h.state().text, "abc");
}

#[test]
fn no_provider_no_popup() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    type_text(&mut h, "ab");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "ab\n");
}

#[test]
fn command_z_asks_the_host_to_undo_and_leaves_the_text_alone() {
    let mut h = harness(App::new(""));
    focus(&mut h);
    type_text(&mut h, "flowchart TD");
    press_mod(&mut h, Modifiers::COMMAND, Key::Z);
    // The editor's own undo is off: the text stays until the host steps the document history.
    assert_eq!(h.state().text, "flowchart TD");
    assert_eq!((h.state().undos, h.state().redos), (1, 0));
    press_mod(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!((h.state().undos, h.state().redos), (1, 1));
    assert_eq!(h.state().text, "flowchart TD");
}

#[test]
fn undo_keys_are_ignored_without_focus_and_in_read_only_mode() {
    let mut h = harness(App::new("abc"));
    h.run();
    press_mod(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().undos, 0);
    let mut app = App::new("abc");
    app.read_only = true;
    let mut h = harness(app);
    focus(&mut h);
    press_mod(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().undos, 0);
}

// ---- quick-fix menu (⌘.) ----

#[test]
fn command_period_opens_the_menu_and_enter_chooses_the_fix() {
    let mut app = with_diags();
    app.editor.set_cursor(16);
    let mut h = harness(app);
    focus(&mut h);
    h.state_mut().editor.set_cursor(16);
    h.run();
    assert!(h.query_by_label("Replace with -->").is_none());
    press_mod(&mut h, Modifiers::COMMAND, Key::Period);
    h.run();
    // One fix still shows the menu.
    assert!(h.query_by_label("Replace with -->").is_some());
    assert!(h.query_by_label("Quick fixes").is_some());
    assert_eq!(h.state().fix_chosen, None);
    let before = h.state().text.clone();
    press(&mut h, Key::Enter);
    assert_eq!(h.state().fix_chosen, Some((0, 0)));
    assert_eq!(
        h.state().text,
        before,
        "Enter chooses; it does not insert a newline"
    );
    h.run();
    assert!(h.query_by_label("Replace with -->").is_none());
}

#[test]
fn quick_fix_menu_escape_closes_and_changes_nothing() {
    let mut app = with_diags();
    app.editor.set_cursor(16);
    let mut h = harness(app);
    focus(&mut h);
    h.state_mut().editor.set_cursor(16);
    h.run();
    let before = h.state().text.clone();
    press_mod(&mut h, Modifiers::COMMAND, Key::Period);
    h.run();
    assert!(h.query_by_label("Replace with -->").is_some());
    press(&mut h, Key::Escape);
    h.run();
    assert!(h.query_by_label("Replace with -->").is_none());
    assert_eq!(h.state().fix_chosen, None);
    assert_eq!(h.state().text, before);
    // The editor kept focus: typing still works.
    type_text(&mut h, "Z");
    assert!(h.state().text.contains('Z'));
}

#[test]
fn quick_fix_menu_picks_with_arrows_and_a_click() {
    let mut app = with_diags();
    app.diags[0].fixes.push(QuickFix {
        title: "Delete the arrow".into(),
        edits: vec![],
    });
    app.editor.set_cursor(16);
    let mut h = harness(app);
    focus(&mut h);
    h.state_mut().editor.set_cursor(16);
    h.run();
    press_mod(&mut h, Modifiers::COMMAND, Key::Period);
    h.run();
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().fix_chosen, Some((0, 1)));
    h.state_mut().fix_chosen = None;
    press_mod(&mut h, Modifiers::COMMAND, Key::Period);
    h.run();
    h.get_by_label("Replace with -->").click();
    h.run();
    assert_eq!(h.state().fix_chosen, Some((0, 0)));
}

#[test]
fn quick_fix_menu_without_a_fix_says_so() {
    let mut app = with_diags();
    app.editor.set_cursor(21);
    let mut h = harness(app);
    focus(&mut h);
    h.state_mut().editor.set_cursor(21);
    h.run();
    press_mod(&mut h, Modifiers::COMMAND, Key::Period);
    h.run();
    assert!(h.query_by_label("No fixes available").is_some());
    press(&mut h, Key::Enter);
    h.run();
    assert_eq!(h.state().fix_chosen, None);
    assert!(h.query_by_label("No fixes available").is_none());
}

// ---- word completion on request ----

fn word_app() -> App {
    let mut a = App::new("");
    a.keywords = vec!["subgraph", "style"];
    a
}

#[test]
fn option_escape_opens_word_completion_and_enter_inserts_the_entry() {
    let mut h = harness(word_app());
    focus(&mut h);
    type_text(&mut h, "sub");
    h.run();
    assert!(
        h.query_by_label("subgraph").is_none(),
        "nothing opens by itself"
    );
    press_mod(&mut h, Modifiers::ALT, Key::Escape);
    h.run();
    assert!(h.query_by_label("subgraph").is_some());
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "subgraph");
    assert_eq!(h.state().out.cursor_byte, 8);
    h.run();
    assert!(h.query_by_label("subgraph").is_none());
}

#[test]
fn ctrl_space_opens_it_too_and_escape_closes_it() {
    let mut h = harness(word_app());
    focus(&mut h);
    type_text(&mut h, "x\nst");
    press_mod(&mut h, Modifiers::CTRL, Key::Space);
    h.run();
    assert!(h.query_by_label("style").is_some());
    press(&mut h, Key::Escape);
    h.run();
    assert!(h.query_by_label("style").is_none());
    assert_eq!(h.state().text, "x\nst");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "x\nst\n");
}

#[test]
fn without_a_request_enter_after_a_keyword_prefix_is_a_newline() {
    let mut h = harness(word_app());
    focus(&mut h);
    type_text(&mut h, "end");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().text, "end\n");
    type_text(&mut h, "sub");
    press(&mut h, Key::Tab);
    assert_eq!(h.state().text, "end\nsub    ", "Tab is a soft tab");
}

#[test]
fn word_completion_offers_buffer_identifiers_and_tab_accepts() {
    let mut h = harness(word_app());
    focus(&mut h);
    type_text(&mut h, "Server --> Db\nSe");
    press_mod(&mut h, Modifiers::ALT, Key::Escape);
    h.run();
    assert!(h.query_by_label("Server").is_some());
    press(&mut h, Key::Tab);
    assert_eq!(h.state().text, "Server --> Db\nServer");
}

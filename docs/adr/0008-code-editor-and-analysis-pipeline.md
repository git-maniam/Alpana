# 0008: Code editor on egui `TextEdit`; one analysis pipeline; strict-YAML downgrade

**Status:** accepted

- **Editor.** `alp-ui::CodeEditor` wraps `egui::TextEdit::multiline` with a token-driven layouter,
  a gutter, squiggles and a per-line layout cache. A 50,000-character frame costs well under the
  8 ms budget, so no custom text widget is needed. If that stops holding, the widget can be
  replaced behind the same API (`CodeEditor::show`).
- **Layout block.** The editor edits only the Mermaid body. The `%% @alpana` block (with its blank
  separator line) is kept as a verbatim `tail` string and shown as one folded line, so an unedited
  document saves byte-identical. `alp_sync::pipeline::split_tail` guarantees `body + tail == text`.
- **Pipeline.** `alp_sync::pipeline::analyze(body) -> Analysis` is the only place that turns text
  into diagnostics, the detected type and highlight spans: preamble, type detection (including the
  `layout: grid` rule), `DiagramKind::parse`, size warnings, lexing. It is pure and runs on the
  worker thread (`Debounce` 150 ms, generation numbers, latest-wins). Per-kind parsers plug in
  through `DiagramKind::parse`.
- **Detection** ignores a trailing `:` or `;` after the header word (`gitGraph:`), as Mermaid does.
- **Frontmatter YAML** is read with `yaml-rust2`, which is stricter than Mermaid's `js-yaml` (the
  official Gantt docs contain a multi-line quoted scalar it rejects). A read failure is therefore a
  **warning** ("settings not applied on the canvas; Mermaid may still accept it"), not an error, so
  a false positive never locks the canvas. `mmdc` remains the judge of validity.
- **Theme.** Brand colours live only in `resources/brand/tokens.json`; `alp-ui/build.rs` generates
  the typed constants. Spec hex values that miss WCAG AA are recorded as documented exceptions in
  `alp-ui/src/theme/tests.rs`; they are not silently changed.
- **Undo.** In M2 the code buffer uses egui's own text undo. It joins the document undo stack
  (`ReplaceSource` per debounced burst, spec §5.5) when canvas edits exist in M3.

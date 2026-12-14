# Alpana 0.1.0

The first release of Alpana, a native macOS diagramming app. You draw on an infinite canvas, and every diagram is stored as Mermaid text. Requires macOS 12 or later on a Mac with Apple Silicon.

## What it does

- **Two views of one document.** Edit on the canvas and only the affected lines of the Mermaid source change; edit the code and the canvas follows. Comments and spacing in your Mermaid text are kept.
- **All 33 Mermaid diagram types** (Mermaid 12.3): flowcharts, sequence, class, state, ER, Gantt, git graph, mindmap, C4, architecture and the rest, each with its own palette, inspector and canvas gestures.
- **Layout stored separately.** Moving a shape changes only a layout block at the end of the `.mmd` file, so the Mermaid code stays clean and renders anywhere Mermaid does.
- **Code tab** with highlighting, a Problems panel, quick fixes (⌘.), word completion on request (Option+Esc or Ctrl+Space), Format Document and shared undo with the canvas.
- **Themes:** Mermaid's built-in themes, neo and redux, `base` with your own variables, the handDrawn look, and two "Alpana" presets (Rice on Earth, Festival).
- **Export** to SVG, PNG and PDF. Markdown files with several diagram blocks open in a picker, and a block can be copied back as Markdown.
- **Mixed canvases (`.alpdiag`)** combine live Mermaid blocks, free shapes and cloud icons (AWS, Azure, Google Cloud).
- **Accessibility:** VoiceOver reads canvas elements in reading order; text fields have spoken names.

## Known limits

- No Preview tab with Mermaid's own renderer yet (planned for a later release, ADR-0022).
- Messages in sequence diagrams end on the activation bar on the canvas, but dragging their ends still snaps to the lifeline centre.
- Only the Architecture diagram has kind-specific code completion.
- Reparenting and a few rarer edits rewrite the Mermaid text in canonical form instead of a minimal edit.
- The English UI only; the strings are ready for translation.

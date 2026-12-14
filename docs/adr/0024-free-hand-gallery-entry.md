# 0024: Free Hand gallery entry

**Status:** accepted (extends ADR-0016; spec §7.2, CR#1 and CR#3)

The New Diagram gallery lists diagram types and their variants. The mixed canvas (`.alpdiag`,
ADR-0018) is not a type: it has no Mermaid header, parser or `DiagramKind`.

## Decision

- **A gallery entry that is not a kind.** The gallery's entry source is either a kind (with variant)
  or the canvas. The canvas entry is always added, so the category **Free Hand** (last in
  `GalleryCategory::ALL`) is shown every time New Diagram opens. The registry keeps 33 types.
- **Creating it** raises a `CreateCanvas` event that opens an empty `.alpdiag`. File > New Mixed
  Canvas is removed.
- **Format icons.** Every card shows a Mermaid and a Python icon, greyed when the format is not
  available. Mermaid: all kinds yes, the canvas no. Python: `DiagramKind::python_target()`
  (ADR-0025), the canvas yes. One capability source feeds both the card and the Code tab toggle.
- **Thumbnail:** a hand-authored scene (the kind's `gallery_art` pattern), not a template render.

# 0013: Other Shapes and the type-switch command

**Status:** accepted (extends ADR-0009's command model; keeps ADR-0007's one-file-per-type rule)

A palette used to show only the shapes of the document's own type, so a Flowchart user never saw
a class box or a lifeline. The palette now lists every other type's shapes under a collapsed
**Other Shapes** section, grouped by gallery category and type. Using one of them changes the
diagram type, after a confirmation.

## Decision

- **Palette.** `PalettePanel::show_with_others` takes the current palette plus one
  `OtherPalette` per other type (key, display name, gallery category, `DiagramKind::palette()`).
  Their items travel as `@other/<kind id>/<item id>`, so the canvas and the drag payload need no
  change. Icons come from that type's own `icon_scene`. All of it is built from the registry
  (`alp_sync::convert::switchable_kinds`: every kind with a non-empty palette and a header to
  switch to); no shared code names a kind.
- **Confirmation.** `Editor::dispatch` sends a foreign item (drop, armed click, double-click, edge
  style) to a modal: "Change diagram type? … Your current content is kept as comments below the
  new header." Cancel is the default, Esc cancels, and nothing changes. A blank or header-only
  document switches without asking.
- **Command.** `DocumentEngine::change_kind(target, coalesce)` replaces the body with
  `convert::convert_source(body, target)`:
  1. the target's header comes from `header_source`: its first header keyword, else the
     preamble and first statement of one of its templates (a type selected by config, such as a
     grid layout), whichever parses as that type;
  2. the old preamble (frontmatter, title, config, directives) is kept when the result still
     parses as the target, else it is kept as comments too;
  3. every non-blank line of the old body becomes a `%% ` comment below the new header, with
     `%%{` broken up to `%% {` so that Mermaid does not apply a commented directive;
  4. the result must analyse as the target with a model and no errors, or the switch is refused
     (`EngineError::CannotConvert`).

  The editor then adds the shape through the target's normal `AddElement` path with the same
  coalescing key, so the switch and the shape are **one undo step** and undo restores the text
  byte for byte. An edge style becomes the default connection instead.

## Consequences

- The old content is not translated into the new type; it is kept, inert, as comments. Turning a
  flowchart into a class diagram by mapping elements is not attempted.
- A header alone is not always a diagram Mermaid renders (an empty `classDiagram` is a parse
  error in Mermaid 12.3); the shape added in the same step makes the result render. The oracle
  test in `alp-sync/tests/convert.rs` checks that.
- Amended by ADR-0028: dropping a shape of another type on a document that has content and whose
  type has Python no longer switches the type; the shape stays on the canvas as a foreign shape and
  the Mermaid is untouched. The switch remains for blank and header-only documents, edge styles and
  insert-in-edge.

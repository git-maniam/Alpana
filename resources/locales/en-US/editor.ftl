# The editor: type-switch dialog, notices, errors and the .alpdiag canvas panels. Diagram type
# names are inserted as arguments and never translated.

editor-untitled = Untitled
editor-error-unknown-item = unknown palette item "{ $item }"
editor-error-nothing-to-do = nothing to do
editor-notice-code-errors = The code has errors. The canvas is read-only until they are fixed (Code tab).

editor-switch-title = Change diagram type?
editor-switch-confirm = Change type
editor-switch-cancel = Cancel
editor-switch-from = This diagram is of type { $from }.
editor-switch-from-none = This diagram has no type yet.
editor-switch-message = { $current } Adding { $to } shapes changes the diagram type to { $to }. Your current content is kept as comments below the new header.

composite-palette-shapes = Shapes
composite-palette-blocks = Diagram blocks › { $category }
composite-palette-general = General
composite-palette-icons = { $vendor } icons
composite-item-box = Box
composite-item-ellipse = Ellipse
composite-item-note = Note
composite-item-text = Text
composite-item-group = Group
composite-hint-free-shape = free shape
composite-hint-group = holds other items
composite-hint-block = live diagram block

composite-link = Link
composite-shape = Shape
composite-label = Label
composite-arrow-end = Arrow at the end
composite-reverse = Reverse direction
composite-delete-link = Delete link
composite-fill = Fill
composite-outline = Outline
composite-icon = Icon
composite-remove-icon = Remove icon
composite-block-title = { $kind } block “{ $id }”
preview-render = Render preview
preview-rendering = Rendering…
preview-stale = This image is older than the diagram.
preview-unreadable = The preview image could not be read
preview-stopped = The renderer stopped unexpectedly
preview-no-python = Render preview needs Python with the diagrams package. Run tools/setup-preview-runtime.sh (default location: { $venv }).
preview-no-graphviz = Render preview needs graphviz. Install it with: brew install graphviz
preview-timeout = The renderer was stopped after { $seconds } seconds.
preview-failed = The renderer failed: { $message }
code-preview-edited-note = The preview draws the generated program, not your edits.
composite-python-readonly = Generated Python. Edit it or paste Python here to redraw the canvas, or select a diagram block to edit its Mermaid code.

code-toggle-mermaid = Mermaid
code-toggle-python = Python
code-toggle-fixed-hint = A Free Hand Canvas has Python code only
code-python-readonly = Generated Python. Edit it or paste Python here to redraw the diagram, or edit the diagram on the canvas or in the Mermaid code.
code-python-last-valid = # Generated from the last valid diagram (the Mermaid code has errors).
code-python-no-model = # No Python yet: the Mermaid code has no valid diagram.

paste-redraw-title = Redraw the canvas from the new code?
paste-redraw = Redraw
paste-keep = Keep old code
paste-becomes-flowchart = The document becomes a flowchart.
paste-count-nodes =
    { $count ->
        [one] { $count } node
       *[other] { $count } nodes
    }
paste-count-groups =
    { $count ->
        [one] { $count } group
       *[other] { $count } groups
    }
paste-count-edges =
    { $count ->
        [one] { $count } edge
       *[other] { $count } edges
    }
paste-count-elements =
    { $count ->
        [one] { $count } element
       *[other] { $count } elements
    }
paste-ignored =
    { $count ->
        [one] { $count } statement is left out
       *[other] { $count } statements are left out
    }
paste-errors =
    { $count ->
        [one] { $count } error: the canvas keeps the last valid diagram
       *[other] { $count } errors: the canvas keeps the last valid diagram
    }
paste-error-no-graph = No graphviz or diagrams graph found in this code.
paste-error-too-large = The code is larger than 10 MB.
python-edited-banner = Python edited.
python-apply = Apply to canvas
python-discard = Discard
paste-redrawn = Canvas redrawn from the new code
paste-cannot-draw = The code could not be drawn; the old code was kept

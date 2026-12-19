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

editor-foreign-title = Add a shape that is not Mermaid?
editor-foreign-message = Adding { $shape } breaks Mermaid standards, but Python (Diagrams) code will still be available. Is that okay?
editor-foreign-yes = Yes
editor-foreign-no = No
editor-foreign-refused = { $shape } cannot be added to a { $host } diagram: { $host } has no Python output, so a shape that is not Mermaid would be lost.
editor-foreign-not-supported = This action is not available for shapes that are not Mermaid.

composite-palette-connectors = Connectors
composite-connector-line = Line
composite-connector-arrow = Arrow
composite-connector-double-arrow = Double arrow
composite-connector-dotted-line = Dotted line
composite-connector-dotted-arrow = Dotted arrow
composite-connector-thick-line = Thick line
composite-connector-thick-arrow = Thick arrow
composite-connector-curved-line = Curved line
composite-connector-curved-arrow = Curved arrow
composite-hint-connector = drag from a shape or from empty canvas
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
code-preview-toggle = Preview
code-preview-close = Close preview
code-preview-show-hint = The window is too narrow for the preview. Make it wider to show it.
code-preview-mermaid-foreign = Mermaid cannot draw this diagram: it has shapes that are not Mermaid. Only the Python preview is available.
code-preview-python-unavailable = This diagram has no Python output to preview.
composite-python-readonly = Generated Python. Edit it or paste Python here to redraw the canvas, or select a diagram block to edit its Mermaid code.

code-toggle-mermaid = Mermaid
code-toggle-python = Python
code-toggle-opentofu = OpenTofu
code-toggle-mermaid-foreign-hint = A shape on the canvas is not Mermaid, so only the Python code shows everything. Delete that shape to use Mermaid again.
code-toggle-fixed-hint = A Free Hand Canvas has Python code only
code-python-readonly = Generated Python. Edit it or paste Python here to redraw the diagram, or edit the diagram on the canvas or in the Mermaid code.
code-python-last-valid = # Generated from the last valid diagram (the Mermaid code has errors).
code-python-no-model = # No Python yet: the Mermaid code has no valid diagram.
code-tofu-readonly = Generated OpenTofu, read-only for now. Change the diagram on the canvas or in the Mermaid code. Connectors are not generated yet.
code-tofu-last-valid = Generated from the last valid diagram (the Mermaid code has errors).
code-tofu-conflict = The saved OpenTofu settings are for another cloud than this diagram's preset, so no code is generated. Nothing was deleted.
code-tofu-future = This diagram's OpenTofu data comes from a newer Alpana. It is kept as it is; upgrade to generate code.
code-tofu-empty = Nothing to put in this file yet.
code-tofu-kept = Includes code kept in the diagram file that Alpana has not checked. Read it before you run it.
tofu-summary-ignored = Stored, not generated: { $names }
tofu-summary-title = Resources: { $count }
tofu-summary-kept-resource = Kept as written; the diagram shows it
tofu-summary-provider = Provider still needs: { $names }
tofu-summary-missing = Required: { $names }
inspector-tofu-secret-use = Use a secret variable
inspector-tofu-secret-remove = Remove the variable
inspector-tofu-secret-set = Read from a variable
tofu-summary-literal-secret = Secret typed as text, not written: { $names }
inspector-tofu-strict = Strictly align with OpenTofu
status-tofu-excluded = Not in OpenTofu: { $count }
inspector-tofu-relation = Relation
inspector-tofu-project-wide = This role applies to the whole project, not only the target.
inspector-tofu-relation-none = None
inspector-tofu-relation-dependency = Depends on
inspector-tofu-relation-network = Network traffic
inspector-tofu-relation-iam = IAM permission
inspector-tofu-relation-target = Load-balancer target
inspector-tofu-relation-event = Event trigger
inspector-tofu-relation-encryption = Encryption key
palette-infrastructure-connectors = Infrastructure Connectors
canvas-tofu-excluded = Not in OpenTofu
inspector-tofu-relation-reverse = Reverse direction
tofu-summary-cycle = Dependency cycle, not written: { $names }
code-tofu-files = Files
code-tofu-file-hint = Files share one draft. Switch files freely before applying. Add a .tfvars file to name resources from variable values.
code-tofu-added = Added by you
code-tofu-remove-file = Remove file
code-tofu-add-file = Add file
code-tofu-add-hint = terraform.tfvars
code-tofu-name-invalid = Use letters, digits, - _ . and end with .tofu, .tf, .tfvars or .tfvars.json.
code-tofu-name-taken = A file with this name exists.
code-tofu-unsaved = Unsaved draft
code-tofu-draft-label = No changes
code-tofu-edited = Edited
code-tofu-generated = Generated
code-tofu-edit = Edit
code-tofu-apply = Apply changes
code-tofu-discard = Discard draft
code-tofu-draft = Draft in progress. Changes across all five files stay here until you apply them.
code-tofu-needs-storage = Turn on "store layout in file" first, or the properties cannot be saved.
paste-tofu-secret = Typed secret replaced by a variable
paste-tofu-unsafe = Kept as written, and runs code or holds a likely secret
paste-tofu-cancel = Keep editing
paste-tofu-rollback = Roll back all files
paste-tofu-ignored = 0 ignored
paste-tofu-outdated = The diagram changed after you started editing. Redraw puts the draft's values back over those changes.
paste-tofu-becomes-kept = No longer drawn, kept as text
code-tofu-unsaved-draft = The OpenTofu edits you have not applied are not in the file
paste-tofu-empty = The draft has no declarations, so it would remove every resource. Delete them on the canvas instead.
paste-tofu-unapplied = Discard the OpenTofu edits you have not applied?
paste-tofu-stale = The diagram changed. Press Apply again to review it.
paste-tofu-refused = The diagram could not be redrawn: { $why }
tofu-summary-conflict = Only one allowed: { $names }
tofu-summary-to-fill = To fill in: { $names }

paste-redraw-title = Redraw the canvas from the new code?
paste-redraw = Redraw
paste-keep = Keep old code
paste-becomes-flowchart = The document becomes a flowchart.
paste-drops-foreign =
    { $count ->
        [one] { $count } shape that is not Mermaid becomes a node of the new drawing.
       *[other] { $count } shapes that are not Mermaid become nodes of the new drawing.
    }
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

redraw-title = Redraw Canvas?
redraw-message = Redraw Canvas will redraw everything from the code, so the positions of the elements will change. Continue?
redraw-yes = Yes
redraw-no = No
toolbar-auto-adjust = Auto-Adjust
toolbar-redraw-canvas = Redraw Canvas

# Canvas library and drawing controls
library-shapes = Shapes
library-layers = Layers
canvas-draw-item = Draw { $name }

inspector-field-tofu-region = AWS region
inspector-tofu-storage-warning = OpenTofu edits need layout storage. Enable it to save changes in this file.
inspector-tofu-enable-storage = Store layout in file
paste-tofu-added =
    { $count ->
        [one] { $count } added
       *[other] { $count } added
    }
paste-tofu-updated =
    { $count ->
        [one] { $count } kept in place
       *[other] { $count } kept in place
    }
paste-tofu-removed =
    { $count ->
        [one] { $count } removed
       *[other] { $count } removed
    }
paste-tofu-modules =
    { $count ->
        [one] { $count } module drawn as a group
       *[other] { $count } modules drawn as groups
    }
paste-tofu-kept =
    { $count ->
        [one] { $count } kept as text
       *[other] { $count } kept as text
    }
paste-tofu-resources =
    { $count ->
        [one] { $count } resource drawn
       *[other] { $count } resources drawn
    }
code-tofu-open-file = Open file from disk…
code-tofu-file-menu = File actions
code-tofu-opened = Loaded { $count } file(s) into the draft. Review them, then Apply changes.
code-tofu-opened-skipped = Loaded { $count } file(s) into the draft. Skipped (not UTF-8 text, too large, or not a .tofu, .tf, .tfvars or .tfvars.json name): { $skipped }

# Application shell: export, Markdown containers, welcome screen.

export-title = Export diagram
export-choose = Choose a format:
export-pdf = PDF document
export-markdown = Markdown (.md)
export-cancel = Cancel
export-foreign-hint = A shape on the canvas is not Mermaid. Delete it to export Mermaid, or export Python.
export-tofu-draft = You have OpenTofu edits that are not applied. Export uses only the applied diagram.
export-tofu-loss-title = Export Mermaid without the layout block?
export-tofu-loss = A Mermaid export leaves out the layout block. Every OpenTofu property, link and kept block stays in your Alpana file but is not in this export.
export-tofu-loss-accept = Export anyway
export-tofu = OpenTofu files (folder)
export-tofu-none = There is no OpenTofu code to export.
export-tofu-confirm-title = Write into a folder that already has files?
export-tofu-fmt-title = Format with tofu fmt?
export-tofu-formatting = Formatting the files with tofu fmt…
export-tofu-fmt-cancel = Cancel (write as generated)
export-tofu-fmt = Run tofu fmt over the five files before writing? If it fails, the files are written as generated.
export-done = Exported { $path }
export-failed = Export failed: { $reason }
export-nothing = Nothing to export
export-markdown-unavailable = Markdown export needs a Mermaid diagram, not a mixed canvas
copy-markdown-done = Copied the diagram as Markdown
copy-markdown-unavailable = Copy as Markdown needs a Mermaid diagram, not a mixed canvas

md-no-blocks = { $name } has no Mermaid diagram: no fenced block marked mermaid was found
md-picker-title = Open a diagram from { $name }
md-picker-subtitle = This file has { $count } Mermaid diagrams.
md-block-of = Open block { $index } of { $count }
md-open-all = Open all
md-cancel = Cancel
md-empty-block = (empty block)
md-opened-block = Opened block { $index } of { $count } from { $name }
md-saved-block = Saved block { $index } in { $name }
md-save-failed = Save failed: { $reason }
md-block-gone = Block { $index } is no longer in { $name }. Reopen the file and pick the block again.
md-block-changed = { $name } changed on disk: its Mermaid blocks are different now. Reopen the file to continue.
md-block-closes-fence = The diagram contains a line that would close the Markdown fence, so it cannot be saved into { $name }.

welcome-origin = Named after আলপনা (Alpana), the Bengali folk art of freehand white patterns painted with rice-flour paste on the floor.
# Shown when no installed font can draw the Bengali script.
welcome-origin-plain = Named after Alpana, the Bengali folk art of freehand white patterns painted with rice-flour paste on the floor.
welcome-start = Start
md-open-block = Open
export-python-graphviz = Python (graphviz)
export-python-diagrams = Python (Diagrams)

# Preview tab (ADR-0022)
preview-tab-missing-assets = The Mermaid files for the preview were not found.
preview-tab-error = Mermaid could not draw this text: { $error }
preview-tab-timeout = The preview took too long and was stopped.
preview-tab-too-large = This document is too large to preview.
preview-tab-html-labels = Some labels are not shown in this preview.
preview-tab-raster-failed = The preview picture could not be drawn.
preview-tab-caption = Drawn by Mermaid's own library, so layout and styling match it. Labels are plain text.
preview-tab-fit = Fit

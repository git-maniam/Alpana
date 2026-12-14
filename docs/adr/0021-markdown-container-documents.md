# 0021: Markdown container documents

**Status:** accepted

## Context

Mermaid diagrams are mostly written inside Markdown files (READMEs, notes, docs), often several to a file. Alpana opens such a file as a container: each Mermaid fence is a diagram that the canvas and Code tab edit like a `.mmd` document (spec §7 File menu, §11).

## Decisions

1. **Detection.** `alp_io::markdown::scan` finds fenced code blocks (CommonMark: three or more backticks or tildes, up to three spaces of indent, a closing fence of the same character and at least the same length, an unterminated fence runs to the end of the file) whose info string starts with the word `mermaid` or `mmd` (case-insensitive; `mermaid {theme: dark}` qualifies, `mermaidish` does not). Fences of other languages are tracked so a Mermaid fence quoted inside them is not a block. Fences inside block quotes and list items are not recognised. A leading BOM and CRLF line endings are handled.
2. **Block identity is the ordinal** in `scan`'s result. There is no id in the file and nothing is added to it. The ordinal is valid for one text; after every write-back the host rescans and keeps the open block by ordinal. A block added or removed above the open one by an outside edit changes what the ordinal points to, so the host reloads the container and asks the user to pick the block again when the count changed.
3. **Write-back goes through `replace_block`.** It splices the new diagram text over the block's body range and nothing else, so prose, other blocks, the fences, the BOM and line endings stay byte-identical. The new text is converted to the block's line ending, and a body equal to the current one returns the text unchanged. The layout sidecar (`%% @alpana v1`) lives inside the block body like any other comment.
4. **Export.** `export_block(body, title)` produces the fence for Copy as Markdown and Export as Markdown: an optional `### title` heading, then a backtick fence longer than any backtick run in the body, the `mermaid` info string and LF line endings. It carries no brand decoration (Appendix F.11).
5. **Document type.** The bundle registers `net.daringfireball.markdown` with role Editor and rank Alternate, so Alpana is offered in Open With but never becomes the default Markdown handler.

## Consequences

Saving a container never reformats the Markdown around a diagram. Two edits by different tools to different blocks merge cleanly in version control. A body that itself contains a line closing the fence cannot be written back safely; Mermaid text has no such line, and the host rejects one if it appears.

# 0020: PDF export through svg2pdf and usvg text

**Status:** accepted

## Context

Export needs a PDF that stays vector and keeps labels as text. PNG already exists as a GPU readback of the canvas.

## Decisions

1. **PDF is made from the SVG the renderer already writes.** `alp_export::pdf::svg_to_pdf(svg)` parses the SVG with usvg and writes one page with svg2pdf. The page is the SVG's size, which is the diagram's bounds. No second renderer is kept in step with the first.
2. **Text stays text.** usvg's `text` and `system-fonts` features (enabled in `alp-export` only) resolve labels against the system fonts, and svg2pdf embeds the used glyphs as subset fonts. A label whose font is missing falls back to the system sans-serif.
3. **PNG stays a GPU readback of the canvas,** so it matches the screen exactly, including appearance and zoom. It is not rendered from the SVG.
4. **svg2pdf 0.13.0 (usvg 0.45) is used, so two usvg versions are in the tree.** `alp-icons` uses resvg 0.51 (usvg 0.51); no svg2pdf release matches it (krilla-svg needs 0.47). Both are pure Rust, with no macOS API beyond what the rest of the tree uses. Move svg2pdf up when a release adopts a newer usvg, and drop the duplicate.

## Consequences

The SVG writer must keep emitting only what usvg supports. Fonts that are not installed on the exporting Mac are substituted, as in the SVG export.

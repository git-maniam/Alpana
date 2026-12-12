# QA test plan: functional sweep of Alpana (after M-HLD)

Goal: find real defects, log them (`docs/QA_BUG_LOG.md`), fix them in the next pass. **A bug is logged
only when it was reproduced by a failing check or seen in a captured screenshot; each entry
carries its evidence.** Nothing here is fixed during the sweep.

Method, in order of reliability:

1. **Headless sweeps** (`crates/alp-ui/tests/qa_*.rs`, `#[ignore = "qa"]`, run with
   `cargo test -p alp-ui --test qa_<area> -- --ignored --nocapture`). They drive `Editor::dispatch`,
   the same path the canvas takes, and *collect* findings in a report instead of stopping at the
   first assertion. Reports land in `target/qa/<area>.md`.
2. **egui_kittest** pointer/keyboard checks for widgets (palette search, tabs strip, code editor).
3. **Screenshot sweeps** with the `ALPANA_SCREENSHOT` hook: every type in light and dark, the
   gallery, the About window, the inspector, the Problems dock. Looked at by eye / pixel checks.
4. **Real-app automation** (osascript, `screencapture`) only if the machine allows it (probe result in the log).
5. **Static review** of menu/shortcut wiring where the native menu cannot be driven.

## Areas and cases

| # | Area | Cases |
|---|------|-------|
| A | Palette, every kind | Every `AddElement` item drops on a blank document of its kind without error or panic; the source still parses; element count +1; undo restores the text byte for byte; redo re-applies; unique item ids; non-empty names; an icon scene exists; search by name/alias finds the item |
| B | Labels | Edit every created element's label to: empty, spaces, quotes, brackets, `%%`, Mermaid keywords (`end`, `graph`, `subgraph`), unicode/emoji, 300 chars, newlines; the document must stay valid and the label must round-trip |
| C | Edit operations | Connect (all pairs, self-loop), delete (every element), duplicate, move/resize (`SetRects`), reparent, insert-in-edge, reconnect; after each: no errors, undo restores; unchanged document re-saves byte-identical |
| D | Inspector | Every schema field of every kind: set each enum option, bool both ways, int at min/max/out-of-range, text with odd characters, colour; no panic, no invalid document |
| E | View | Zoom in/out limits, fit, actual size, zoom on empty canvas, pan, NaN/zero-size guards |
| F | Gallery | Every card, template and vendor variant: starter parses, no diagnostics at error level, preview scene is non-empty; search by name/synonym; category filter counts |
| G | Menus and shortcuts | Every menu item has a handler; duplicate accelerators; items that should be enabled/disabled |
| H | Tabs | open/switch/close/dedupe logic (Doc model), palette follows the tab, dirty state per tab |
| I | Files | Every corpus file: open, `save_text` equals the source, canvas has elements, re-open of the saved text is stable; BOM, CRLF, empty file, only a layout block, bad layout hash, 10 MB limit, binary junk |
| J | Export | SVG, PNG and Mermaid+icon-packs for every kind: well-formed, non-empty, no brand decoration |
| K | Code tab | Typing, completion popup edge cases, hover, quick fixes, Problems panel |
| L | Appearance | Every kind in light and dark: text/lines visible (pixel contrast check on the canvas region) |
| M | Architecture (HLD) | Every bundled icon resolves and rasterizes; palette scope and de-duplication per vendor; layout fuzz (frames never cross, no panic); connectors and their styles; export packs |
| N | Robustness | Seeded random operation sequences per kind with undo-all must return the original text; no panics |
| O | Performance | 500-node load and layout time, frame cost with many shapes, tab switch cost |

## Reporting

`docs/QA_BUG_LOG.md`: ID, severity (S1 crash/data loss, S2 wrong result, S3 cosmetic), area, steps,
expected, actual, evidence (test name or screenshot path), status `open`.
Checks that pass are summarised per area so the coverage is visible.

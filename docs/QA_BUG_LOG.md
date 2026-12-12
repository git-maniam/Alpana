# QA bug log: functional sweep (2026-12-12)

Every entry was reproduced by a failing check in `crates/alp-ui/tests/qa_*.rs` (run with
`cargo test -p alp-ui --test qa_<area> -- --ignored --nocapture`, raw reports in `target/qa/`) or
seen in a screenshot. Nothing was fixed. Severity: S1 crash/data loss, S2 wrong result, S3 minor.

## Open bugs

| ID | Sev | Area | Summary | Status |
|----|-----|------|---------|--------|
| QA-001 | S2 | Inspector / Agentflow | Setting an Agentflow **edge** `line` (dotted, thick, invisible) or `start_marker` (arrow, circle, cross) or `end_marker` (none, circle) makes `plan_edits` produce text that does not parse back to the expected model. Debug builds panic (`document.rs:790`); release falls back or errors. Steps: open Agentflow starter, select an edge, change Line to Dotted. Evidence: `qa_misc::inspector_fields`, `target/qa/inspector.md`. | **FIXED.** Dialect `edge_operators` list (Agentflow: `-->`, `-.-`, `--x`); a style change snaps to a valid operator or is refused; the inspector offers only valid choices. Edges with an inline label (`-- text -->`) are now restyled by editing the two link tokens (solid, thick, dotted, markers; not invisible or longer lengths, which still regenerate). |
| QA-002 | S2 | Palette / Flowchart family | Dropping the palette items `shape:icon` and `shape:img` fails with "the edit could not be verified" in Flowchart, Grid Layout, Swimlanes and Agentflow, on the starter and on a header-only document. Evidence: `qa_palette::palette_every_item_every_kind`. | **FIXED.** Icon and image palette items now start with a placeholder `icon:` / `img:` value so they read back as icon/image nodes. |
| QA-003 | S2 | Labels / Event Modeling | Editing a label to text with a line break stores `line1Line2` (the break is replaced by nothing, so words fuse). Evidence: `qa_palette::labels_roundtrip`, kind `eventmodeling`. | **NOT A BUG (retracted).** Event Modeling entities are identifiers; `entity_from_label` camel-cases words on purpose. |
| QA-004 | S2 | Palette / Quadrant | Dropping the `grid` palette item rewrites the whole document (`fell_back`, canonical regeneration) instead of a minimal edit, breaking the "one edit changes only the affected lines" invariant. Evidence: `qa_palette::palette_every_item_every_kind`. | **FIXED.** Dropping `grid` when axes and all four labels exist is now refused with a message instead of regenerating the file. |
| QA-005 | S3 | Labels | A label with a line break is silently flattened to a space in User Journey, Timeline, Kanban and ZenUML (no message to the user). Sequence, Use Case and Block store `<br/>`. Evidence: `qa_palette::labels_roundtrip`. | **BY DESIGN.** Those syntaxes are single-line; no change. |
| QA-006 | S3 | Palette / Architecture | 80 palette item ids occur more than once in the Architecture palette (25 Azure, the rest AWS and GCP, e.g. `gcp:bigquery`, `azure:10245-icon-service-key-vaults`), so search, arming and "recent" cannot tell the entries apart. Not checked: whether the repeats sit in different sections on purpose. Evidence: `qa_palette::palette_every_item_every_kind`. | **NOT A BUG (retracted).** All 80 repeats are one item listed in a vendor's Common section and again in its category section. |
| QA-007 | S3 | Robustness | Out-of-range integers reach the engine: Grid Layout `row`/`column` = `i64::MIN` panics ("attempt to negate with overflow"), Packet field `end` = `i64::MAX` panics ("attempt to add with overflow", `packet/edits.rs:164`). Release builds would wrap. The inspector's min/max is not enforced in `apply_inspector_edit`. Evidence: `qa_misc::inspector_fields`. | **FIXED.** Saturating arithmetic in Packet `end`; `unsigned_abs` in Grid Layout coordinates. |
| QA-008 | S3 | Zoom | `Camera::zoom_about` with a NaN or infinite screen point sets the origin to NaN/inf and the canvas is lost. NaN zoom factors and `fit` on degenerate rectangles are handled. Evidence: `qa_misc::camera`. | **FIXED.** A non-finite zoom anchor is treated as the viewport origin. |
| QA-009 | S3 | Blank document | In a document with no header, the first dropped shape creates `flowchart TD`; undo restores "flowchart TD" rather than the blank text (seen with the Grid Layout header-only case, whose header keyword list is empty). Evidence: `qa_palette` (54 `grid_layout` entries). | **BY DESIGN.** Undo lands on an empty `flowchart TD`, the document stays a flowchart; no change. |
| QA-010 | S3 | Menus (static review) | The menu bar has no Edit menu (Undo, Redo, Select All, Duplicate, Delete) and View has no Zoom In, Zoom Out or Actual Size; those exist only as keys handled by the canvas (`view/mod.rs:737-767`), so they cannot be discovered. `main.rs:228` says Undo/Copy/Paste are left out on purpose, so this is a design gap, not a defect in wiring. | **PARTLY FIXED.** View menu now has Zoom In (⌘=), Zoom Out (⌘-) and Actual Size (⌘0). The Edit menu stays out on purpose (it would swallow ⌘C/⌘V/⌘Z before egui). |
| QA-011 | S3 | Edit | Duplicating a lone connector (flowchart/swimlane/agentflow edge, sequence message, class/ER/requirement relation, state transition, use case relation) returns the error "nothing to do" and shows it as an error banner. | **NOT A BUG (retracted).** On the canvas an edge-only selection is not duplicable and nothing happens; the error came only from dispatching the action directly. |
| QA-012 | S2 | Render / Timeline | In the first corpus example (`corpus/timeline/001-an-example-of-a-timeline.mmd`, light) the "LinkedIn" and "Twitter" event labels are white on pale lilac boxes and almost unreadable; the vertical connector lines run through the Facebook, Google, LinkedIn and Twitter labels instead of stopping at the box. Dark mode shows the same line overlap. Evidence: `shots/timeline-light.png`, `timeline-dark.png` (viewed). | **FIXED.** The dashed connector is drawn behind the events; an event label with poor contrast (< 3:1) uses the text colour. Verified in a screenshot. |
| QA-013 | S2 | Render / Block | A block label containing `&nbsp;&nbsp;&nbsp;` draws the entities literally ("&nbsp;&nbsp;&nbsp;") in the arrow-shaped block of `corpus/block/001-introduction-to-block-diagrams.mmd`; Mermaid shows spaces. Evidence: `shots/block-light.png` (viewed). | **FIXED.** `display_text` decodes `&nbsp;`, `&amp;`, `&lt;`, `&gt;`, `&quot;`. Verified in a screenshot. |
| QA-014 | S3 | Render / Gantt | In dark mode the section label ("Section") is grey on the olive band and almost unreadable (`corpus/gantt/001-a-note-to-users.mmd`). Found in the follow-up sweep. | **FIXED.** The label uses black or white when the theme text colour has under 3:1 contrast on the band. Verified in a screenshot. |

## Checked and not a bug
- Refusals with a reason (a second start or end state, a duplicate requirement name, second axis labels in Quadrant, deleting a Gantt task another task depends on, deleting GitGraph `main`) leave the text unchanged and undo cleanly.
- Quadrant "Blank Quadrant" starter is empty on purpose.
- Label rejections with a message (class, ER alias, journey empty name).

## Follow-up sweep (second pass)
- PNG export at 1x and 2x for all 33 kinds: right size, not blank (33 checks, no finding).
- Completion and hover at every character position of the starters, multi-byte text and up to 3 corpus files per kind, plus diagnostic spans: no panic, every replace range valid (162 checks, no finding).
- Visual doubts: ER `LINE-ITEM` looks like a font artifact of the `neo` look, not a border clash (not confirmed, not logged); Packet text is small only because fit-to-view picks 48 %, as expected; Gantt dark section label was a real defect (QA-014, fixed).
- The 12 kinds without a parser open to an empty canvas with the lotus placeholder, as CLAUDE.md describes.
- Tabs (`switch_to`, `close_tab`, `open_path` dedupe), the About window and the native menu were reviewed by reading the code only; no defect found, but no automated check exists because they live in the `alp-app` binary (windowing, native dialogs). Real pointer and keyboard driving of the running app was not done.

## Coverage summary
- palette: passed checks: 10801 findings: 174 
- labels: passed checks: 483 findings: 118 
- edits: passed checks: 655 findings: 45 
- camera: passed checks: 27 findings: 2 
- inspector: passed checks: 3138 findings: 11 
- gallery: passed checks: 55 findings: 1 
- files: passed checks: 856 findings: 0 
- fuzz: passed checks: 126 findings: 0 

"findings" above are raw sweep output; most are refusals with a message that the sweep could not tell
from errors (see "Checked and not a bug"). Only the table above was triaged as bugs. Files: 837 corpus
files re-save byte-identical and 18 odd inputs (BOM, CRLF, junk, deep nesting, 10 MB) cause no panic.
Random operation sequences with undo-all (6 seeds per kind) return the original text for every kind.

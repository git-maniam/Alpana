# CR-013: audit of deferred and open product items

Date: 2026-12-19. Source: [TODO.md](../TODO.md) section 4. Scope: audit and reconcile, **no feature work**. Nothing here changes behaviour.

**How to read it.** Status is one of:
- **DONE**: built, with a pointer.
- **BY DESIGN**: Mermaid 12.3 rejects it or the kind documents it as unsupported on purpose.
- **OPEN**: not built.
- **NOT VERIFIED**: a search of code and tests found no evidence either way. This is not a claim that it is missing.

Items were found by read-only searches of the code, each kind's `//!` header, Appendix G and the git log. Only the items marked *(checked)* were confirmed by hand here. The rest come from those searches and should be re-checked before work starts on them. "Proposed priority" is a suggestion for the owner: **P1** affects correctness or data safety, **P2** a visible editing gap, **P3** polish or by-design.

## 1. Per-kind deferred canvas, parser and inspector features (Appendix G.1)

| Kind | Item | Status | Evidence | Proposed |
|---|---|---|---|---|
| Sequence | Palette items for autonumber, title, link, create, destroy | DONE 2026-12-20 (CR-014) | the parser reads them (`sequence/stmt.rs:65-74`); `sequence/palette.rs` has none | P2 |
| Sequence | "Surround with" fragment (⌥⌘L) | DONE 2026-12-20 (CR-015) | `sequence.rs:31-34` header | P2 |
| Sequence | Box membership by drag | DONE (CR-020) | `place.rs` `participant_move`, `edits_cmd.rs` `set_box`; tests in `tests_edits.rs`, `tests_canvas.rs` | P3 |
| Sequence | Box inside a fragment; moving a branch alone; message after create/destroy; math and markdown text; `mirrorActors`/`wrap` keys | NOT VERIFIED | no test found | P3 |
| ZenUML | Stereotype and width fields DONE (CR-025); `group`, `ref`, `====` dividers stay OPEN | PARTLY | `zenuml.rs:33-35`; `zenuml/palette.rs:262` has branch dividers only | P3 |
| ZenUML | `{` on the next line; `}` and `else` on separate lines | BY DESIGN | parser-level, `zenuml.rs:36` | P3 |
| ZenUML | Assignment-type editing DONE (CR-025) | DONE | variable edit at `zenuml/tests_edits.rs:64`; type editing not evidenced | P3 |
| ZenUML | Re-nesting by drag; comments and markdown; activation bars for block-less calls; moving head participants | NOT VERIFIED | no test found | P3 |
| GitGraph | Lane reorder by drag DONE (CR-024: writes `order:`). Still OPEN: drag to empty space creates a branch (needs a canvas gesture that ends a connector on nothing); rotated commit labels; per-branch theme variables | PARTLY | `gitgraph.rs:37-40` header; lane order set through `SetProperty` only | P3 |
| Gantt | `topAxis` | BY DESIGN *(checked)* | Mermaid 12.3 fails on it; refused with diagnostic `gantt-top-axis` (`gantt/tests.rs:195`) | n/a |
| Gantt | Live today line and date picker | DONE 2026-12-20 (CR-016) |
| Gantt | `click` through the canvas; ids outside `[\w-]`; several statements per line | OPEN | `gantt.rs:30-33` header; `todayMarker` is an inspector field only | P2 (today line, date picker) |
| Gantt | Browser time zone | BY DESIGN | UTC on purpose, `gantt.rs:19-21` | n/a |
| Timeline | Styling through the canvas; Connect | OPEN / BY DESIGN | `timeline.rs:37`; Connect returns `Unsupported` (`timeline/tests_canvas.rs:284`) | P3 |
| User Journey | `journey title X` on one line | DONE 2026-12-20 (also Timeline) |
| User Journey | `accTitle` and `accDescr` in the inspector DONE (CR-023, also Timeline); styling stays OPEN | `journey.rs:24-25`; `journey/parser.rs:235` still errors | P3 |
| Kanban | `:::class` and `::icon()` lines; `)`/`))` node openers; markdown strings; styling and Connect | OPEN / BY DESIGN | `kanban.rs:23-26` | P3 |
| Kanban | "+ Add task" slot | DONE | `kanban/place.rs:194`; `kanban/tests_canvas.rs:239` | n/a |
| Event Modeling | Drag a frame to another lane | DONE 2026-12-20 (CR-019) |
| Event Modeling | Code editor for data blocks; edit entity, note and GWT on the canvas | OPEN (Mermaid draws no entity, note or gwt) | `eventmodeling.rs:16,33-34`; `eventmodeling/slot.rs:7` | P2 |
| Event Modeling | `title`, `accTitle`, `accDescr` in the body | BY DESIGN | Mermaid 12.3 rejects them, `eventmodeling.rs:27` | n/a |
| Event Modeling | Lane headers inside the fit bounds | VERIFIED 2026-12-20 (`auto_layout` sets the extent from x = 0 over all lanes) | `eventmodeling/scene.rs:121` computes an extent; not confirmed to cover headers | P3 |
| Packet | Wrapped field: every row is a hit target | DONE *(checked)* | `packet/layout.rs:173` (`geo.parts`), `alp-canvas/src/view/mod.rs:686,764`, `packet/tests.rs:283`. The `//!` header said otherwise; corrected in this change | n/a |
| Packet | `#` comments, semicolons, several fields on a line | BY DESIGN | Mermaid rejects them | n/a |
| Packet | Resize shifts later fields instead of refusing | BY DESIGN | documented in `packet.rs:24` | n/a |

## 2. Older M4 and M5 gaps (Appendix G.2)

| Item | Status | Evidence | Proposed |
|---|---|---|---|
| Oracle ignores a rendered syntax-error diagram | DONE *(checked)* | `tools/oracle/render.mjs:27-28,53` rejects it; the old claim is stale | n/a |
| Class members table editor | DONE 2026-12-20 (CR-018) |
| Class member dragging | DONE (CR-028: drag a row of the selected class within its compartment) | `class.rs:33`; `class/rows.rs` | P2 |
| Use Case: icon actors drawn as plain figures | DONE (CR-022): `awesome`, `business` and bundled-pack `icon` looks; Font Awesome codes are not bundled | `usecase/scene.rs` `actor_look` | P3 |
| Block: drag into an exact cell | DONE (CR-021) | `block/place.rs` `mv` pads with `space` up to an empty cell; tests in `block/tests.rs` | P3 |
| Grid Layout: placement-map writes DONE (CR-026: a drag writes `config.grid.placements`); Normalise grid DONE (CR-027: Arrange renumbers rows and columns compactly); line hops stay OPEN | PARTLY | `grid_layout.rs:32` | P3 |
| Agentflow: extra-metadata key editor | DONE 2026-12-20 (node "Extra metadata" rows) | `agentflow.rs:43` | P3 |
| Gallery: Paste from Clipboard | DONE 2026-12-20 (`2911e8d`, `02c827f`; tried in the app, screenshot checked) | `gallery.ftl` `gallery-paste-*` | done |
| Gallery: Blank, Example, Tutorial choices | Blank and Example DONE 2026-12-20 (CR-017); Tutorial DONE 2026-12-21 (CR-029: the example with `%%` comments under its header) | `alp-ui/src/gallery.rs` `tutorial_text` | P2 |
| Mermaid 12.3 has no grid renderer, so the oracle checks syntax only | BY DESIGN | upstream limit; `tools/oracle/package.json:7` | n/a |
| ZenUML oracle is weak; a self-check stands in | OPEN | `zenuml.rs:51` | P3 |
| Gantt date arithmetic is unit-tested in UTC only | PARTLY | `gantt.rs:21,35` | P3 |
| Canonical regeneration fallbacks (rarer edits rewrite the body) | PARTLY | listed in each kind's `//!` header | P3 |

## 3. Enterprise HLD open items ([docs/ENTERPRISE_HLD_SPEC.md](ENTERPRISE_HLD_SPEC.md) section 15)

| Item | Status | Evidence | Proposed |
|---|---|---|---|
| **Step-7 bookmark says "step 7 has not been started"** | STALE *(checked)* | the same table marks steps 8, 9 and 10 done; git log `26f9a9f`, `edc196a`, `71925d6` built step 7. The bookmark is annotated in this change | n/a |
| O1, O3, O12 | DONE | resolved in spec sections 2.4 and 2.5; short codes decided 2026-12-11 | n/a |
| O2 Azure Key Vault icon numbering | OPEN | `diagrams-map.tsv:700`; needs the owner to check in the picker | P3 |
| O4 No general Microsoft Entra ID icon | OPEN | only specific Entra icons | P3 |
| O5 AWS licence for bundled icons | OPEN, owner | bundled by the owner on 2026-12-14; no written permission | **owner** |
| O7 re-check the `architecture-beta` pin per Mermaid bump | OPEN, ongoing | `tools/oracle/package.json:7` | n/a |
| O8 canvas-only styles lost outside Alpana | BY DESIGN | accepted risk, ADR-0015 | n/a |
| O9 Mermaid 13 layout keys | CONDITIONAL | pin is still 12.3.0; only on an upgrade | n/a |
| O10 spec section 12.24 to match the 12.3 grammar | NOT VERIFIED | `Alpana_Specification.md:2041` | P3 |
| O11 Google icon set has no AlloyDB | OPEN *(checked)* | no `alloydb` entry in the generated icon packs | P3 |

## 4. M9 release polish ([docs/RELEASING.md](RELEASING.md), [docs/EXECUTION_PLAN.md](EXECUTION_PLAN.md))

| Item | Status | Evidence | Who |
|---|---|---|---|
| Developer ID signing, hardened runtime, notarize and staple | DONE | `xtask/src/main.rs:360-361`; `docs/EXECUTION_PLAN.md:157` | repo |
| Release notes 0.1.0 | DONE | `docs/RELEASE_NOTES_0.1.0.md` | repo |
| Local tag `v0.1.0` | DONE *(checked)* | `git tag -l`. A GitHub release is not verified | repo |
| Direct download only; the 10.12 gate is obsolete | DONE | `docs/RELEASING.md:3`; ADR-0018 | repo |
| DMG background artwork | OPEN | no background step in `xtask` | repo, P3 |
| Preview as a WKWebView tab (ADR-0022) | OPEN | `docs/EXECUTION_PLAN.md:177,181`. The Code tab now has a preview pane, so check what is left before planning | repo |
| Trademark and name search; domain | OPEN | `docs/RELEASING.md` "Before the first release" | **owner** |
| GitHub release and publish | OPEN | `docs/RELEASING.md` step 6 | **owner** |
| AWS icon rights (same as O5) | OPEN | `docs/EXECUTION_PLAN.md:181` | **owner** |
| By-eye checks: Finder icon, PDF in Preview, VoiceOver | OPEN | needs a person at the app | **owner** |

## What this changes

- No behaviour changed.
- Corrected in code comments and docs: the Packet header (hit targets), and the HLD step-7 bookmark.
- Proposed order if the owner wants to act on the audit: **P2 first**. Sequence palette items and Surround with, Event Modeling canvas edits, Gantt today line and date picker, the Class members editor, and gallery Paste from Clipboard. Each is a separate change with its own plan.
- The owner-only items are in the "Who" column and in section 3 (O5).

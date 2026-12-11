# UI overhaul: design spec

Toolkit stays egui/eframe on glow. Colours only through semantic tokens (`resources/brand/tokens.json` → `alp-ui/src/theme/brand.rs`); no hex elsewhere.

## A. Problems found
1. Whole UI is in Trebuchet MS (`load_fonts` in alp-app/src/main.rs). Spec F.7: UI uses the system font; only diagrams use Trebuchet. Canvas text uses `Proportional` (`alp-canvas/src/paint.rs:88`, `measure.rs:34`).
2. Canvas selection nearly invisible: `canvas_colors()` in `editor/ui.rs` uses `selectionFill` (14 % alpha) for outlines, handles, marquee, minimap viewport.
3. Dot grid nearly invisible (`paint_grid` multiplies `gridDot` by 0.35).
4. Code editor paints `extreme_bg_color`, not `editorBg`; gutter uses `faint_bg_color` and a hard line.
5. Toolbar unstructured: full-height separators, text "View" menu, ComboBox for appearance; tabs visible behind gallery. Spec asks for 44 pt.
6. Status bar is plain labels; spec asks "Flowchart · TD · n nodes · ✓ Valid Mermaid ⓘ0 ⚠0 ✖0" at 22 pt.
7. Problems panel: empty state unstyled; `ProblemsPanel::new()` lacks `.ok_color`; loose rows.
8. Inspector: labels above fields, default CollapsingHeader indent line, two `selectable_label`s for Element/Diagram.
9. Gallery: cards `panel_bg` on `panel_bg`, same radius everywhere, bare badges, no creeper band (§7.2/F.5).
10. No empty-canvas state (§7.8); read-only notice is a raw `colored_label` that pushes the canvas down.

## B. Foundation step (lands first)
Files: `resources/brand/tokens.json`, `crates/alp-ui/src/theme/{mod.rs,tests.rs,chrome.rs (new)}`, `crates/alp-ui/src/toolbar.rs`, `crates/alp-canvas/src/{lib.rs,paint.rs,measure.rs}`, `load_fonts` in alp-app main.rs.

**New tokens** (both `light` and `dark` tables; `build.rs` picks them up; add to `accessors!` in `theme/mod.rs`): `cardBg` (#FFFFFF / #353535), `separator` (#DCDCDC / #3A3A3A), `accentSoft` (vermilion@10 / vermilionDark@16), `focusHalo` (vermilion@28 / vermilionDark@35), `gutterBg` (#F3EEE3 / #261F1B), `lineNumber` (#8A8174 / #857A6E), `currentLine` (ricePaper2@45 / earth2@45), `brandBand` (terracotta@30 / rice@22; gallery creeper band only). Add contrast pairs to `PAIRS` in `theme/tests.rs`: lineNumber/gutterBg ≥ 3.0, textPrimary/cardBg 4.5, textSecondary/cardBg 4.5, accent/cardBg 3.0; failures go to `KNOWN_EXCEPTIONS`, never tweak brand hex.

**Scales** (pub consts in `theme/mod.rs`): type CAPTION 10, SMALL 11, BODY 13, TITLE 15, DISPLAY 20 (TextStyle::Heading), MONO 12. Spacing S1..S7 = 2,4,6,8,12,16,24. Radii RADIUS_SM 4, CORNER_RADIUS 6 (a test asserts 6), RADIUS_LG 8, RADIUS_XL 10.

**`Theme::style()`:** `noninteractive.bg_stroke` = 1 px separator; `indent_has_left_vline=false`; `collapsing_header_frame=false`; menu radius LG, window radius XL; `menu_margin 6`, `window_margin 12`; `button_padding (8,4)`; keep `item_spacing` and `interact_size` unchanged (journey tests click at fixed coordinates); `interaction.tooltip_delay = 0.35`.

**`theme/chrome.rs` helpers** (colours via `Theme` only): `panel_frame`, `bar_frame` (panel_bg_alt, margin 12×6), `card_frame(theme, selected, hovered)`, `section_header(ui, theme, text, upper)` (must emit exactly the label text given), `hairline`, `vdivider(ui, theme, h)`, `segmented(ui, theme, id, items: &[(Option<ToolIcon>, &str)], selected, icon_only) -> Option<usize>` (one `WidgetInfo::selected(Button, .., label)` per segment), `pill(ui, theme, text, fg, bg)`, `empty_state(ui, theme, icon, title, detail)` (title is a real label), `focus_ring(painter, rect, theme)`.

**`toolbar.rs`:** `paint_icon` becomes `pub fn paint_icon(painter, icon, rect, stroke)`; add `pub fn icon_only(ui, icon, tooltip, selected) -> Response` (28×24; transparent rest, control_hover hover, control_active pressed, accentSoft + accent glyph when selected, focus_ring on focus; widget label = tooltip). New icons: SidebarLeft, SidebarRight, Minimap, Grid, Problems, Sun, Moon, Auto, Search, Close, ChevronDown, ChevronRight, Check, Plus, Folder.

**Fonts:** `pub const DIAGRAM_FONT: &str = "alp-diagram"` and `pub fn diagram_font(ctx, px) -> FontId` in alp-canvas (Name family only if `ctx.fonts(|f| f.families())` contains it, else Proportional, so kittest works). Use it in `paint.rs:88` and `measure.rs:34`. In `load_fonts` register Trebuchet under `Name("alp-diagram")`; put the system UI font first in Proportional (`/System/Library/Fonts/SFNS.ttf`, fallback `HelveticaNeue.ttc` if the variable font renders wrong).

## C. Work packages (parallel after the foundation lands)

### WP-1 App shell — `crates/alp-app/src/main.rs` (`App::ui` only), `crates/alp-ui/src/theme/preview.rs`
1. Toolbar: `Panel::top("toolbar").frame(bar_frame).exact_size(44)` + bottom hairline. `segmented` [Canvas|Code] icon+label; `vdivider`; `segmented` icon-only [Select|Hand] tooltips "Select (V)"/"Hand (H)"; `vdivider`; `icon_only` Fit ("Zoom to Fit ⇧⌘1"), ActualSize, read-only zoom `pill` "100%"; `vdivider`; `icon_button` Auto-arrange (keep label), `icon_only` Export ("Export SVG…"). Right: `icon_only` toggles Grid ("Snap to grid"), Minimap, SidebarLeft ("Palette"), SidebarRight ("Inspector") replacing the View menu; far right `segmented` icon-only [Auto|Sun|Moon] replacing the appearance ComboBox (same `apply`/prefs code).
2. When the gallery is open skip toolbar and status bar.
3. Status bar: `Panel::bottom("status").frame(bar_frame).exact_size(24)` + top hairline; left "kind · direction · n elements · zoom %" in text_secondary, then status/last_error (error colour); right clickable chip group: `Check` + "Valid Mermaid" (success) when 0 errors/warnings, else severity icon + counts; click toggles Problems.
4. Problems dock: `Panel::bottom("problems").frame(panel_frame)` + hairline; header `section_header "Problems"` + `icon_only` Close.
5. `ProblemsPanel::new().ok_color(move || theme.success())`.
6. Code tab `CentralPanel` with `Frame::NONE`.
7. Update `preview.rs` to show the new chrome.

### WP-2 Panels — `crates/alp-ui/src/{inspector,palette,problems,gallery}.rs`
1. Gallery: DISPLAY "New Diagram" header, search field with Search glyph (`TextEdit::margin` left 22), 6 pt creeper band (24 pt leaf-and-curl unit in `brand_band`); sidebar rows 28 pt radius 6, selected = accentSoft + 3 px accent bar; cards CARD_W 168, CARD_H 128, spacing 12 via `card_frame`, top 80 pt thumbnail well on `canvas_bg`, name BODY strong, badges via `pill`; category headings `section_header` (keep `category.label()` case); footer `bar_frame` + hairline, Create primary (accent fill, on_accent text, min width 88), Open File… and Cancel secondary; no match → `empty_state`.
2. Inspector: `segmented` Element|Diagram full width (keep disabled Element state); element title TITLE strong + hairline; keep CollapsingHeader labels exactly ("Style", "Appearance"…), custom chevron, indent 0, hairline between sections; two-column `field_row` (84 pt label column SMALL text_secondary, control 24 pt high; multiline text and shape picker stay stacked; keep the `labelled_by` pattern); text fields control_bg/border/radius 4 with `focus_ring` (the 1.5 error outline wins when invalid); "No properties for this selection" → `empty_state`.
3. Palette: Search glyph inside the field; "×" becomes `icon_only` Close ("Clear search" tooltip); section headers keep `title.to_uppercase()`, SMALL strong, letter spacing 0.6, chevron; cell spacing 4; hover card_bg+border; selected accentSoft + 1.5 accent, radius 6; "No matching items" → `empty_state`. Keep cell size 40×36 and default width 232.
4. Problems: header counts summary label (exact text) plus severity icons; rows full-width 24 pt, control_hover on hover, radius 4: icon | `line:col` monospace | message (still `Sense::click`) | code `pill` | fix buttons as frameless link-colour buttons; empty state `Check` + "No problems".

### WP-3 Canvas and code — `crates/alp-canvas/src/view/{draw,mod}.rs`, `crates/alp-ui/src/editor/ui.rs`, `crates/alp-ui/src/code_editor.rs`
1. `CanvasColors` gains `accent`, `selection_fill`, `motif`, `hint_text` (update `from_visuals` and `canvas_colors()`); `draw.rs` uses accent for every stroke/handle border and selection_fill for marquee and drop tints (drop extra `gamma_multiply`).
2. `paint_grid`: full `grid_dot`, dots 2.0 px, every 5th 2.8 px when step == GRID and zoom ≥ 1, alpha fades as screen step goes 12→24 px.
3. Node selection outline `rect.expand(2)` radius 3, 1.5 accent; resize handles 8×8 radius 2, handle_fill, 1.5 accent, 1 px dark ring; connection handles 10 pt circles (bloom optional).
4. Minimap: card radius 8 with `egui::Shadow{offset [0,2], blur 8}`; viewport rect accent@8 % fill + 1.5 accent stroke.
5. Empty canvas (`src.elements().is_empty()`): centred 8-petal lotus of arc strokes in `motif` (6 %/8 %, round caps, 140 pt) + hint "Drag a shape from the palette, or double-click to add one. ⌘2 shows the Mermaid code." in `hint_text`. Painted only (no accesskit node), never exported.
6. Read-only banner in `Editor::ui_with_theme`: floating pill painted after `view.show`, top-centre 12 pt from the top: card_bg, 1 px error border, radius 8, error icon, text_primary; takes no layout space.
7. Code editor: read `Theme::new(Appearance::from_egui(ui.ctx().theme()))` inside `show` (main.rs untouched); background `editor_bg`; gutter `gutter_bg` + separator hairline; numbers `line_number`, current line `text_primary`; `current_line` band across the gutter too; right padding 12; indent guides in `separator`; keep diagnostic icons at the gutter's left.

## D. Interaction states
| State | Fill | Stroke | Glyph/text |
|---|---|---|---|
| Rest | control_fill (framed) or transparent (toolbar) | border | text_primary |
| Hover | control_hover | border_strong | same |
| Pressed | control_active | border_strong | same |
| Selected | accentSoft | none, or 1.5 accent on cards/cells | glyph accent, text text_primary |
| Focus | unchanged | focus_ring | — |
| Disabled | unchanged | — | text_secondary @50 % |

## E. Risks
- kittest labels must stay byte-identical: "RECENT", "Edges", "Style", "Appearance", "Accessibility", "Title", "Id", "Label", "Node", "3 × node", "1 error, 1 warning", "2:1", "No problems", "No matching items", "No matching diagram types", "Create", "Cancel", "Open File…", "Insert arrow", "— Locked", "Shape: Rectangle", "Direction: Top down", "Line: Solid", and the fix/diagnostic messages (`crates/alp-ui/tests/{panels,gallery,journeys}.rs`, unit tests in `problems.rs`).
- Exactly one `Role::TextInput` in the palette and in the gallery; clear/search glyphs are buttons or paint.
- No duplicate labels (`get_by_label` panics); one widget per `segmented` segment.
- Fixed coordinates: `journeys.rs::empty_spot()` is (650, 300); keep palette default 232, inspector 280, `item_spacing`, cell 40×36.
- Theme tests pin Body 13, Small 11, radius 6, `panel_fill == panel_bg`; `tokens_json_parses…` needs identical keys in both appearances.
- SFNS variable font: verify rendering; fall back to HelveticaNeue.ttc. `diagram_font` must fall back in tests.
- Banner overlay moves the canvas origin in error states; re-run journeys that click while errors are present.

## F. Restyle (flat, floating, rounded)
Superseded by [UI_DIRECTION.md](UI_DIRECTION.md).

Follow-up to A–E after the result still read as dated. Radii: controls 8 (`CORNER_RADIUS`), list rows and rings 6 (`RADIUS_SM`), cards, popups and the minimap 12 (`RADIUS_LG`), windows 14 (`RADIUS_XL`). Resting controls have no stroke (fill only); strokes appear on focus (ring and halo), on a selected card or cell, and on custom text fields. Regions are separated by tone and soft shadow (`Theme::shadow(1..=3)`), not hairlines. The palette, inspector and Problems dock are `floating_card`s inside `gutter_frame` panels (8 pt inset, no separator line, canvas colour painted behind). Toolbar is 48 pt with 32 pt buttons and 16 px glyphs; status bar 28 pt; both on `panel_bg`. `segmented` is a recessed `panel_bg_alt` track with a raised `card_bg` thumb that slides (0.12 s). The gallery uses 200 x 160 cards that lift on hover and pill sidebar rows. The code tab is a rounded card (`round_corner_mask`). Neutral tokens moved to a cool grey set (light app `#F5F5F7`, cards white; dark app `#1C1C1E`, cards `#38383B`); dark `accent` on `controlFill` is a recorded contrast exception. The Theme tests now pin radius 8, button padding (10, 5) and interact size (36, 24).

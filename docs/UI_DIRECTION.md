# Alpana UI direction

## CR-011 approved canvas

Approved 17 December 2026. This section and [spec §7.3](../Alpana_Specification.md#73-document-window-layout) supersede the earlier document-window guidance below. Keep the existing egui renderer. daisyUI was used to prototype the controls. It is not a runtime dependency.

| [Light](ui/Alpana-accent-light.png) | [Dark](ui/Alpana-accent-dark.png) |
|---|---|
| ![Light editor showing the order flow and selected inventory check](ui/Alpana-accent-light.png) | ![Dark editor with the same flow and selection](ui/Alpana-accent-dark.png) |

### Behaviour by annotation

1. **Document toolbar.** Keep navigation and document actions in the title bar. Centre the Canvas / Code switch where space permits. Disable unavailable history actions. Retain the existing Redraw confirmation.
2. **Document tabs.** Keep the selected file visible on switch. Keep titles readable with truncation and full-name tooltips. Preserve close, new tab and dirty indicators.
3. **Shape library.** Use three labelled columns when the content width reaches 210 pt and two below. Keep the normal glyphs monochrome and preserve cloud artwork. The Layers list selects an element and centres it without changing the zoom or document order.
4. **Drawing tools.** Select and Hand cancel armed placement. Show only supported shortcuts. Reuse the existing edge mode, exit banner, keyboard shortcuts and placement rules. The pen sketch in the mockup does not define a new freehand gesture.
5. **Canvas.** Preserve the subtle grid, visible connection targets, resize handles and user styling. Indigo indicates selection. The example uses teal for endpoints and amber for decisions. Do not infer business status from node names or shapes.
6. **Inspector.** Separate sections with hairlines. Offer neutral, indigo, teal, amber, rose and lavender fills alongside the custom picker. Flowchart appearance and text choices use the existing layout sidecar. Explicit choices survive save and reopen. Respect supplied Mermaid styles when no override exists. Keep controls specific to the selected element and diagram type.
7. **Navigation.** Keep zoom and fit near the canvas. Percentage resets zoom to 100%. Do not let overlays consume a palette drag or create a node underneath a button. Maintain the minimap’s collision avoidance and drag behaviour.
8. **Status.** Show valid state with a check and text. Keep errors and warnings distinct. Preserve Problems, grid, minimap, Auto, Light and Dark controls.

The Mermaid preview uses the app appearance as its default theme. Refresh the preview on appearance changes without rewriting the source or adding an undo entry.

### Acceptance

- Compare the same file and zoom in both appearances. Check a narrow window and a large window, long labels, multiple documents, collapsed docks, Free Hand and a diagram without flowchart tools.
- Exercise keyboard focus, labels, shape placement, connector cancellation, Layers, history, fit, sidecar edits and save/reopen. Confirm older documents open without acquiring styles.
- Check body text at 4.5:1 and essential glyphs at 3:1. The wireframe legends, example labels and individual colour choices are review material. Do not render the annotations in the app.

## Historical direction

The following notes record prior designs. Continue to use the gallery, brand and motion guidance where it does not conflict with CR-011.

### Threshold and floor

Supersedes docs/UI_OVERHAUL.md §F (the white-floating-card restyle, which the user rejected). Design lead output, Dec 2026. egui/eframe on glow stays. Verify every change by eye with the off-screen screenshot hook (CLAUDE.md "Screenshots") and fix what looks wrong before handing back.

## 1. Thesis
1. A kolam is drawn on the threshold in front of the home; the floor beyond it is what you walk on. The window copies that: one dark earthen threshold band at the top and a wide rice-paper floor (the canvas) that is always the brightest, calmest surface.
2. Earlier passes read as Windows 95 (stacked grey bars, boxes inside boxes, divider lines between buttons, one font weight) and then as generic SaaS (white cards whiter than the canvas, which made the rice canvas look dingy). Fix: docked flush panels in warm stone, no card brighter than the floor, real semibold and rounded type.
3. Vermilion is rationed like the icon's bindu: "this is where you are" is one small dot, "selected on the canvas" is a line, the single primary action per screen is a fill. Nowhere else.
4. Kolam geometry (round pulli dots, lotus, rhythm) appears only on the threshold, the floor and brand surfaces. Palette, inspector and code editor stay plain tools (spec F.2 #6).

## 2. Tokens (resources/brand/tokens.json; brand hexes unchanged; both appearances need identical keys)
New (light / dark): `band` brand.earth #2B2420 / #1F1916; `bandEdge` brand.earth / #120E0C; `bandText` brand.rice / brand.rice; `bandTextMuted` rice@62 / rice@58; `bandHover` rice@9 / rice@8; `bandPressed` rice@15 / rice@13; `bandField` rice@10 / rice@8; `bandAccent` brand.vermilionDark / brand.vermilionDark (#E0574C; plain vermilion on earth is only 2.9:1).

Neutrals become "lime-washed stone": `panelBg` #EEEBE5 / #362D27; `panelBgAlt` #E6E2DA / #2F2722; `controlBg` (text fields) brand.rice / brand.earth; `controlFill` #E2DDD4 / #463B34; `controlHover` #D9D3C9 / #52463E; `controlActive` #CEC7BB / #3D332D; `border` #D3CCC1 / #54483F; `borderStrong` #A79E91 / #7D7166; `separator` #DCD7CE / #433932; `textPrimary` brand.earth / #F1ECE2; `textSecondary` #6B6157 / #B3A898; `cardBg` (popups, menus, gallery wells) brand.rice / #40362F; `minimapBg` #F3EFE6 / #241E1A; `gutterBg` brand.rice / brand.earth (= `editorBg`); `error` (light) #D70015. Other tokens unchanged.

Core palette: Earth threshold #2B2420, Rice floor #FBF8F1, Stone #EEEBE5, Ink = earth, Bindu vermilion #C8372D / #E0574C, Leaf #3E7B4F (success glyph only).

Contrast pairs to add to `PAIRS`: bandText/band 4.5; bandTextMuted/band 4.5; bandAccent/band 3.0; textSecondary/panelBg 4.5; textSecondary/panelBgAlt 4.5; accent/panelBg 3.0; lineNumber/editorBg 3.0. Keep the dark accent-on-controlFill exception. `success` is only 4.3 on stone: chip text uses textSecondary, leaf colours the glyph only.

Type (system fonts loaded at runtime from /System/Library/Fonts; no bundling): title = SF Rounded wght 600 (`Name("ui-rounded")`) 15; heading = SF Pro wght 590 (`Name("ui-semibold")`) 12 (13 for tabs/gallery categories); body = SF Pro 13; label = SF Pro 11; code = SF Mono (`SFNSMono.ttf`, Menlo fallback) 12. Real weights via egui 0.38 `FontTweak.coords` on variable fonts (SFNS.ttf, SFNSRounded.ttf). No caps, no tracking, no mono for small labels. Keep egui Heading at 20. Add `theme::font(ctx, Role) -> FontId` falling back to Proportional when the family is not loaded (kittest).

Radii by role: 0 band/docks/status/canvas/code editor; 4 `RADIUS_ROW` rows, menu items, canvas selection outline; 5 `CORNER_RADIUS` buttons, fields, combos, palette cells; 8 `RADIUS_POPUP` menus, tooltips, minimap, canvas notice, gallery wells; 10 `RADIUS_XL` windows; full for chips/badges. Spacing S1–S7, `item_spacing` (8,6), `interact_size` (36,24), `button_padding` (10,5) unchanged. Elevation: only things that float get a shadow: popup/menu [0,4] blur 16 black@24 light/@90 dark; window [0,8] blur 24. Nothing docked, no gallery tile, no minimap has a shadow.

## 3. Layout (left-aligned everywhere except the canvas empty state)
Canvas tab: 40 pt earth band with the title bar merged into it (`with_fullsize_content_view`, `with_title_shown(false)`, `with_titlebar_shown(false)`); flush docks (palette left 232, inspector right 280) in stone with egui separator lines; rice floor canvas with pulli dots; 24 pt status bar in stone.
Code tab: the editor runs edge to edge under the band (no card, shadow or corner mask), Problems dock (stone, 176 high) above the status bar.
Gallery: owns the window, no status bar. Band (lotus mark 22 pt + "New Diagram" + search), 8 pt creeper band on stone, 184 sidebar, rice floor with pulli dots and tiles, 52 pt footer.
Empty canvas: lotus 140 pt centred 24 pt above centre, hint below.

## 4. The memorable element
The threshold band: a 40 pt strip of earth with rice glyphs/text and a 4 pt vermilion bindu under the current tab and current tool (the app icon turned into the window frame). The bindu slides to the new position (`animate_value_with_time`, 0.12 s), the only chrome motion. Label colour changes too, so state is never colour alone. Kolam appears in exactly four places: (1) bindu dots for state (band, inspector tabs, armed palette cell, gallery category, template tabs); (2) round pulli grid dots on canvas and gallery floor; (3) the empty-canvas lotus, traced once; (4) gallery band only: lotus mark and creeper band.

## 5. Component specs
**Window/band** (main.rs): fullsize content view; keep sending `ViewportCommand::Title`. Band `BAND_H` 40, fill `band`, inner margin left 78 (traffic lights), right 12; dark mode adds a 1 px `bandEdge` bottom line. Drag on empty band = `ViewportCommand::StartDrag`; double-click toggles Maximized. Groups 20 pt apart, no vertical dividers. Contents left→right: document name (title role, bandText, truncate 220; dirty = 6 pt bandTextMuted dot, tooltip "Edited"); 24 gap; "Canvas" "Code" `bindu_tabs(Surface::Band)`; (Canvas tab only, centred) "Select (V)" "Hand (H)" icon-only bindu tabs; right: Fit, Actual Size, zoom readout ("100%", label size, bandTextMuted, no pill), 20 gap, Auto-arrange (icon+label), Export, 20 gap, Palette and Inspector toggles.
**Band/panel buttons and tabs** (chrome.rs, toolbar.rs): hit 30×28, radius 5, glyph 16 px stroke 1.5 round caps/joins. On band: glyph bandTextMuted rest → bandText hover with bandHover fill; pressed bandPressed. A toggle that is on: glyph bandText, no bindu (Canvas tab shows exactly two bindus, Code tab one). Tabs 28 high, 10 px h-padding, heading role 13 semibold for all tabs (widths never shift); selected text bandText (textPrimary on a panel), others muted (textSecondary); bindu 4 pt circle bandAccent (accent on panel) 3 pt above tab bottom. Focus = `focus_ring` radius 5. `icon_only` gains `Surface`; existing becomes `icon_only_on(ui, Surface::Panel, …)`.
**Status bar:** 24 pt panelBg, top separator. Left: labels 16 pt apart, no middle dots; kind textPrimary 11; direction and element count textSecondary 11; then status/last_error (error). Zoom removed from the facts line. Right: validity chip 18 high fully round, hover controlHover; leaf check + "Valid Mermaid" (textSecondary), or severity glyphs with "1 error"/"2 warnings"; click toggles Problems. Then 12 gap and three 24×20 `icon_only` 14 px controls: "Snap to grid", "Minimap", appearance button (current Auto/Sun/Moon glyph, menu "Auto (match system)" "Light" "Dark" with check). Toggles off are textSecondary@60. The appearance segmented control leaves the band.
**Docks:** `dock_frame`: panelBg, margin 12×10, egui separator (`show_separator_line(true)`). No gutter_frame/floating_card. Widths: palette 232 (180–380), inspector 280, problems 176.
**Palette:** search 28 high, controlBg, 1 px border, radius 5, 12 px glyph inset 10, 13 pt text; focus 1.5 accent + focusHalo; clear = `icon_only` "Clear search". Section header 28 high, 10 px chevron textSecondary, heading 12 textSecondary, sentence case (drop `to_uppercase()` and letter spacing). Cells 40×36, 4 pt spacing, glyph textPrimary@85: hover controlBg fill + 1 px border radius 5; pressed controlFill; armed/selected: controlBg fill, 1 px borderStrong, 4 pt accent bindu at (right−5, top+5).
**Inspector:** Element/Diagram via `bindu_tabs(Surface::Panel)` left-aligned + full-width hairline (keep disabled Element). Title row 36 high, title role 15 rounded, kind on right label-style textSecondary. Section header (CollapsingHeader, same labels) 30 high, heading 12 textPrimary, 6 above, hairline after. `field_row`: label column 84 right-aligned 11 textSecondary, 8 gap; controls 24 high (`CONTROL_H` 28→24); text fields controlBg + 1 px border radius 5 padding 6×4 (invalid 1.5 error outline wins over focus); combos controlFill no border radius 5 chevron glyph; checkbox 14 pt radius 3 borderStrong, check mark textPrimary (never vermilion).
**Problems dock:** header 28 high: "Problems" heading 12 textPrimary, summary label (exact text) 11 textSecondary, `icon_only` "Close Problems" right. Rows 26 high radius 4 hover controlHover: 14 px severity glyph; 44 pt column "2:1" label 11 textSecondary proportional; message body textPrimary (still `Sense::click`); code pill (controlFill bg, textPrimary); fixes frameless `link` text 11. Empty: leaf check + "No problems".
**Canvas** (draw.rs): grid = round dots as 8-segment fans, 2.0 px at GRID, 3.0 px every 5th when zoom ≥ 1, full grid_dot, keep fade and the 40k-dot cap. Selection outline `expand(3)` radius 4, 1.5 accent. Resize handles 8×8 radius 1.5 handle_fill, 1.5 accent inside (drop the black@48 ring). Edge selection 2.5 accent; endpoint handles 9 pt circles. Connection handles 10 pt handle_fill circles, 1.5 accent ring, stem accent@60, bloom 0.6→1.0 + fade over 0.12 s (`animate_bool_with_time`); reduce-motion = scale 1. Marquee accent@8 fill + 1 px accent. Drop container accent@8 + 1.5 accent radius 4. Minimap 180×120 inset 12 bottom-right, minimapBg, 1 px border, radius 8, no shadow, items text_secondary@60, viewport 1.5 accent radius 2 accent@6 fill. Notice: cardBg, 1 px border, radius 8, popup shadow, red disc glyph, no left stripe. Empty state: lotus 140 pt, 8 pulli dots (2.5 pt) on a ring at 0.86 × outer radius, 5 pt bindu accent@40; traced once over 900 ms (dots 0–150, outer petals 150–600, inner petals 600–800, centre ring 800–900) with repaints only while animating; reduce-motion static; hint two painted lines (13 and 11, textSecondary); paint-only, never exported.
**Code editor:** editorBg edge to edge; gutter same colour with 1 px separator on its right; lineNumber 12 mono; currentLine band full width; 2 px accent caret; 12 pt text inset.
**Gallery:** band as main band: lotus mark 22 pt (rice 1.2 strokes, 8 petals, 3 pt bandAccent bindu) + "New Diagram" title role bandText; right search 240×26 on bandField, no border, radius 5, text bandText, hint bandTextMuted (scoped `ui.visuals_mut()` override of weak_text_color, extreme_bg_color, text_edit_bg_color). Creeper band 8 pt on panelBg, 1.0 brandBand stroke. Sidebar 184 panelBg, rows 28: selected row = 4 pt accent bindu at x+10, label at x+22 heading 13 textPrimary; others body textSecondary, hover → textPrimary, no fill. Floor canvas_bg with static pulli dots (grid_dot@60, 20 pt step, 2 px). Category heading heading 13 textPrimary exact `category.label()`, 24 above 10 below. Tiles (no card box): well 176×112 cardBg 1 px border radius 8, preview mono 10 textSecondary; caption row 22 high: name heading 13, badges right-aligned 11 pt pills on controlFill ("β" warningText, "Code only" link); gaps 16/20; hover border→borderStrong (no lift); selected 2 px accent ring 3 pt outside (radius 11); double-click creates. Footer 52 high panelBg top separator: "Open File…" secondary; "Template:" textSecondary + `bindu_tabs(Panel)` for templates (replaces radios); right "Cancel" secondary, "Create" primary. Buttons: secondary controlFill radius 5, 28 high, padding 12, hover controlHover/pressed controlActive; primary accent fill, onAccent semibold text, radius 5, 28 high, min width 88, hover blends black@8, disabled accent@40.
**Popups/menus:** cardBg, 1 px border, radius 8, popup shadow, items 24 high radius 4, hover controlHover.

## 6. What was cut after review against generic defaults
Floating white cards with soft shadows (SaaS kit); cream panels + terracotta; uppercase tracked palette headers (→ sentence case semibold; one deliberate test change: "RECENT" → "Recent"); the middle-dot status string; the iOS segmented thumb (→ text tabs + bindu); vertical dividers; gallery card boxes (→ tiles on a pulli floor); mono line:col; one-radius-everywhere; the kolam mark next to the document name (lives only in the gallery band); the appearance control moved from the band to the status bar.

## 7. Work packages
**Must stay stable:** every string tests query (list: `grep -rhoE '(get|query)(_all)?_by_label(_contains)?\("[^"]*"' crates/*/tests crates/*/src`); exactly one `Role::TextInput` in the palette and in the gallery; one widget per tab segment labelled with its text via `WidgetInfo::selected`; no duplicate labels; journey `empty_spot()` (650,300) in a 1300×700 window; palette default 232, inspector 280, cell 40×36, `item_spacing` (8,6), `interact_size` (36,24).

**WP-0 Foundation (first, one worker).** Files: tokens.json, `crates/alp-ui/src/theme/{mod.rs,tests.rs,chrome.rs}`, `crates/alp-ui/src/toolbar.rs`, `crates/alp-canvas/src/lib.rs`, and `load_fonts` + the `main()` viewport in `crates/alp-app/src/main.rs`. Tokens/accessors; radius constants; `popup_shadow()` (keep `shadow(n)` returning it); `style()` (radius 5, menus 8, windows 10, error token; update pinned tests incl. inactive radius 5, PAIRS); `theme::font`; chrome.rs: `Surface { Band, Panel }`, `bindu_tabs`, `bindu(painter, centre, colour)`, `band_frame`, `dock_frame`, `primary_button`, `secondary_button`; `segmented` stays as a wrapper over `bindu_tabs(Panel)` so chrome tests pass; `floating_card`, `gutter_frame`, `round_corner_mask` stay (deprecated) so parallel workers compile; `icon_only_on`; `alp_canvas::{set_reduce_motion, reduce_motion}` (AtomicBool); `load_fonts`: `ui-semibold` = SFNS wght 590, `ui-rounded` = SFNSRounded wght 600 via `FontTweak.coords`, SF Mono first in Monospace with Menlo next.
Then in parallel:
**WP-1 Shell (largest impact).** `crates/alp-app/src/{main.rs (App::ui, toolbar, status, problems dock, code tab),macos.rs}`, `crates/alp-ui/src/theme/preview.rs`: band, status bar, problems dock, flush code tab; band drag/double-click; read `accessibilityDisplayShouldReduceMotion` (macos.rs) → `set_reduce_motion`. Traffic lights sit ~5 pt above the band centre at 40 pt: check by screenshot; an NSToolbar tweak is optional.
**WP-2 Canvas and docks.** `crates/alp-canvas/src/view/{draw.rs,mod.rs}`, `crates/alp-ui/src/editor/ui.rs` (palette/inspector to `dock_frame` with separators, notice, `canvas_colors`). Lotus tracing requests repaints only while animating; grid fans must not regress perf (`cargo bench -p alp-canvas --bench frame`).
**WP-3 Palette and inspector.** `crates/alp-ui/src/{palette.rs,inspector.rs}`, `crates/alp-ui/tests/panels.rs` (only test edit: "RECENT" → "Recent"). `CONTROL_H` 28→24: panel test harnesses (260×520, 300×900) must still fit.
**WP-4 Gallery, problems, code editor.** `crates/alp-ui/src/{gallery.rs,problems.rs,code_editor.rs}`, tests only if needed. Template bindu tabs keep `self.template` semantics; band search needs scoped visuals.
**WP-5 Cleanup (last).** Delete `floating_card`, `gutter_frame`, `round_corner_mask`, `shadow(level)`, `vdivider` and tests; replace UI_OVERHAUL.md §F with a pointer to this file.

## 8. Colour system v2: the pigment tray
User feedback on §1-§7: "Make the App look Colorful this is boring". The structure stays; the near-monochrome stone-and-one-bindu palette gives way to the powders a kolam is drawn with. Thesis: **the floor art is coloured, the floor is not.** Surfaces stay stone, rice and earth; colour arrives as pigment in small, saturated marks (pills, dots, tints, headings), each part of the window owning one pigment, so the screen reads as a tray of powders rather than a rainbow skin. Supersedes §1.3 (vermilion rationing) and the bindu-only state of §4; everything else in §1-§7 holds.

**Hues** (`resources/brand/tokens.json` `hues` table; order = `Theme::hue(i)`, `Hue::ALL`). Each has a vivid value (glyphs, strokes, dots; >= 3:1 on panels, cards, controls and the floor), a soft value (opaque tint; fills) and an ink value (text; >= 4.5:1 on its soft tint and on every panel), light / dark:

| # | Hue | vivid | soft | ink |
|---|---|---|---|---|
| 0 | Vermilion (kumkum) | #C8372D / #F0675B | #F3D9D2 / #633B33 | #9E2A22 / #FFA095 |
| 1 | Turmeric | #A86F00 / #F2B734 | #EEE2CA / #634E2A | #7A5100 / #F7CF6B |
| 2 | Leaf (neem) | #2F7D46 / #6CC487 | #DAE4D6 / #43513E | #215C33 / #9EDBB0 |
| 3 | Indigo | #3A49B8 / #8E9BF5 | #DCDCE8 / #4B4758 | #2B378C / #BAC2FA |
| 4 | Lotus pink | #C2386F / #F27BAA | #F2D9DC / #634046 | #952854 / #F8AECB |
| 5 | Teal | #0E7F78 / #45C6BA | #D5E5DE / #3A524A | #0A5F5A / #8FE0D7 |
| 6 | Marigold | #C25A0C / #F59A45 | #F2DFCC / #64472E | #8F4108 / #F9C08A |
| 7 | Jamun (violet) | #7A3FA8 / #BE8AEA | #E6DAE5 / #574356 | #5C2E80 / #D8B9F3 |

The band is earth in both appearances, so it always uses the dark vivid set (`Theme::band_hue`). New semantic tokens: `canvasSelect` teal / `canvasSelectFill` teal@12 (@16 dark), `errorSoft` #EBCFCC / #5E322B; light `canvasBg` warms to #FCF6EA and `gridDot` to #E5D5BA; dark `handleFill` becomes earth (teal on rice was 2:1). Error stays system red and differs from every hue. `theme/tests.rs` checks every hue against every surface in both appearances.

**Where each pigment goes.**
- Band: the current tab and tool are solid pigment pills with earth text or glyph and an earth bindu (Canvas turmeric, Code indigo, Select teal, Hand leaf; `chrome::bindu_tabs_hued`). A 4 pt pulli dot every 16 pt runs along the band's foot, cycling the eight hues (`chrome::pulli_line`): the threshold border, the memorable element.
- Canvas: selection, handles, marquee, drop targets and the minimap viewport in teal; every fifth pulli dot (zoom >= 1) is a 4 pt pigment dot at 70 % (`CanvasColors::hues`); the empty-canvas lotus is drawn in lotus pink (outer petals), marigold (inner), turmeric (centre ring), a dot of each hue and a vermilion bindu.
- Inspector: Element tab teal, Diagram tab indigo (soft pill, ink label, vivid bindu); consecutive section headings take indigo, marigold, leaf, lotus, teal, jamun, turmeric, vermilion (ink text, vivid chevron).
- Gallery: each category owns a hue (Flow and Process marigold, Software Design indigo, Architecture teal, Planning leaf, Data and Charts lotus, Thinking and Strategy jamun; All vermilion; `gallery::category_hue`). Sidebar rows carry their dot, the selected row is a soft tint with a ringed bindu and ink label; category headings get a dot and ink text; each tile's well has a header strip in the category tint with the type keyword in its ink, a hue hover border and a hue selection ring; template tabs wash in the category hue. Lotus mark petals in the eight band hues; creeper leaves leaf green, curls marigold. The floor dots stay plain (coloured ones read as confetti next to captions).
- Status bar and Problems: Valid Mermaid chip on the leaf tint in leaf ink; warnings on the turmeric tint in turmeric ink; errors on `errorSoft` in primary text. Problem code pills and row hover take the severity tint (info: indigo).
- Primary buttons stay vermilion: the single action per screen keeps the bindu's colour.

**Palette (for the lead to wire; palette.rs was being restructured).** Give each palette section a hue in section order (suggest the inspector order: `Hue::Indigo, Marigold, Leaf, Lotus, Teal, Jamun, Turmeric, Vermilion`, or key it by a stable section id): header label in `hue_ink(i)`, chevron in `hue(i)`; cell glyphs stay `textPrimary@85` at rest (a wall of coloured shapes is noise) and take `hue(i)` on hover and when armed; the armed cell fills `hue_soft(i)` with the bindu in `hue(i)`. Search focus keeps the accent.

**Never coloured:** diagrams (Mermaid theme colours), exports (F.11), code editor syntax (its own table), body text.

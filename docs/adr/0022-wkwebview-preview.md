# 0022: Preview tab: Mermaid in an off-screen WKWebView, SVG drawn in egui

**Status:** built 2026-12-15 (P1-P4); the no-network check passes (`cargo build -p alp-app && cargo xtask check-preview-net`); the by-eye pass over all 33 kinds is done (2026-12-15). P1 is built (2026-12-15): `macos/webview.rs` renders Mermaid off-screen with no window (kill criterion 1 passed, no `foreignObject` in the output); P2 is built (`preview.rs`, the Fluent `preview-tab-*` messages, `resources/preview/assets.sha256`; still `allow(dead_code)` until P4); P3 (`xtask/src/preview.rs`: hash check in `ci`, copy in `bundle`) and P4 (`Tab::Preview`, ⌘3, `ALPANA_TAB=preview`, screenshot hold) are built too. A render must wait until `ready()` (page loaded), or WebKit drops the call. The kill criteria below can still turn it into "not shipped".

## Context

Spec §3.3 describes an optional third tab, **Preview**, that shows a diagram drawn by the real Mermaid JavaScript library in a `WKWebView`. It is a fidelity check against Alpana's own canvas (spec risk R2) and is not needed for the core loop. It is the riskiest remaining M8 item: it brings a web engine into an app that treats all Mermaid as untrusted (CLAUDE.md, Ground rules), it needs `unsafe` Objective-C calls, and the window is egui on the glow/OpenGL backend (ADR-0001), which does not compose with native child views.

Constraints that shape the design:

- `unsafe` is allowed only in `crates/alp-app/src/macos.rs` (ADR-0001; the workspace sets `unsafe_code = "deny"`, and `macos.rs` carries `#![allow(unsafe_code)]`).
- Minimum macOS is 12 and Apple Silicon only (ADR-0018, which supersedes ADR-0002). Every API below exists on macOS 11 or earlier, so the spec's 10.15 gate no longer applies.
- No network access, no execution of `click` callbacks, no links followed without confirmation (CLAUDE.md, Ground rules).
- Dev screenshots (`ALPANA_SCREENSHOT`, `crates/alp-app/src/shot.rs`) come from egui's `request_screenshot`, a read-back of the GL framebuffer. Anything drawn by a native view on top of the GL surface is absent from them.
- The Tab enum has two variants today, `Canvas` and `Code` (`crates/alp-app/src/main.rs`, about lines 188-191). The tab strip is at about line 1734, the central panel at about 2488-2510 and the menu accelerators for ⌘1 and ⌘2 at about 526-535.

## Decisions

1. **Render off-screen to an SVG string; rasterize it in egui.**
   - One lazily created `WKWebView` is held in a main-thread `thread_local`. It is never added to any window or view.
   - The bridge is `callAsyncJavaScript:arguments:inFrame:inContentWorld:completionHandler:` (macOS 11+). The script awaits `mermaid.render(id, text, ...)` with the diagram text passed as an argument, so there is no string splicing and no escaping to get wrong. It returns `{svg}` or `{error}`.
   - The SVG is rasterized with `resvg`/`usvg` into an egui texture and re-rasterized when the zoom changes.
   - Benefits: popups, tooltips and focus remain egui's; `ALPANA_SCREENSHOT` captures the tab; nothing in the Preview is clickable, so Mermaid's DOM never receives a click.
   - Cost: `crates/alp-app/Cargo.toml` (about line 33) declares `resvg = { version = "0.51.0", default-features = false }`, which is enough for the brand art only. The raster preview needs the `text` and `system-fonts` features on top, otherwise every label would be missing.

2. **Rejected: a live child `NSView` overlay.** A native view draws above the glow surface, so egui popups and tooltips would be hidden behind it. It would take first responder from egui. Its frame would have to be synchronised with egui's layout on every frame. Screenshots would miss it. Clicks would reach Mermaid's DOM (links, `click` directives).

3. **Rejected: `takeSnapshot`.** WebKit stops rendering for views that are not visible or are occluded, and the web view here is deliberately in no window. A snapshot would be blank.

4. **Fidelity deviation: `htmlLabels: false`.** `usvg` cannot render `<foreignObject>`, which Mermaid uses for HTML labels. The host HTML therefore forces `htmlLabels: false`, so labels are plain SVG `<text>`. Text wrapping and measurement differ slightly from the stock Mermaid output, and some features still emit `foreignObject`. If any remain in the SVG, the tab says that some labels are not shown. The Preview is thus "Mermaid's layout and styling, with SVG text labels", not a pixel-identical browser rendering. Spec §3.3 states the same.

5. **Safety layers.** Every diagram is untrusted input, so each layer assumes the one before it failed.
   - `defaultWebpagePreferences.allowsContentJavaScript = NO`. Scripts in the page are off; scripts the app injects still run.
   - Mermaid and ZenUML are injected as `WKUserScript`s into a named `WKContentWorld`, not loaded by `<script src>`.
   - The page is `loadHTMLString:baseURL:nil` with the CSP `default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:`.
   - `WKWebsiteDataStore.nonPersistentDataStore`: nothing is written to disk.
   - `javaScriptCanOpenWindowsAutomatically = NO`.
   - Mermaid runs with `securityLevel: 'strict'`.
   - A `WKContentRuleList` that blocks every URL except `data:` and the host page itself (built, NFR-013). The page loads only after the list is attached; if it fails to compile the page never loads.
   - No script message handlers are registered; the only channel is the return value of `callAsyncJavaScript`.
   - Input is capped at 10 MB (the parser limit).
   - A generation number is sent with each request; results from an older generation are dropped.
   - After a 10 s timeout the web view is dropped and recreated, which also kills a runaway layout.

6. **Code placement.**
   - The `unsafe` code goes in a submodule `crates/alp-app/src/macos/webview.rs`, declared from `macos.rs`. That is still inside ADR-0001's rule, because the submodule is part of the objc2 integration module and every block keeps its `// SAFETY:` comment.
   - The safe state machine goes in `crates/alp-app/src/preview.rs`: asset lookup, debounce, rasterization, zoom, Fluent messages and a `pending()` flag that holds the screenshot until the first render arrives.
   - New dependency: `objc2-web-kit` 0.3.x, the same family as `objc2-app-kit` 0.3.2 in `Cargo.lock`. It is not in `Cargo.lock` yet, so adding it needs a network fetch and a `cargo-deny` run (MIT, Apache-2.0 and Zlib are allowed). If the crate cannot be fetched, the fallback is raw `msg_send!` calls with `#[link(name = "WebKit", kind = "framework")]`.
   - All APIs used exist on macOS 11 or earlier, so ADR-0018's minimum of macOS 12 holds.

7. **Assets are not committed.** `cargo xtask bundle` copies two files from `tools/oracle/node_modules` into `Contents/Resources/preview/`:
   - `mermaid.min.js` (Mermaid 12.3.0, MIT, about 5.5 MB). It is an IIFE that sets `globalThis.mermaid` and uses no `eval` or `new Function`, so the strict CSP works.
   - `mermaid-zenuml.min.js` (MIT, about 3.3 MB). It sets `globalThis["mermaid-zenuml"]`.
   - Before copying, xtask checks both files against a committed `resources/preview/assets.sha256`. `tools/oracle/package-lock.json` already pins the SRI hashes of the packages, which makes the check reproducible.
   - xtask also writes `resources/preview/THIRD_PARTY.md` (licences and versions).
   - Debug lookup order: `ALPANA_MERMAID_DIR`, then the bundle's `Contents/Resources/preview/`, then `CARGO_MANIFEST_DIR/../../tools/oracle/node_modules`. Missing assets show a Fluent message in the tab; the app still works.
   - Reuse the existing patterns: the runtime lookup in `crates/alp-dac/src/render.rs` (about lines 57-66, `bundled_runtime`) and the resource copy in `xtask/src/main.rs` `bundle()` (about lines 226-260).
   - Bundle cost is about +8.8 MB. The owner confirms that in M9.

## Kill and fallback criteria (M9)

1. If a `WKWebView` outside any window does not run `mermaid.render` (throttling, no layout), retry with the view attached to the main `contentView` at `alphaValue` 0 and 1x1 size.
2. If that also fails, or `resvg` renders Mermaid's CSS poorly on more than a few of the 33 kinds, ship nothing. This ADR is then amended to "not shipped" and the tab is not added (or sits behind a default-off cargo feature `preview`).
3. The live overlay (decision 2) is then the only remaining path and needs a new owner decision, because it breaks screenshots and egui popups.

## Verification (M9)

- A headless dev switch: `ALPANA_PREVIEW_SVG=/tmp/o.svg target/debug/Alpana file.mmd`. The `WKWebView` renders, the SVG is written, and the app exits before `run_native` without opening a window (activation policy Prohibited).
- A no-network test: a `127.0.0.1` listener plus a diagram that references it (a `click` href, an `img` label), asserting that no connection arrives. A cargo unit test cannot do this, because `WKWebView` needs the main thread and libtest runs tests on worker threads; the test is a script or an `xtask` step that launches the dev switch.
- Screenshots with `ALPANA_TAB=preview ALPANA_SCREENSHOT=...`, which waits on `Preview::pending()` through the `hold` argument of `shot.rs`.
- Look at every kind's Preview by eye (the owner spots obvious errors fast).

## Consequences

- Until M9 the app is unchanged. Spec §3.3 and the execution plan point here.
- The Preview is a second renderer whose output is never written into a document or an export, so Appendix F.11 (no brand decoration in exports) is unaffected.
- The app bundle grows by about 8.8 MB and gains a third-party notices file.
- The Preview shows Mermaid's layout, not its exact text rendering (decision 4). A document that depends on HTML labels shows a notice instead of silently dropping text.
- A WebKit engine ships inside an app that opens untrusted documents. The layers in decision 5 contain it, but the surface is real, so the tab is the first thing to cut if any layer proves unreliable.

## Appendix: M9 worker split

Workers touch disjoint files and run in this order, P4 last:

- **P1:** `crates/alp-app/src/macos/webview.rs`, its `mod` line in `macos.rs` and `crates/alp-app/Cargo.toml` (`objc2-web-kit`, `resvg` features).
- **P2:** `crates/alp-app/src/preview.rs` and `resources/preview/*` (HTML host page, `assets.sha256`).
- **P3:** the `xtask` asset copy and check (`bundle()` and a check step in `ci`).
- **P4:** `crates/alp-app/src/main.rs` (a `Tab::Preview` variant, tab strip, central panel), the menu (⌘3, `resources/locales/en-US/menu.ftl`), `ALPANA_TAB=preview` plus the screenshot hold, and `app.ftl`.

## By-eye pass (2026-12-15)

One corpus example per kind through the Preview tab. All 33 draw. Findings:

- ZenUML failed with "The operation is insecure": web storage throws on an opaque origin. The host page now loads under `https://preview.alpana.invalid/` (never resolves; the CSP still blocks every load; `check-preview-net` passes). The headless switch also lacked the ZenUML script and now uses `preview::read_scripts`.
- Event Modeling and User Journey emit `foreignObject` labels in places, so some labels are missing and the tab says so (decision 4).
- Block shows a literal `&nbsp;` in a label (plain-SVG label path).
- Large diagrams (C4, Swimlanes, Radar) ran past the window; the tab now has a Fit button (`ALPANA_PREVIEW_FIT=1` presses it once for screenshots).

## Amendment (CR-005)

The preview is no longer a third tab beside Canvas and Code, and ⌘3 is gone. It is a resizable pane
at the right of the Code tab, next to the Mermaid or Python editor (`mermaid_preview_pane` in
`alp-app`), open by default, hidden below about 640 pt of width and toggled by a **Preview**
toggle or the pane's ✕. On the Mermaid side it is this ADR's renderer, unchanged, fed with the
applied source; on the Python side it is the Render preview of ADR-0027. A document with shapes
that are not Mermaid (ADR-0028) cannot be drawn by Mermaid, so the pane shows only a message and
the Python preview, and the "not in this preview" and "Drawn by Mermaid's own library" notes do
not appear then (the latter is a tooltip on an ⓘ otherwise). A Free Hand canvas has no Mermaid
pane. `ALPANA_TAB=preview` is kept as an alias of `code`; `ALPANA_PREVIEW_FIT=1` presses Fit in the
pane. The screenshot waits for the Mermaid drawing only while that pane is on screen.

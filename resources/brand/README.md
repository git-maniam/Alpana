# Brand tokens

`tokens.json` is the single source of truth for Alpana's colours (spec Appendix F.3 and F.4). No colour literal exists anywhere else in the code base.

## Pipeline

1. Edit `tokens.json`.
2. Rebuild: `cargo build -p alp-ui`. `crates/alp-ui/build.rs` re-runs when the file changes and writes `$OUT_DIR/brand_tokens.rs`, which `crates/alp-ui/src/theme/brand.rs` includes. Nothing generated is committed.
3. Run `cargo test -p alp-ui`. The contrast tests check the new values against WCAG AA, and a parity test re-resolves the JSON independently of the build script.

Adding a semantic token needs only a key in both `semantic.light` and `semantic.dark`: the build script adds a field to `Palette` and the name to `Palette::NAMES`. To expose it as a `Theme` accessor, add one line to the `accessors!` list in `theme/mod.rs`.

## File layout

| Section | Content |
|---|---|
| `brand` | The F.3 palette, plus the F.4 dark variants (`vermilionDark`, `leafDark`, `indigoDark`). Hex values only. |
| `semantic.light`, `semantic.dark` | Role colours (`canvasBg`, `accent`, `panelBg`, `textPrimary`, ...). Both tables must define the same keys. |
| `syntax.light`, `syntax.dark` | One colour per `TokenClass` of the code editor. Both tables must define the same keys. |

Value syntax: `brand.<name>`, or `#RRGGBB`, optionally followed by `@<percent>` for alpha (`brand.terracotta@6`).

## Rules

- Use colours only through `alp_ui::theme::Theme` accessors (`canvas_bg()`, `accent()`, ...).
- Errors use the macOS system red, never vermilion (F.3).
- Panels use neutral macOS-like greys; the canvas and the code editor use rice paper (light) and earth floor (dark) (F.4).
- Brand decoration never reaches exported files (F.11).
- Do not change an F.3 or F.4 hex to make a contrast test pass. Record the failing pair in `KNOWN_EXCEPTIONS` in `crates/alp-ui/src/theme/tests.rs` with its measured ratio and tell the designer.

## Previewing

`cargo run -p alp-ui --example theme_preview` shows light and dark side by side: toolbar, tabs, buttons, selection and handles, syntax-coloured code and the dot-grid canvas.

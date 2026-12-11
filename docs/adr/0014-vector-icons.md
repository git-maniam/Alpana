# 0014: Vector icons on the canvas (`alp-icons`)

**Status:** accepted (Enterprise Diagrams (HLD), M-HLD step 2; spec `docs/ENTERPRISE_HLD_SPEC.md` §6–§7)

Architecture diagrams draw vendor icons (AWS, Azure, Google Cloud) and Alpana's basic shapes, which
are written in Mermaid as `service id(prefix:name)[Title]`. Until now the canvas drew only
`Prim::Path` and text. Nothing in the workspace could render SVG.

## Decision

- **New crate `alp-icons`** at layer 6, beside `alp-render`. It depends on no workspace crate,
  and no pack name appears in its Rust source.
  - **Registry.** `registry().resolve("aws:arch-amazon-ec2")` returns the sanitised Iconify body
    and view box of the preferred code, with its dark artwork if there is any.
    - Aliases (`resources/icon-packs/aliases/<prefix>.tsv`) are followed once.
    - Packs are the gzip Iconify JSON files that `cargo xtask icon-packs` writes. `build.rs`
      lists the files on disk and embeds them with `include_bytes!`.
    - Each prefix is decompressed on first use (`OnceLock`). `<prefix>-dark` packs are loaded only
      when dark artwork is asked for, and can't be addressed directly.
  - **Appearance rule** (`Resolved::pick`). Light appearance uses the light artwork. Dark
    appearance uses the dark artwork when it exists. Otherwise the light artwork is drawn on a
    light backing plate, because vendor terms forbid recolouring. Artwork drawn in `currentColor`
    (the `shape:` pack) is tinted instead. Canvas and export call the same function, so they
    can't disagree.
  - **Rasteriser** (feature `raster`, on by default): `rasterize(pick, w, h, tint, plate)` turns
    the icon into straight-alpha RGBA with resvg, keeping its aspect ratio, centred. It holds no
    state and no cache.
- **`Prim::Icon { code, rect, dark, tint, plate }`** in `alp-render`. Both colours come from
  theme tokens, supplied by the scene builder.
  - **SVG export** (`alp-render`, which depends on `alp-icons` with `default-features = false`,
    so no resvg) writes each distinct artwork once as a `<symbol>` in `<defs>` and every
    placement as `<use … color=tint>`. Icon bodies carry ids for gradients and clip paths, so
    inlining two copies would repeat ids. For the same reason the generator now prefixes dark
    artwork ids with `<prefix>-dark-<code>-`.
  - **Canvas** (`alp-canvas/src/icons.rs`) uploads rasters as egui textures.
    - Textures sit in an LRU in egui's temporary data. The key is code, size, artwork, plate and
      colours, and the budget is 64 MB of RGBA.
    - Raster sizes round up to 11 buckets (16 to 512 px on the longest side), so zooming doesn't
      rasterise every frame.
    - A failed raster is remembered, so it isn't retried every frame.
  - **Unknown code** (both paths): a dashed square in the tint colour, with `?` and the code.
  - **PNG export.** `render_scene_rgba`'s software rasteriser samples only the font atlas.
    `composite_icons` therefore draws icon rasters straight into the export buffer. Icons are
    composited **after** the other shapes, so in a PNG an icon is never covered by a line that
    crosses it. The canvas keeps scene order.
- **The cache lives in the canvas, not in `alp-icons`.** Spec §7.1 placed an LRU in `alp-icons`.
  The only consumer that keeps rasters is the canvas, and it must keep GPU textures, not RGBA
  copies. Export renders each icon once.

## Dependencies

| Crate | Version | Licence | Notes |
|---|---|---|---|
| `resvg` | 0.51.0 | Apache-2.0 OR MIT | `default-features = false`: no text, fonts or raster images (bodies are vector-only after sanitising) |
| `usvg` | 0.51.0 | Apache-2.0 OR MIT | through resvg |
| `tiny-skia` | 0.12.0 | BSD-3-Clause | through resvg |
| `roxmltree` | 0.21.2 | MIT OR Apache-2.0 | also the generator's parser |
| `svgtypes`, `simplecss`, `kurbo`, `strict-num` | 0.16.2, 0.2.2, 0.13.1, 0.1.1 | MIT / Apache-2.0 | through usvg |
| `flate2`, `serde_json` | 1.1.11, 1.0.157 | MIT OR Apache-2.0 | already in the workspace |

- **Licences** were checked by hand against `deny.toml`'s allow list (2026-12-11), covering every crate in `cargo tree -p alp-icons`: all are allowed. The less common ones are `arrayref` (BSD-2-Clause), `tiny-skia` (BSD-3-Clause), `memchr` (Unlicense OR MIT), and `fearless_simd`, `filtra*` and `polycool` (Apache-2.0 OR MIT), which come in through resvg 0.51.
  `cargo deny` doesn't run locally, and CI stops before it while the theme contrast test fails.
- **Platform.** All of these are pure Rust. None uses Metal, a system framework or `unsafe` in
  Alpana's code.
- **Minimum macOS:** see "Evidence" below.

## Evidence

- **Every bundled icon renders.** All 1,678 icons, light and dark appearance (3,356 renders),
  parse in usvg and draw non-empty pixels (`alp-icons` test `every_bundled_icon_rasterizes`).
- **Cold first draw.** 300 distinct icons at 80 px, including decompressing and parsing every
  pack, take **33–56 ms** in a release build on Apple Silicon. The budget (spec §13.3) is 150 ms.
  Measure with `cargo test -p alp-icons --release -- --ignored --nocapture cold_first_draw`.
- **Bundle size.** The embedded packs add about 1.5 MB to the binary (spec §6.3).
- **Minimum macOS** (`cargo xtask check-minos`, 2026-12-11, with `alp-icons` linked into the app): `arm64: minos 11.0 (want 11.0)`, `x86_64: minos 10.12 (want 10.12)`. No version pins were needed.

## Consequences

- **Spec §7.1** said packs are "loaded from `resources/icon-packs/generated/` inside the bundle".
  They are embedded in the binary instead. There is no runtime resource lookup, and screenshots,
  tests and the bundle all behave the same.
- **Every exhaustive `match` on `Prim`** needs an `Icon` arm. The non-test ones are the SVG
  writer, the canvas painter and its bounds walk, and the palette's outline painter, which skips
  icons until vendor tiles arrive in step 7.
- **Palette and gallery previews** draw no icons yet. Step 7 adds the vendor palette tiles and
  the icon browser.

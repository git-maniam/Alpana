# Alpana

Alpana is a native macOS diagramming app written in Rust. It shows an infinite canvas, and every diagram is stored as Mermaid text. Edits on the canvas rewrite only the affected lines of the Mermaid source, and edits in the code tab update the canvas. The UI uses egui/eframe on the glow (OpenGL) backend.

Each `.mmd` file holds the Mermaid source followed by a layout block, a comment block `%% @alpana v1 ... %% @end` (deflate and base64). The layout block stores geometry, so moving an element changes only the block, not the Mermaid code. The format is in the spec, Appendix E.

The app icon is a **kolam** (Hrudaya Kamalam).

## Status

- **Done:** milestones M0 (foundations), M1 (infinite canvas core), M2 (Mermaid common and Code tab), M3 (flowchart end to end), M4 (FreeGraph family) and M5 (Structured family). The registry lists all 33 Mermaid diagram types. 19 have a parser, serializer, edit planner, scene and layout. The other 14 are detected and listed in the registry only.
- **In progress: Enterprise HLD** (`architecture-beta` diagrams with AWS, Azure and Google Cloud icons). Steps 1 to 6 are done: the icon-pack generator, the `alp-icons` crate, the Architecture parser and serializer, the edit planner, port-based layout with built-in icons, and sidecar presets and canvas-only styles. Step 7 (palette, gallery, inspector) is paused and not yet started in code. Steps 8 to 10 are not started. See [docs/ENTERPRISE_HLD_SPEC.md](docs/ENTERPRISE_HLD_SPEC.md) §16.
- **Next:** M6 (Hierarchy and DataChart types), then M7 (Architecture and C4). See [docs/EXECUTION_PLAN.md](docs/EXECUTION_PLAN.md).

## Known issues

- **CI is red:** the test `theme::tests::contrast_meets_wcag_aa_except_documented_pairs` in `alp-ui` fails. In light mode, the `success` colour is 3.30:1 on the canvas and editor backgrounds, below the 4.5:1 AA target. This needs a decision on the brand tokens.
- **AWS icons (spec O5, §12.2):** Owner decision 2026-12-14: keep bundling the AWS icons. No written AWS permission is on file (checked 2026-12-12, §12.2), so the legal risk is the owner's; the import-on-first-use fallback stays available. GCP icons are Apache-2.0.
- **Dark appearance:** Mermaid-themed scenes are hard to read in the dark appearance, because the default theme's dark ink is drawn on the dark canvas.

## Requirements

- Rust toolchain from rustup. `rust-toolchain.toml` pins 1.100.1 and both Darwin targets.
- Minimum macOS: 12 Monterey, Apple Silicon (arm64) only (ADR-0018).

## Build, run and test

```sh
cargo xtask ci                      # fmt, clippy, tests, cargo-deny, oracle, release build, minos check
cargo xtask bundle                  # builds target/bundle/Alpana.app (set ALPANA_SIGN_IDENTITY for Developer ID)
cargo xtask check-minos             # checks the minimum macOS of each slice
cargo xtask oracle                  # renders with the pinned mmdc (setup below)
cargo xtask icon-packs [--check]    # regenerates the vendor icon packs; --check fails if stale
cargo xtask corpus                  # refreshes corpus/ from the Mermaid 12.3 docs
cargo test -p <crate> <name>        # single test
cargo bench -p alp-canvas --bench frame
```

Oracle setup, which the `oracle` tests need (without it they skip):

```sh
cd tools/oracle && npm ci --ignore-scripts && npx puppeteer browsers install chrome-headless-shell
```

Run the app from a bundle, with a file if you want:

```sh
open -a "$PWD/target/bundle/Alpana.app" file.mmd
```

Screenshots for checking UI work, without showing a window:

```sh
ALPANA_SCREENSHOT=/tmp/x.png target/debug/Alpana [file.mmd]
```

Combine with `ALPANA_TAB=canvas|code` and `ALPANA_APPEARANCE=light|dark`. The full list of environment switches is in [CLAUDE.md](CLAUDE.md).

## Repository layout

- `crates/`: the Rust workspace, layered from the app down to the I/O:
  - `alp-app` is the macOS shell, the only place `unsafe` is allowed (the objc2 module).
  - `alp-ui` and `alp-canvas` are the editor and the canvas.
  - `alp-sync` keeps canvas and code in sync.
  - `alp-core` holds the document model and commands.
  - `alp-diagrams` has one file per diagram type, plus the registry. `alp-graphlike` is the shared engine for graph-like types.
  - `alp-mermaid-common`, `alp-layout`, `alp-render` and `alp-icons` are the shared building blocks.
  - `alp-io` and `alp-export` handle files and export.
  - `alp-testkit` holds the corpus runner, the round-trip harness and the oracle.
- `xtask/`: build, bundle, CI, icon-pack and corpus commands.
- `corpus/`: Mermaid examples per diagram type, taken from the official docs, each with an `expected.json`.
- `docs/`: plans, the Enterprise HLD spec, UI direction, and the ADRs in `docs/adr/`.
- `resources/`: brand tokens and icon, and the icon packs (`resources/icon-packs/`).
- `ZipFiles/`: the vendor icon zips (AWS and Azure) that `cargo xtask icon-packs` turns into the bundled packs. GCP icons come from an Iconify set, not from a zip.

## Documentation

- [Alpana_Specification.md](Alpana_Specification.md): the product and engineering specification.
- [CLAUDE.md](CLAUDE.md): commands and ground rules for working in the repo.
- [docs/EXECUTION_PLAN.md](docs/EXECUTION_PLAN.md): the milestone plan.
- [docs/ENTERPRISE_HLD_SPEC.md](docs/ENTERPRISE_HLD_SPEC.md): the Enterprise HLD spec, with the status in §16.
- [docs/adr/](docs/adr/): architecture decision records 0001 to 0015.

## Licence

See [LICENSE](LICENSE).

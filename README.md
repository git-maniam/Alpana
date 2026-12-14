# Alpana

Alpana is a native diagramming app written in Rust, with macOS and Windows support. It shows an infinite canvas, and every diagram is stored as Mermaid text. Edits on the canvas rewrite only the affected lines of the Mermaid source, and edits in the code tab update the canvas. The UI uses egui/eframe on the glow (OpenGL) backend.

Each `.mmd` file holds the Mermaid source followed by a layout block, a comment block `%% @alpana v1 ... %% @end` (deflate and base64). The layout block stores geometry, so moving an element changes only the block, not the Mermaid code. The format is in the spec, Appendix E.

The app icon is a **kolam** (Hrudaya Kamalam).

## Status

- **Done:** milestones M0 to M8. All 33 Mermaid diagram types have a parser, canonical serializer, edit planner, scene and layout; the editor (palette, canvas, inspector), the Code tab with Problems, the New Diagram gallery, themes (including handDrawn), PNG, SVG and PDF export, Markdown files with several diagram blocks, the Free Hand canvas (`.alpdiag`, a mixed canvas of Mermaid blocks, free shapes and cloud icons), generated and editable Python for 22 diagram types (syntax highlighted, with a Render preview), paste-and-redraw from Mermaid or Python, Enterprise HLD icon packs, VoiceOver support and the Fluent string scaffold. Deferred to M9: the WKWebView Preview tab ([ADR-0022](docs/adr/0022-wkwebview-preview.md)).
- **Next:** the owner's review of the Free Hand and Python work, then M9, the release: signing, notarization and the DMG. See [docs/RELEASING.md](docs/RELEASING.md) and [docs/EXECUTION_PLAN.md](docs/EXECUTION_PLAN.md).
- Release notes: [docs/RELEASE_NOTES_0.1.0.md](docs/RELEASE_NOTES_0.1.0.md).

## Python and Render preview

The Code tab of every document has a Mermaid / Python toggle. The Python side shows a program generated from the diagram (Graphviz or Diagrams); you can edit it or paste Python over it, and a dialog asks before the canvas is redrawn. Pasted Python is parsed with a safe subset and never executed, and it is drawn as the type of the document (Flowchart, Class, State, ER, Architecture, Mindmap and Tree View write it themselves; any other type gets a Flowchart). The **Render preview** button runs only the program regenerated from the diagram, never the edited text (ADR-0027). It needs the preview runtime: `tools/setup-preview-runtime.sh` and `brew install graphviz`. `docs/examples/payment_gateway.py` is the standing test file for pasted Python.

## Known issues

- **AWS icons (spec O5, §12.2):** Owner decision 2026-12-14: keep bundling the AWS icons. No written AWS permission is on file (checked 2026-12-12, §12.2), so the legal risk is the owner's; the import-on-first-use fallback stays available. GCP icons are Apache-2.0.
- **Dark appearance:** Mermaid-themed scenes are hard to read in the dark appearance, because the default theme's dark ink is drawn on the dark canvas.

## Requirements

- Rust toolchain from rustup. `rust-toolchain.toml` pins 1.100.1 and the `x86_64-pc-windows-msvc` target.
- On Windows, install the Microsoft C++ build tools for the MSVC target.
- On macOS, the documented minimum is macOS 12 Monterey on Apple Silicon (ADR-0018); add the appropriate Rust target when building there.

## Build, run and test

Run the app from the workspace:

```sh
cargo run -p alp-app
```

The commands below include macOS-specific release and packaging steps:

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

On macOS, run the app from a bundle, with a file if you want:

```sh
open -a "$PWD/target/bundle/Alpana.app" file.mmd
```

On macOS, capture screenshots for checking UI work without showing a window:

```sh
ALPANA_SCREENSHOT=/tmp/x.png target/debug/Alpana [file.mmd]
```

Combine with `ALPANA_TAB=canvas|code` and `ALPANA_APPEARANCE=light|dark`. The full list of environment switches is in [CLAUDE.md](CLAUDE.md).

## Repository layout

- `crates/`: the Rust workspace, layered from the app down to the I/O:
  - `alp-app` provides the application shell and platform integrations for macOS and Windows.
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
- [docs/adr/](docs/adr/): architecture decision records.

## Licence

See [LICENSE](LICENSE).

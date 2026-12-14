# Contributing to Alpana

Thanks for helping. Alpana is a native macOS diagramming app in Rust, where every diagram is stored as Mermaid text. Bug reports, fixes, corpus cases and docs improvements are welcome.

For anything large (a new crate, a new dependency, a change to the UI toolkit or rendering approach), open an issue first so we can agree on the approach before you write code.

Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

**Security problems:** do not open a public issue. See [SECURITY.md](SECURITY.md).

## Setup

- macOS 12 or later on Apple Silicon (arm64). There is no Intel build.
- Rust from **rustup** (`brew install rustup`, then put `/opt/homebrew/opt/rustup/bin` first on `PATH`). Homebrew's own `rust` lacks the target that `rust-toolchain.toml` pins.
- Optional, for the Mermaid oracle tests: `cd tools/oracle && npm ci --ignore-scripts && npx puppeteer browsers install chrome-headless-shell`. Without it those tests skip.

```sh
cargo xtask ci        # fmt --check, clippy -D warnings, tests, cargo-deny, oracle, release build, minos check
cargo xtask bundle    # builds target/bundle/Alpana.app
cargo test -p <crate> <name>   # a single test
```

`cargo xtask ci` runs the same gates as `.github/workflows/ci.yml`. Run it before you open a pull request.

## Pull requests

- Keep each PR to one change, and say what it fixes and how you checked it.
- Add or update tests. New behaviour needs a test, and a bug fix needs one that fails without the fix.
- For UI changes, include a screenshot. `ALPANA_SCREENSHOT=/tmp/x.png target/debug/Alpana [file.mmd]` renders off-screen and saves a PNG, so no window appears. See [CLAUDE.md](CLAUDE.md) for the `ALPANA_TAB`, `ALPANA_APPEARANCE` and related switches.
- PRs are squash-merged, so your commit history inside a PR doesn't matter. The maintainer's commits to `main` are signed, and `main` requires signed commits.
- By contributing you agree your work is licensed under the project's [MIT licence](LICENSE).

## Rules that apply to every change

These are enforced in review. The full list is in [CLAUDE.md](CLAUDE.md).

- **Mermaid syntax:** the official Mermaid v12.3 docs are the source of truth. If the spec disagrees with them, the docs win. Flag it and update [Alpana_Specification.md](Alpana_Specification.md).
- **One file per diagram type (ADR-0007):** everything specific to a type lives in `crates/alp-diagrams/src/<kind>.rs`. Kind files never import each other. Shared code goes in `alp-mermaid-common`, `alp-layout` or `alp-render`, and never names a concrete kind. A new type is a new file plus one line in the `register_kinds!` list in `alp-diagrams/src/registry.rs`.
- **Round trip:** an unchanged document must re-save byte-identical, and one canvas edit must change only the affected lines. Every serializer output must pass `mmdc`. Check a type with `ALPANA_KIND=<id> cargo test -p alp-sync --test conformance`.
- **Untrusted input:** treat all opened and pasted Mermaid as untrusted. Never execute `click` callbacks, open links only on ⌘-click after confirmation and only for http, https or mailto, and keep the recursion (1,000) and size (10 MB) caps. No network access by default and no telemetry.
- **`unsafe`:** allowed only in `alp-app`'s `objc2` integration module, and every block needs a `// SAFETY:` comment.
- **Dependencies:** check a crate's minimum macOS before adding it. The floor is macOS 12.
- **UI toolkit and rendering:** egui/eframe on the glow (OpenGL) backend. Changing this needs an ADR in `docs/adr/NNNN-title.md`.
- **Colours:** use brand colours only through semantic tokens. Edit `resources/brand/tokens.json`, which generates the constants, and don't hard-code hex values elsewhere.
- **Strings:** UI strings live in Fluent files. Mermaid keywords and the name "Alpana" are never translated.
- **Brand and culture:** call the icon a *kolam* (Hrudaya Kamalam), never "an Alpana", and don't describe Alpana as a type of rangoli. Motifs are nature and geometric only, with no religious or political symbols.
- **Exports:** exported files never contain brand decoration.

## Corpus and tests

`corpus/<diagram-type>/` holds every example from that type's official docs page plus edge cases. If you find a document that parses or round-trips wrongly, add it there, and list documents Mermaid itself rejects in `corpus/<kind>/INVALID`. Run the whole corpus with `cargo test -p alp-testkit --test corpus`.

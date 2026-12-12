# Remaining work and handoff

This is the current follow-up to `BUG_REGISTER.md` and the original production-readiness report. The register retains the original observations; its remediation-progress section records changes since the audit. The application is not yet release-certified.

## Release blockers: verify on macOS

1. **BUG-018 — save and reopen:** In the current build, create a Flowchart TD, add and connect two objects, open Code, save as `Untitled.mmd`, close the tab and reopen the file. Repeat with Event Modeling and Block, including saving immediately after a canvas edit. Verify the saved source, canvas objects and connections all survive. The stale-code-buffer race is fixed and disk round-trip tests pass, but the user's exact live sequence has not been verified.
2. **BUG-001 — unsaved changes on quit:** With multiple dirty tabs, verify red-window close, menu Quit, Cmd-Q and Dock Quit. Exercise Save, Don't Save, Cancel and a canceled/failed Save As. Dock Quit is routed through the same close handler by a macOS delegate method; test actual AppKit behavior and system shutdown. The handler intentionally does not replace a future implementation provided by winit; if installation fails, inspect the warning and update the integration.
3. **BUG-016 / BUG-017 — native file handling:** Confirm `.mmd`, `.mermaid` and `.md` files can be chosen in the unfiltered Open dialog. Build with `cargo xtask bundle`, install/register the resulting app through the intended distribution process, then verify Finder Open With and double-click for `.mmd` and `.mermaid`, including when another app owns the extension. The universal, ad-hoc-signed local bundle is not a signed distribution or proof of LaunchServices registration.
4. **BUG-004 — diagram readability:** Check architecture diagrams at fit zoom in both appearances, with explicit Mermaid themes, and Gantt bar labels. Low-zoom architecture labels are enlarged and overlapping labels may be omitted. Verify dense diagrams remain understandable and assess appearance/contrast against the actual screenshots.

## Functional and visual follow-up

- **BUG-006:** Test the explicit PNG/SVG/Mermaid choice and native Save dialog on macOS, including extensionless names, mismatched extensions, existing outputs, cancellation and failures. Individual export files are written atomically; a multi-file icon-pack export is not transactional as a group.
- **BUG-009:** Open many tabs at minimum window width and verify the horizontal scrollbar, active-tab reveal, close controls and fixed New button.
- **BUG-010:** Verify Open Recent and error messages for nonexistent paths and directories, including Finder and command-line launches.
- **BUG-011 / BUG-012:** Recheck the minimap and diagram labels at multiple window sizes and zoom levels, plus the About modal and palette footer. The canvas now honors bold diagram text, the inspector distinguishes diagram and document titles, and disabled text contrast is improved. Confirm that dense diagrams remain usable when no minimap position is unobstructed.
- **BUG-013:** Verify external modification and deletion warnings during Save, Save As, and quit; an external change can still race between the check and the write. UTF-16/UTF-32 BOM files now receive UTF-8 conversion guidance.
- **BUG-015:** Verify file drops from Finder and unknown diagram diagnostics in the live app.
- **QA-018 / QA-019 (`docs/QA_BUG_LOG.md`):** Fixed in code and covered by unit tests (`crates/alp-app/src/main.rs`): `open_dialog`, `save`, and `export_selected` now set their starting folder via `dialog_start_dir` (active document parent -> recent existing folder -> `~/Documents` -> `$HOME`) and derive default filename stems from the saved filename or sanitized diagram title (`document_file_stem`); `close_tab` and `open_gallery` clear `self.status`. Still verify native Open/Save/Export macOS dialogs interactively in the running app.
- **BUG-014:** Fluent localization and the content/branding policy discrepancy remain open. Migrating the hard-coded UI strings and choosing how to address existing branding require a scoped design and the approval required by the project engineering instructions.

## Verification commands

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --offline
ALPANA_QA_REPORT=/tmp/alpana-qa-results.json cargo run --offline --manifest-path qa/qa_runner/Cargo.toml
ALPANA_CLI_REPORT=/tmp/alpana-cli-results.json python3 qa/scripts/run_cli_and_visual_audit.py
```

Build the debug app before the CLI harness (`cargo build -p alp-app --offline`). The CLI harness launches the app and writes screenshots to a temporary directory. The QA runner's deep architecture probe has a five-second threshold and can fail under concurrent release compilation even when the subprocess exits successfully; rerun without concurrent load and inspect its timing. Some workspace performance, QA and oracle tests are ignored by default; the original report lists the additional release checks.

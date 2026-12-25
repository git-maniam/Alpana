# Wake up and smell the coffee

The resume bookmark for Alpana. Written 2026-12-21 at the end of the day. Say **"Wake up and smell the coffee"** at the start of a session and read this file first.

## Where things stand

- Branch `main`, everything pushed. Milestones M0 to M5 are done; CR-001 to CR-029 are built (the next free number is **CR-030**).
- This stretch finished the CR-013 audit items P0 to P3 plus a bug bash (`docs/QA_BUG_LOG.md`): CR-014 to CR-029. Plans and status: `docs/CR-013_AUDIT.md`, the spec's CR table and Appendix G.4 (`Alpana_Specification.md`).
- The last full `cargo xtask ci` was **green at `e3d356b`**. CR-027 (Normalise grid), CR-028 (Class member dragging), CR-029 (gallery Tutorial) have only fmt, clippy and `cargo test --workspace`.

## Start here (in this order)

1. `export PATH=/opt/homebrew/opt/rustup/bin:$PATH`, then `git pull` and `cargo xtask ci` (about 20 minutes). Fix anything red before new work.
2. Try the new gestures by hand (nobody has used them in the live app yet). Build with `cargo build -p alp-app`, then `ALPANA_SCREENSHOT=/tmp/x.png target/debug/Alpana file.mmd` for a look, or open the app:
   - Sequence: drag a participant into or out of a box (CR-020).
   - Block: drop a block on an empty cell (CR-021).
   - Use Case: actor looks and icon codes (CR-022).
   - GitGraph: drag a branch lane to reorder it (CR-024).
   - Grid Layout: Auto-Adjust renumbers rows and columns (CR-027); a State or Class base drags into `config.grid.placements` (CR-026).
   - Class: select a class, drag a member row (CR-028).
   - Gallery: the Tutorial choice after Blank (CR-029).
3. Pick from the open list below.

## Session log 2026-12-24

- `cargo xtask ci` is **green** on `main` with NFR-002 and NFR-012 in (2026-12-25).
- Done: NFR-002 (pinned actions); NFR-012 (`tofu fmt` on a worker thread, Cancel writes as generated; `format_cancellable` in `alp-export`). NFR-012's app side has no automated test: hand-check Export > OpenTofu with a real `tofu` and a slow `fmt`.
- Commit signing: a new SSH key `~/.ssh/github_signing_key_new` (set as `user.signingkey`); `ssh-add` it each session. Register it on GitHub as a Signing Key (owner).
- NFR-013 built (WKContentRuleList in `webview.rs`; host page loads only once the list is attached, fail closed). Checked: unit test of the rules, headless Mermaid and ZenUML renders, `check-preview-net`. NOT shown: an actual blocked request under the rule list (CSP also blocks it).
- NFR-014 built (`crates/alp-app/src/diag.rs`): log file `~/Library/Logs/Alpana/alpana.log` (0600, rotated at 1 MiB), default `warn` release / `info` debug, `RUST_LOG` overrides, panic hook logs place, thread and backtrace but not the message. Checked: unit test of file mode and rotation, a real launch with `HOME` redirected. NOT exercised: the panic hook itself. Seen: the open-file warning appears twice for one bad path argument (pre-existing double open, not looked into).
- **NFR-014 was pushed before its full CI finished** (Mac restart; the run was stopped during the oracle tests). Last full green CI: the NFR-013 commit `1212271`. Run `cargo xtask ci` first when resuming; NFR-014 passed fmt, clippy and its unit test only.
- Next: NFR-005/009, NFR-015, then plans for the feature candidates.

## Open work, in suggested order

**Features (each needs a plan; pick one)**
- GitGraph: drag to empty space creates a branch (a connector that ends on nothing).
- Grid Layout: line hops.
- ZenUML: `group`, `ref` and dividers (`====`); the ZenUML oracle is weak (self-check only).
- Kanban: `:::class`, `::icon()`, the `kanban Todo` header statement, `)`/`))` openers.
- Timeline, User Journey and Kanban styling through the canvas.
- GitGraph rotated commit labels and per-branch theme variables.
- Event Modeling: code editor for data blocks (Mermaid draws no entity, note or gwt).
- Gantt: `click` through the canvas; ids outside `[\w-]`; several statements per line.
- Preview as a WKWebView tab (ADR-0022): check what is left first, the Code tab now has a preview pane.
- Class: dragging a member to another class (only reordering within a compartment exists).

**P4 NFR items (details in `NFR_Scan.md`, another author's untracked file; do not commit it without the owner)**
- NFR-002 DONE 2026-12-24 (actions pinned to SHAs, cargo-deny 0.22.3; dependabot already covers actions); NFR-003 Code-window accessibility (Tab order, VoiceOver, long files, OpenTofu dialogs); NFR-005 export directory symlink and TOCTOU checks; NFR-009 `--require-hashes` for the bundled Python runtime; NFR-015 split the monolithic files.

**Needs the owner or art (do not tick these)**
- GitHub hosted CI fails before any step: runner label `macos-14-arm64-us-default` is not supported. Pushes also print "Bypassed rule violations" (protect `main`, NFR-001). Do not change the label without the owner.
- OpenTofu hand click-through (export, Apply, Discard, paste, Redraw), Tab order, VoiceOver, long files.
- Azure portal Private DNS and secret icons (blocked on a decision); icon items O2 (Key Vault numbering), O4 (no general Entra ID icon), O11 (no AlloyDB icon); O10 (spec section 12.24 versus the 12.3 grammar).
- O5 AWS icon rights; trademark and name search; domain; GitHub release.
- DAC review and the manual Render preview check on the bundled app.
- DMG background artwork; by-eye checks (Finder icon, PDF in Preview, VoiceOver).
- The Tutorial template is generic (name, header, comments, docs link). Per-type lessons are a content job.

## Gotchas

- Commit and push straight to `main`; end commits with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Never `git add -A` blindly: `NFR_Scan.md` is untracked on purpose.
- Edit planners return `None` for batches; the engine then regenerates the body. Check with the kind's `tests_edits.rs` style tests.
- Inspector schema changes need `ALPANA_BLESS=1 cargo test -p alp-ui --test schema_ftl`; kind snapshots need `ALPANA_UPDATE_SNAPSHOTS=1`.
- One file per diagram type; kind files never import each other; no hard-coded hex colours; `unsafe` only in `alp-app`'s objc2 module.
- Long foreground runs get backgrounded after 120 s: use a background job and wait.
- Memory files in `~/.claude/projects/-Users-rsmaniam-Projects-Alpana/memory/`: never rewrite one with `open(p,'w').write(open(p).read()...)` (it truncates); read first, then write.
- Do not mention or reuse the screenshot that once captured the user's whole screen.

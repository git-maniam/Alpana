# NFR Scan — Read-Only Security, Performance & NFR Audit

**Date:** 2026-12-19  
**Repository revision observed:** `3b948c5` (initial preliminary pass by OpenAI at `b8cd137`)  
**Status:** Read-only audit complete for inspected surfaces (see [Coverage and Follow-Up](#coverage-and-follow-up) for remaining dynamic/historical checks). **No source code, configuration, or repository settings were modified.** Fixes are deferred until Claude Code finishes functional implementation.

---

## Executive Summary

No **Critical** vulnerabilities were confirmed in the inspected codebase. There is **1 High**, **14 Medium**, and **7 Low** finding (22 total), ordered strictly by severity below. Existing IDs `NFR-001`–`NFR-006` from the preliminary draft are preserved unchanged.

| ID | Category | Severity | Effort | Summary |
| --- | --- | --- | --- | --- |
| NFR-001 | Security / DevSecOps | High | S | `main` rulesets lack required PRs, independent approvals, and required CI checks |
| NFR-002 | Security / Supply chain | Medium | M | CI actions and `cargo-deny` install use mutable tags / `@master` / unpinned versions |
| NFR-003 | Accessibility | Medium | M | Code-window Tab order, VoiceOver speech, long-file editor, and OpenTofu dialogs unverified |
| NFR-004 | Reliability / Data integrity | Medium | S | Failed rollback in `tofu.rs` can silently leave newly created export files behind |
| NFR-005 | Security / Data integrity | Medium | M | OpenTofu export checks symlinks only on final names (no parent check / path-based TOCTOU) |
| NFR-006 | Security / Supply chain | Medium | S | `qa/qa_runner/Cargo.toml` and `Cargo.lock` out of sync; `--locked` advisory check failed |
| NFR-007 | Security / Memory safety | Medium | S | Unchecked ObjC pointer casts to `*const NSString` in `webview.rs` |
| NFR-008 | Security / Supply chain | Medium | S | `ci.yml` omits top-level `permissions:` block and runs `npm ci` without `--ignore-scripts` |
| NFR-009 | Security / Supply chain | Medium | M | Bundled Python `diagrams` runtime install lacks `--require-hashes` (and `setup-preview-runtime.sh` omits `-I` / `--only-binary :all:`) |
| NFR-010 | Reliability / Deadlock | Medium | S | `alp-dac` drains `stderr` then `stdout` sequentially in one thread (pipe-buffer deadlock risk) |
| NFR-011 | Security / Data integrity | Medium | S | `alp-io` `load()` has metadata-to-read TOCTOU; `save_atomic()` uses predictable temp path with `File::create` |
| NFR-012 | Performance / UI responsiveness | Medium | M | `alp_export::tofu::format()` blocks UI thread (up to 25 s worst case) and leaves detached threads on timeout |
| NFR-013 | Security / Defense in depth | Medium | M | `WKWebView` relies solely on CSP with no `WKContentRuleList` network blocker |
| NFR-014 | Observability / Diagnostics | Medium | M | Sparse `tracing` usage, silent default `EnvFilter`, no log sink, and no panic hook |
| NFR-015 | Maintainability | Medium | L | Multiple monolithic files (1,400–5,430 lines) increase review and regression risk |
| NFR-016 | Reliability / Data integrity | Low | S | `prefs.rs` uses non-atomic `std::fs::write` and discards save/parse errors |
| NFR-017 | Security / Supply chain | Low | S | `deny.toml` allows wildcard crate versions (`wildcards = "allow"`) |
| NFR-018 | Security / Temp hygiene | Low | S | Predictable temp directory names under shared `std::env::temp_dir()` |
| NFR-019 | Reliability / Process control | Low | S | `alp-dac` timeout kills child process group via `/bin/kill` subprocess instead of syscall |
| NFR-020 | Security / CI tooling | Low | S | `tools/oracle/render.mjs` runs Puppeteer Chromium with `--no-sandbox` |
| NFR-021 | Compliance / Licensing | Low | S | Verify exact bundled Graphviz 16.1.2 license (EPL-1.0 vs EPL-2.0) and vendor icon notices |
| NFR-022 | Error handling | Low | S | Silent error discards in `export_tofu` format call and headless preview SVG write |

---

## High

### NFR-001 — Changes to `main` are not gated by review and passing checks

- **Category:** Security / DevSecOps
- **Severity:** High
- **Location:** GitHub repository rulesets `29489693` and `29488962`; `.github/workflows/ci.yml`
- **Description:** The active rules restrict branch changes and require signed commits on `main`, but their rules do not require pull requests, independent approval, or successful status checks before updates. The branch protection API reports no classic protection. The administrator role can bypass the branch update restriction. A signed commit establishes provenance, not correctness; defective or malicious changes can reach `main` without CI or independent review.
- **Recommendation:** Require pull requests, at least one independent approval, and the applicable CI checks on `main`; restrict and audit bypass access. Assess how this applies to a single-maintainer workflow.
- **Effort estimate:** S

---

## Medium

### NFR-002 — CI actions and installed security tooling are not immutable

- **Category:** Security / Supply chain
- **Severity:** Medium
- **Location:** `.github/workflows/ci.yml:15`, `.github/workflows/ci.yml:16`, `.github/workflows/ci.yml:21`, `.github/workflows/ci.yml:22`, `.github/workflows/ci.yml:28`; `.github/workflows/dependency-policy.yml:20`, `.github/workflows/dependency-policy.yml:21`
- **Description:** Actions use mutable version tags or `master` (e.g. `dtolnay/rust-toolchain@master`); CI installs the latest available `cargo-deny` with no version pinned. Changes upstream can alter executed code or security checks without a repository change.
- **Recommendation:** Pin GitHub Actions to reviewed full commit SHAs, pin `cargo-deny` to an exact version (`--version <x.y.z> --locked`), and automate reviewed update proposals via Dependabot or Renovate.
- **Effort estimate:** M

### NFR-003 — Code-window accessibility remains unverified

- **Category:** Accessibility
- **Severity:** Medium
- **Location:** `OPENTOFU_PROGRESS_LOG.md`, handoff and manual verification notes; OpenTofu code editor and dialogs
- **Description:** The progress log records that complete Tab order, VoiceOver speech, long-file editor behavior, and several dialog flows remain unverified. Keyboard and screen-reader users may encounter barriers that screenshots and automated tests do not reveal.
- **Recommendation:** Perform and document keyboard-only and VoiceOver checks in both light and dark appearances, including all five files, draft actions, dialogs, preview controls, and long files. Track and fix failures before acceptance.
- **Effort estimate:** M

### NFR-004 — Failed rollback can leave newly created export files behind

- **Category:** Reliability / Data integrity
- **Severity:** Medium
- **Location:** `crates/alp-export/src/tofu.rs:263`
- **Description:** If a later file replacement fails, rollback removes newly created files. A failed removal is recorded only when the target previously existed (`if restored.is_err() && had[i]`), so a newly created file can remain after a failed export without a `RollbackFailed` report. The folder may contain a partial set of files despite the documented rollback behavior.
- **Recommendation:** Record all failed rollback operations (both failed restores of pre-existing files and failed removals of newly created files), identify remaining paths in the error, and add unit tests exercising failure handling for both cases.
- **Effort estimate:** S

### NFR-005 — Export directory can change between safety checks and writes

- **Category:** Security / Data integrity
- **Severity:** Medium
- **Location:** `crates/alp-export/src/tofu.rs:129`, `crates/alp-export/src/tofu.rs:202`
- **Description:** The exporter checks the five final names for symlinks but explicitly does not check parent directories; it then performs path-based staging, backup, and rename operations. A local actor able to modify the selected directory path during export could redirect operations (TOCTOU race). The impact depends on local filesystem permissions and the selected export location.
- **Recommendation:** Define the expected symlink policy and use directory-relative operations anchored to a securely opened directory handle (`openat`/`renameat` or `cap-std`), with `O_NOFOLLOW` and identity checks where available. Add race and symlink cases to the export verification plan.
- **Effort estimate:** M

### NFR-006 — QA runner lockfile cannot be validated as committed

- **Category:** Security / Supply chain
- **Severity:** Medium
- **Location:** `qa/qa_runner/Cargo.toml`, `qa/qa_runner/Cargo.lock`
- **Description:** `cargo deny --manifest-path qa/qa_runner/Cargo.toml --locked check advisories` failed because Cargo requires the lockfile to be updated. Its dependencies therefore were not checked in this pass, and locked builds of that runner are not reproducible with the current manifest and lockfile.
- **Recommendation:** Reconcile `qa/qa_runner/Cargo.toml` and `Cargo.lock` in a reviewed change, then run advisory checks with `--locked` and include the runner in CI dependency policy automation.
- **Effort estimate:** S

### NFR-007 — Unchecked Objective-C pointer casts to `*const NSString` in WebView bridge

- **Category:** Security / Memory safety
- **Severity:** Medium
- **Location:** `crates/alp-app/src/macos/webview.rs:141-143`, `crates/alp-app/src/macos/webview.rs:151`
- **Description:** The WebView completion handler casts `WKJavaScriptExceptionMessage` (`o`) and the JavaScript evaluation `result` pointer directly to `*const NSString` without checking `isKindOfClass:` at runtime. If WebKit ever returns a non-`NSString` object (e.g., `NSNumber`, `NSDictionary`, or `NSNull`), dereferencing it as `NSString` triggers undefined behavior or a crash inside the one module permitted to use `unsafe`.
- **Recommendation:** Validate runtime class membership with `isKindOfClass:` against `NSString` (or downcast safely via `objc2`'s `downcast_ref::<NSString>()`) before calling `.to_string()`, falling back to a diagnostic error string on unexpected types.
- **Effort estimate:** S

### NFR-008 — `ci.yml` omits least-privilege `permissions:` and runs `npm ci` with lifecycle scripts enabled

- **Category:** Security / Supply chain
- **Severity:** Medium
- **Location:** `.github/workflows/ci.yml` (top-level), `.github/workflows/ci.yml:24`
- **Description:** Unlike `.github/workflows/dependency-policy.yml:14-15` (which declares `permissions: contents: read`), `ci.yml` omits a `permissions:` block and inherits the repository's default `GITHUB_TOKEN` permissions. Additionally, line 24 runs `npm ci` without `--ignore-scripts`, executing arbitrary package lifecycle scripts in `tools/oracle` on CI even though repository documentation prescribes `--ignore-scripts`.
- **Recommendation:** Add an explicit top-level `permissions: contents: read` block to `.github/workflows/ci.yml`, and change `npm ci` to `npm ci --ignore-scripts` (verifying Puppeteer/Chromium installation works explicitly if needed).
- **Effort estimate:** S

### NFR-009 — Bundled Python runtime install lacks dependency hash verification

- **Category:** Security / Supply chain
- **Severity:** Medium
- **Location:** `tools/build-runtime.sh:44-45`, `tools/setup-preview-runtime.sh:12`
- **Description:** Both scripts install `diagrams==0.25.1` via `pip` without `--require-hashes` or a pinned lockfile covering transitive dependencies (`graphviz`, `jinja2`, `markupsafe`, etc.). `tools/setup-preview-runtime.sh` also omits `--only-binary :all:` and isolated mode (`-I`), allowing source-distribution setup hooks to run and picking up user/environment Python config.
- **Recommendation:** Generate a pinned `requirements.lock` with SHA-256 hashes (e.g., via `pip-compile --generate-hashes` or `uv pip compile`), install with `python3 -I -m pip install --require-hashes --only-binary :all: -r requirements.lock`, and verify checksums on build artifacts.
- **Effort estimate:** M

### NFR-010 — Sequential `stderr` then `stdout` pipe drain can deadlock `alp-dac` render worker

- **Category:** Reliability / Deadlock
- **Severity:** Medium
- **Location:** `crates/alp-dac/src/render.rs:184-192`
- **Description:** The drain helper reads `stderr` to EOF and then reads `stdout` in a single thread. Both reads are capped with `.take(MAX_MESSAGE_BYTES)` (16 KiB), so memory is bounded — however, if the child process writes more than the OS pipe buffer (~64 KiB) to `stdout` before closing `stderr`, the child blocks writing `stdout` while the parent blocks reading `stderr`, hanging until the render timeout kills it.
- **Recommendation:** Drain `stdout` and `stderr` concurrently on separate bounded threads (or use non-blocking `poll`), preserving the existing `MAX_MESSAGE_BYTES` cap on each stream.
- **Effort estimate:** S

### NFR-011 — `alp-io` file load TOCTOU and predictable atomic-save temp filename

- **Category:** Security / Data integrity
- **Severity:** Medium
- **Location:** `crates/alp-io/src/lib.rs:90-95`, `crates/alp-io/src/lib.rs:107-115`
- **Description:** `load()` checks `fs::metadata(path)?.len() > MAX_BYTES` and then calls `fs::read(path)?`; if a file grows between the two calls (or is a special file/FIFO), memory use can exceed the 10 MB cap. `save_atomic()` writes to a predictable temp name (`.{name}.alpana-tmp-{pid}`) using `File::create(&tmp)`, which follows symlinks and truncates any pre-existing file at that name.
- **Recommendation:** In `load()`, open the file once and read with `.take(MAX_BYTES + 1)` to enforce the cap without a TOCTOU window. In `save_atomic()`, use a randomized temp file opened with `create_new(true)` (e.g., `tempfile::NamedTempFile::new_in(dir)`) and `O_NOFOLLOW` where supported.
- **Effort estimate:** S

### NFR-012 — `alp_export::tofu::format()` blocks UI thread and leaves detached threads on timeout

- **Category:** Performance / UI responsiveness
- **Severity:** Medium
- **Location:** `crates/alp-app/src/main.rs:1781`, `crates/alp-export/src/tofu.rs:459-470`
- **Description:** `export_tofu()` invokes `alp_export::tofu::format()` synchronously on the UI thread. Because `format()` runs `tofu fmt -` sequentially per file, a stalled or slow binary can freeze the UI for up to 5 × 5 s = 25 s in the worst case. On timeout/error, `format_one()` spawns detached `stdin` writer and `stdout` reader threads without joining them, allowing lingering threads on repeated timeouts.
- **Recommendation:** Run `tofu::format()` on a background worker thread with a non-blocking progress indicator / cancel action. Ensure timed-out child pipes are closed cleanly and join worker threads with bounded lifetime where feasible.
- **Effort estimate:** M

### NFR-013 — `WKWebView` preview relies solely on CSP with no `WKContentRuleList`

- **Category:** Security / Defense in depth
- **Severity:** Medium
- **Location:** `crates/alp-app/src/macos/webview.rs:107-108`
- **Description:** `loadHTMLString_baseURL` uses `https://preview.alpana.invalid/` (needed for ZenUML web storage). ADR-0022 describes `WKContentRuleList` as an optional secondary network block, but it is not implemented in `webview.rs`. Content Security Policy (CSP) is therefore the sole barrier preventing outbound requests from rendered diagram HTML/SVG.
- **Recommendation:** Compile and attach a `WKContentRuleList` that blocks all non-`preview.alpana.invalid` / non-`data:` network loads as defense-in-depth alongside CSP, and add a regression test asserting blocked external loads.
- **Effort estimate:** M

### NFR-014 — Observability gap: minimal `tracing`, silent default logs, no panic hook

- **Category:** Observability / Reliability
- **Severity:** Medium
- **Location:** `crates/alp-app/src/main.rs:4509-4511`; workspace-wide (`tracing::` used at only ~5 sites)
- **Description:** `main()` initializes `tracing_subscriber::fmt().with_env_filter(EnvFilter::from_default_env())` with no default filter level and no file/OSLog sink. When Alpana is launched from Finder on macOS, `RUST_LOG` is unset and stderr is not easily visible to users. No `std::panic::set_hook` crash handler is installed, and several modules fall back to `eprintln!`.
- **Recommendation:** Set a sensible default filter (e.g., `warn` in release builds), write structured rotating logs to `~/Library/Logs/Alpana/` (or macOS unified logging via `os_log`), install a panic hook that logs backtraces/context without sensitive diagram contents, and gradually instrument core I/O, export, and render boundaries with `tracing`.
- **Effort estimate:** M

### NFR-015 — Large monolithic source files hinder maintainability and review

- **Category:** Maintainability
- **Severity:** Medium
- **Location:**
  - `crates/alp-app/src/main.rs` (5,430 lines)
  - `crates/alp-ui/src/editor/composite.rs` (4,039 lines)
  - `crates/alp-sync/src/document.rs` (2,918 lines)
  - `crates/alp-ui/src/inspector.rs` (2,283 lines)
  - `crates/alp-canvas/src/view/mod.rs` (2,207 lines)
  - `crates/alp-ui/src/code_editor.rs` (2,205 lines)
  - `crates/alp-render/src/mermaid_theme.rs` (1,944 lines)
  - `crates/alp-tofu/src/generate.rs` (1,800 lines)
  - `crates/alp-tofu/src/import.rs` (1,793 lines)
  - `crates/alp-tofu/src/form.rs` (1,423 lines)
- **Description:** Several core files exceed 1,400–5,400 lines, coupling UI state, dialogs, file I/O, rendering, and domain logic. This increases merge-conflict frequency, makes security and accessibility reviews harder, and slows onboarding and targeted unit testing.
- **Recommendation:** Incrementally decompose `main.rs`, `composite.rs`, `document.rs`, and `inspector.rs` into cohesive submodules (dialogs, file operations, export orchestration, rendering hooks) once current functional milestones settle.
- **Effort estimate:** L

---

## Low

### NFR-016 — Non-atomic preferences write and silently discarded errors

- **Category:** Reliability / Data integrity
- **Severity:** Low
- **Location:** `crates/alp-app/src/prefs.rs:33-48`
- **Description:** `preferences.json` is written directly with `std::fs::write` (non-atomic; a crash mid-write can corrupt preferences) and all write errors are silently discarded via `let _ = ...`. On load, corrupt JSON silently resets to defaults with no diagnostic log.
- **Recommendation:** Write preferences via `alp_io::save_atomic`, log load/parse/save failures via `tracing::warn!`, and optionally preserve corrupt files as `.bak` for troubleshooting.
- **Effort estimate:** S

### NFR-017 — `deny.toml` allows wildcard crate versions

- **Category:** Security / Supply chain
- **Severity:** Low
- **Location:** `deny.toml:19`
- **Description:** `[bans] wildcards = "allow"` permits wildcard dependency specifications (`*`), reducing reproducibility and supply-chain discipline if a wildcard dependency is ever introduced.
- **Recommendation:** Change `wildcards = "allow"` to `wildcards = "warn"` or `"deny"` (with documented exceptions only if truly needed).
- **Effort estimate:** S

### NFR-018 — Predictable temporary directory names under shared `env::temp_dir()`

- **Category:** Security / Temp file hygiene
- **Severity:** Low
- **Location:** `crates/alp-dac/src/render.rs:110-120`, `crates/alp-export/src/tofu.rs:421`
- **Description:** `Scratch::new()` constructs `alpana-render-{pid}-{counter}` and `tofu.rs` constructs `alpana-fmt-{pid}-{nanos}-{counter}` inside shared `std::env::temp_dir()`. Although `create_dir` avoids following an existing symlink directly, predictable names allow local collision/DoS attacks on multi-user systems.
- **Recommendation:** Use cryptographically randomized directory names via `tempfile::Builder` with explicit `0700` permissions (on Unix) inside `std::env::temp_dir()` or a private app cache directory.
- **Effort estimate:** S

### NFR-019 — Timeout kills process group via `/bin/kill` subprocess

- **Category:** Reliability / Process control
- **Severity:** Low
- **Location:** `crates/alp-dac/src/render.rs:196-211`
- **Description:** On render timeout, a 20 ms polling loop spawns `/bin/kill -KILL -- -{pid}` as an external process rather than issuing `kill(-pid, SIGKILL)` directly. Spawning a subprocess during resource exhaustion or timeout handling is less reliable and adds an unnecessary binary dependency.
- **Recommendation:** Replace the `/bin/kill` invocation with a direct signal call (via `nix::sys::signal::killpg` or `rustix::process::kill_process_group`) and keep `unsafe` outside `alp-dac`.
- **Effort estimate:** S

### NFR-020 — Oracle script launches Puppeteer Chromium with `--no-sandbox`

- **Category:** Security / CI tooling
- **Severity:** Low
- **Location:** `tools/oracle/render.mjs:46`
- **Description:** The dev/CI oracle passes `args: ["--no-sandbox"]` to Puppeteer Chromium. While not part of the shipped macOS desktop binary, running headless Chromium without its sandbox increases blast radius if untrusted/malicious Mermaid inputs are ever fed to the oracle in CI.
- **Recommendation:** Enable Chromium's sandbox where the runner OS supports it, or document the explicit container/CI isolation boundary when `--no-sandbox` is required.
- **Effort estimate:** S

### NFR-021 — Verify bundled Graphviz license and third-party vendor icon notices

- **Category:** Compliance / Licensing
- **Severity:** Low
- **Location:** `tools/build-runtime.sh:82`, `crates/alp-export/src/lib.rs:87`
- **Description:** `tools/build-runtime.sh:82` documents bundled Graphviz as `Eclipse Public License 1.0`. Upstream Graphviz releases should be verified for exact EPL-1.0 vs EPL-2.0 text, and distributed app bundles should include up-to-date third-party notices for bundled `diagrams`, AWS, Azure, and GCP icon artwork.
- **Recommendation:** Confirm the exact license text of Graphviz 16.1.2 and Python transitive packages, and automate generation/inclusion of a `THIRD_PARTY_NOTICES.md` file inside the macOS app bundle during release builds.
- **Effort estimate:** S

### NFR-022 — Silent error discards in OpenTofu format and headless preview export

- **Category:** Error handling / Observability
- **Severity:** Low
- **Location:** `crates/alp-app/src/main.rs:1781`, `crates/alp-app/src/main.rs:4498`, `crates/alp-app/src/shot.rs:75-86`
- **Description:** `export_tofu()` silently keeps unformatted text when `alp_export::tofu::format()` returns `Err` without logging or notifying the user. Headless preview mode discards SVG write errors (`let _ = std::fs::write(out, svg);`), and dev-only `shot.rs` logs `/usr/bin/sips` failures only to `eprintln!`.
- **Recommendation:** Log formatter and preview write failures via `tracing::warn!`, surface a non-fatal status message when `tofu fmt` fails during export, and return a non-zero exit code on headless preview write failure.
- **Effort estimate:** S

---

## Positive Security Controls Observed

- **Workspace-wide `unsafe_code = "deny"`** (`Cargo.toml:13`), strictly isolated to `crates/alp-app/src/macos.rs`, `crates/alp-app/src/macos/webview.rs`, and `crates/alp-app/src/macos/gestures.rs` (ADR-0001).
- **Strong input/resource caps** in parsers: `alp-io` enforces a 10 MB cap and rejects UTF-16/UTF-32/NUL bytes; `alp-io/src/layout_block.rs:47` caps decompressed DEFLATE payloads at 10 MB against decompression bombs; `alp-tofu/src/hcl.rs:11-15` caps HCL inputs at 10 MB, depth 64, and 2,000 resources without evaluating expressions.
- **Path-traversal sanitization** in `crates/alp-export/src/lib.rs:31-42` strips `/`, `\`, `:`, control characters, `..`, and leading dots (covered by unit tests).
- **Supply-chain defaults in `deny.toml:21-23`** deny unknown registries and unknown git sources (`unknown-registry = "deny"`, `unknown-git = "deny"`).
- **Dependabot security updates, secret scanning, and push protection** enabled on GitHub (reported zero open alerts in preliminary check).
- **Test-dominated `unwrap`/`expect`/`panic!` counts** — highest counts in `crates/` are overwhelmingly in integration tests and unit test modules (e.g., `crates/alp-ui/tests/tofu_inspector.rs`, `crates/alp-sync/tests/tofu_acceptance.rs`).

---

## OWASP Top 10 (2021) Coverage Matrix

| OWASP Category | Applicability (Desktop App) | Status / Relevant Findings |
| --- | --- | --- |
| A01: Broken Access Control | Partial (local filesystem / symlink boundaries) | `NFR-005`, `NFR-011`, `NFR-018` |
| A02: Cryptographic Failures | Low (no auth/passwords; SHA-256 checksums only) | No crypto misuse observed |
| A03: Injection | Partial (Mermaid/SVG/HCL/subprocess args) | HCL is never evaluated; `tofu`/`sips`/`kill` args are passed without shell; `NFR-013` adds WebView defense-in-depth |
| A04: Insecure Design | Partial (export rollback, UI responsiveness, deadlock) | `NFR-004`, `NFR-010`, `NFR-012` |
| A05: Security Misconfiguration | Applicable (CI/CD, GitHub rulesets, WebView, Chromium oracle) | `NFR-001`, `NFR-008`, `NFR-013`, `NFR-020` |
| A06: Vulnerable & Outdated Components | Applicable (Cargo, npm, bundled Python/Graphviz) | `NFR-002`, `NFR-006`, `NFR-009`, `NFR-017` |
| A07: Identification & Auth Failures | N/A (offline single-user desktop app) | Not applicable |
| A08: Software & Data Integrity Failures | Applicable (CI pinning, atomic writes, rollback) | `NFR-001`, `NFR-002`, `NFR-004`, `NFR-011`, `NFR-016` |
| A09: Security Logging & Monitoring Failures | Applicable (crash diagnostics, tracing) | `NFR-014`, `NFR-022` |
| A10: SSRF | Low (WebView local HTML, no server backend) | `NFR-013` (add `WKContentRuleList`) |

---

## Coverage and Follow-Up

- **Files inspected in this audit:** CI/policy configs (`.github/workflows/ci.yml`, `.github/workflows/dependency-policy.yml`, `.github/dependabot.yml`, `deny.toml`, `Cargo.toml`, `rust-toolchain.toml`), runtime build scripts (`tools/build-runtime.sh`, `tools/setup-preview-runtime.sh`), oracle (`tools/oracle/package.json`, `tools/oracle/render.mjs`), and security-critical Rust modules (`crates/alp-app/src/macos.rs`, `macos/webview.rs`, `macos/gestures.rs`, `prefs.rs`, `shot.rs`, targeted sections of `main.rs`; `crates/alp-export/src/lib.rs`, `tofu.rs`; `crates/alp-dac/src/render.rs`; `crates/alp-io/src/lib.rs`, `layout_block.rs`; `crates/alp-tofu/src/hcl.rs`).
- **Point-in-time dependency scan notes (from preliminary pass at `b8cd137`):** GitHub reported Dependabot security updates, secret scanning, and push protection enabled with zero open alerts; `cargo deny --locked check advisories` passed for the root workspace and OpenTofu fuzz manifest (`qa/qa_runner` failed per `NFR-006`); `npm audit --package-lock-only --ignore-scripts` for `tools/oracle` returned zero advisories.
- **Not dynamically executed / still to verify:**
  - Full Git history secret scan with an approved scanner (e.g., `gitleaks` or `trufflehog`) — report metadata only, never secret values.
  - Dynamic profiling of the historical 2,000-resource redraw stall (later log entries report a 34× improvement) and Azure redraw behavior on the current revision.
  - Application test suite execution, fuzzing campaign runs, live penetration testing, and VoiceOver/keyboard accessibility testing (`NFR-003`).
  - GitHub code-scanning alerts API (returned 404 / insufficient scope in the preliminary pass) and effective org/team/app access paths beyond direct collaborators.

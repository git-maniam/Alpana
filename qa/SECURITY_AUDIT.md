# Alpana — Security Audit Report

**Audit Date:** 2026-12-12  
**Classification:** Read-Only Static & Dynamic Security Verification  

---

## 1. Executive Security Summary

Alpana follows strong defensive-by-default desktop engineering practices (`unsafe_code = "deny"` workspace lint, no default network access or telemetry, 10 MB file/sidecar size caps, iterative/depth-bounded parsers, allow-listed SVG icon sanitization, and XML entity escaping on SVG export).

However, the audit identified **1 High/Medium library-level path traversal vulnerability (`SEC-06` / `BUG-005`)**, **1 missing file atomicity / overwrite risk in exports (`BUG-006`)**, and **1 policy compliance gap (`BUG-012`)**, alongside several defense-in-depth recommendations.

---

## 2. Threat Surface & Control Verification Matrix

| ID | Threat Vector | Control Audited | Test / Evidence | Verdict |
|---|---|---|---|---|
| **SEC-01** | **Layout Sidecar Decompression Bomb** (`%% @alpana v1`) | `DeflateDecoder::new(bytes).take(MAX_PAYLOAD_BYTES as u64 + 1)` in `crates/alp-io/src/layout_block.rs:282` | `qa_runner::SEC-01`: 12 MB compressed zeros rejected in `4.9 ms` with `LayoutWarning::Decode(LayoutError::TooLarge)` | **PASS** |
| **SEC-02** | **Oversized / Binary / Corrupt File DoS** | `MAX_BYTES = 10 MiB`, `body.contains(&0)`, UTF-8 validation in `crates/alp-io/src/lib.rs:37-86` | `qa_runner::SEC-02` & CLI `CLI-04..06`: `10 MiB + 1 B` rejected (`IoError::TooLarge`), NUL/UTF-16/invalid UTF-8 rejected (`IoError::NotText`) | **PASS** (UX error message gap for UTF-16 noted in UX Audit) |
| **SEC-03** | **Stack Overflow / Infinite Loop via Deep Nesting or Cycles** | `MAX_DEPTH` in parsers (`state/parser.rs:791`, `architecture/scene.rs:169` depth cap 64, `grid_layout.rs:575` `d > els.len()`) | `qa_runner::SEC-03`: 1,500-level nesting across `flowchart`, `state`, `block`, `sequence`, `zenuml`, `architecture` + circular `group a in b / group b in a` exited cleanly with `status 0` in 11–1374 ms | **PASS** |
| **SEC-04** | **SVG Export XSS / Script / Event-Handler Injection** | `esc()` helper (`& < > " '`) in `crates/alp-render/src/svg.rs:8-21` | `qa_runner::SEC-04`: `<script>`, `" onload="`, `' onerror='`, `javascript:` vectors in labels & unknown icon codes escaped inside XML entities (`&lt;`, `&quot;`) | **PASS** |
| **SEC-05** | **Untrusted Mermaid `click` Callbacks / Arbitrary Schemes** | `click` statements parsed passively as keywords/ignored in canvas (`alp-diagrams`, `alp-ui`) | `qa_runner::SEC-05` + `grep`: Zero `OpenUrl` / `open_url` calls triggered from diagram content | **PASS** (Note: static `about.rs` uses `hyperlink_to` only on compile-time `ABOUT.md`) |
| **SEC-06** | **Path Traversal in Icon Pack Export API (`alp-export`)** | `alp_export::mermaid_with_icon_packs(name, ...)` in `crates/alp-export/src/lib.rs:26-50` | `qa_runner::SEC-06`: Calling with `name = "../escape"` outputs `../escape.mmd`, `../escape.icons/aws.json`, `../escape.icons/README.md` | **FAIL (BUG-005)** |
| **SEC-07** | **Bundled SVG Icon Sanitization (1,678 Icons)** | Compile/xtask allow-list sanitizer in `xtask/src/icon_packs/svg.rs` (`script`, `foreignObject`, `image`, `iframe`, `a`, `on*`, `@import`, external `url(...)` stripped) | `qa_runner::FUNC-06`: All 1,678 icons across `aws`/`azure`/`gcp`/`shape` resolve; 0 contain `<script`, `<foreignObject`, `javascript:`, or `@import`; `cargo xtask icon-packs --check` passed | **PASS** |
| **SEC-08** | **`unsafe` Rust & macOS ObjC FFI Audit** | Workspace `[workspace.lints.rust] unsafe_code = "deny"`; `crates/alp-app/src/macos.rs` | `grep -rn "unsafe " crates/`: All 5 `unsafe` blocks are confined to `macos.rs`, each documented with `// SAFETY:`, nil-checking AppKit pointers and checking `respondsToSelector:` | **PASS** |
| **SEC-09** | **Non-Atomic Export Writes & Unprompted Directory Side-Effects** | `crates/alp-app/src/main.rs:528,538,598` vs `alp_io::save_atomic` | Direct `std::fs::write` / `File::create` for PNG/SVG/icon-packs; `export_mermaid_with_packs` silently overwrites existing `<name>.icons/*` files | **FAIL (BUG-006)** |
| **SEC-10** | **Telemetry / Unexpected Network Access** | Inspection of `Cargo.toml` / `alp-app` | No HTTP client crate in app runtime; `cargo-deny` & `cargo-audit` not installed in environment to check CVE database offline | **PARTIAL (Env Gap)** |

---

## 3. Detailed Security Findings

### Finding SEC-F1 (P2 Medium — Confirmed Defect): Unsanitized `name` Parameter Allows Path Traversal in `alp_export::mermaid_with_icon_packs`
- **Location:** `crates/alp-export/src/lib.rs:26-50`
- **Mechanism:** `mermaid_with_icon_packs(name: &str, ...)` formats `"{name}.mmd"` and `"{name}.icons/{prefix}.json"` directly from `name` without validating against path separators (`/`, `\`), parent traversal (`..`), or dot stems (`.`, `..`).
- **Mitigating Factor in Desktop Shell:** `alp-app/src/main.rs:574-578` passes `path.file_stem()`, which strips `/` on POSIX, reducing exploitability from the native macOS Save dialog. However, `file_stem()` on a hidden/dot file (e.g., `..mmd` -> stem `"."`) still produces `"..mmd"` and `"..icons/"`, and any programmatic caller of `alp-export` is exposed to directory escape.
- **Recommendation:** Enforce filename-stem sanitization inside `mermaid_with_icon_packs` (rejecting/stripping `/`, `\`, `..`, NUL, and normalizing `.`/`..` to `"diagram"`).

### Finding SEC-F2 (P3 Low — Hardening Gap): `about.rs` Links & Unscanned Advisories
- `crates/alp-app/src/about.rs:224-228` passes URLs from `ABOUT.md` directly to `ui.hyperlink_to(...)`. While `ABOUT.md` is embedded at compile time (`include_str!`) and currently contains only `https://github.com/git-maniam/Alpana`, enforcing an explicit `http://` / `https://` scheme guard in `about::spans` / `markdown` protects future documentation edits.
- `cargo-audit` and `cargo-deny` were unavailable offline in this environment; a pre-release CVE/license advisory check in CI with network access is required before release signing.

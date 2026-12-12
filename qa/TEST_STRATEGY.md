# Alpana — Test Strategy & QA Methodology

**Audit Date:** 2026-12-12  
**Target Commit:** `ddbc0be` (`main`, post-M5 + Enterprise HLD + UI Overhaul)  
**Audit Mode:** Independent Read-Only Certification Audit (Zero edits to application source, configuration, or assets)

---

## 1. Objectives & Scope

This QA audit evaluates whether **Alpana v0.1.0** (native macOS Mermaid diagramming application written in Rust with `egui`/`eframe` on `glow`) is ready for a general-availability production release.

### In-Scope Areas
1. **Core Engines & Parsers (`alp-core`, `alp-mermaid-common`, `alp-diagrams`, `alp-graphlike`):** All 33 registered diagram types (19 with full parser/serializer/model/scene/layout + 14 detection/metadata kinds), CST round-tripping, diagnostic spans, and recursion/size limits.
2. **Sync, Layout & Rendering (`alp-sync`, `alp-layout`, `alp-render`, `alp-icons`, `alp-canvas`):** Document reconciliation, undo/redo command inversion, layered Brandes-Köpf orthogonal layout, software PNG rasterization, deterministic SVG serialization, and 1,678 bundled vendor/shape icons.
3. **File I/O, Export & Preferences (`alp-io`, `alp-export`, `alp-app/src/prefs.rs`):** Atomic saves, BOM/CRLF preservation, compressed `%% @alpana v1` sidecar codec, SVG/PNG/Mermaid+icon-packs export, and JSON preference persistence.
4. **Desktop Shell & UI/UX (`alp-ui`, `alp-app`):** Gallery ("New Diagram"), multi-tab workspace, threshold band & responsive toolbar, 2-column palette, card-grouped inspector, code editor & autocomplete, Problems dock, status bar, About dialog, macOS menu bar, and ObjC Finder/traffic-light integration (`macos.rs`).
5. **Security, Performance & Negative Testing:** Untrusted input parsing, sidecar decompression bombs, parser recursion/cycle resilience, SVG XSS payload escaping, path traversal in export helpers, large-diagram scale, and software rasterizer memory/cropping bounds.

### Out-of-Scope / Environmental Limitations
- **Cross-Browser Matrix (§8 of Audit Prompt):** Alpana is a native macOS OpenGL desktop application (`eframe`/`winit`), not a web app; browser compatibility (Chrome/Firefox/Safari/Edge) is **N/A** for the runtime app (only Mermaid-exported `.mmd` + `.icons/` interoperability via `mmdc`/Puppeteer applies).
- **Live Native OS File/Quit Sheet Interaction:** Native Cocoa dialogs (`rfd::FileDialog`, `rfd::MessageDialog`) and live macOS Finder/Dock drag-events were audited via static code inspection + CLI process harnesses + `ALPANA_SCREENSHOT` rendering rather than destructive WindowServer click automation.
- **Universal 2 (`arm64` + `x86_64`) Signing & `minos` Bundle Verification:** Not executed (`cargo xtask bundle` was not run so `target/` build artifacts were left non-destructive for QA); audited via `xtask/src/main.rs` and `otool -L target/debug/Alpana`.

---

## 2. Testing Methodology (Multi-Layer Pyramid)

| Layer | Mechanism | Artifact / Command | Purpose |
|---|---|---|---|
| **L1 — Static & Architecture Audit** | Source inspection, lints (`clippy`, `fmt`), dependency & `unsafe` scan | `cargo fmt --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, `grep -rn "unsafe "` | Verify compile hygiene, FFI safety, error handling, security boundaries |
| **L2 — Existing Workspace Suite** | Rust unit, property, UI (`egui_kittest`), conformance, corpus tests | `cargo test --workspace --offline --no-fail-fast` | Baseline verification of 1,671 existing tests across 14 crates |
| **L3 — Headless Sweep Suites** | Multi-kind fuzz, palette, labels, edits, inspector, codetab, PNG export | `cargo test -p alp-ui --test qa_{palette,misc,ui} -- --ignored --nocapture` | High-volume invariant verification (~16,743 checks) |
| **L4 — Custom QA Security & Edge Suite** | Standalone Rust test binary isolated in `qa/qa_runner/` | `cargo run --manifest-path qa/qa_runner/Cargo.toml --release --offline` | Probe decompression bombs, XSS escaping, path traversal, cycles, gallery state, PNG cropping, out-of-range inputs |
| **L5 — Binary CLI & Visual UI Audit** | `ALPANA_SCREENSHOT` + Python CLI negative driver | `python3 qa/scripts/run_cli_and_visual_audit.py` + `qa/evidence/screenshots/*.png` | Verify startup behavior on bad CLI inputs, light/dark parity, contrast, clipping, responsiveness |
| **L6 — Performance & Oracle** | Release benchmarks & pinned `mmdc` Puppeteer conformance | `cargo test -p alp-layout --release --test perf`, `cargo test -p alp-ui --release --test perf`, `cargo bench -p alp-canvas --bench frame -- --test`, `cargo xtask oracle` | Validate layout latency, UI frame budgets, large file parsing, and Mermaid 12.3 compatibility |

---

## 3. Pass / Fail Criteria & Bug Severity Taxonomy

- **P0 — Critical:** Unrecoverable crash, silent user data loss, arbitrary code execution, or severe security vulnerability. Any open P0 forces an automatic **NO-GO** verdict.
- **P1 — High:** Major workflow broken, significant rendering/export corruption or truncation, serious usability blocker, or security hardening gap. Any unmitigated P1 blocks **GO**.
- **P2 — Medium:** Feature partially broken with workaround, confusing state desync, noticeable UX/contrast defect, or non-trivial inconsistency.
- **P3 — Low:** Minor cosmetic, copy, layout clipping, or discoverability issue.
- **P4 — Informational:** Architecture/compliance observation, technical debt note, or future hardening opportunity.

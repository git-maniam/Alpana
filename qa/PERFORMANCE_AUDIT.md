# Alpana — Performance & Reliability Audit

**Audit Date:** 2026-12-12  
**Hardware / OS:** Apple Silicon Mac (`darwin`), Release & Debug builds tested offline

---

## 1. Benchmark & Stress Test Summary

| Metric / Scenario | Measured Result | Target / Budget | Source / Command | Status |
|---|---|---|---|---|
| **Cold App Window Startup + First Screenshot** | `1,130.2 ms` (includes process spawn, GL init, gallery load, 14 settle frames, `sips` PNG save) | < 2,000 ms | `qa/scripts/run_cli_and_visual_audit.py` (`CLI-01`) | **PASS** |
| **UI Cold First Frame (`alp-ui`)** | `28.51 ms` | < 100 ms | `cargo test -p alp-ui --release --offline --test perf` | **PASS** |
| **Gallery Preview Preload (all 33 kinds × 2 themes)** | Passed `< 5 s` budget (`gallery.rs` test) | < 5,000 ms | `alp-app` unit test `every_kind_with_a_parser_has_a_rendered_preview` | **PASS** |
| **500-Node / 700-Edge Layered Layout** | `9 ms` (BK orthogonal) / `13 ms` (standard) | < 500 ms | `cargo test -p alp-layout --release --offline --test perf` | **PASS** |
| **2,000-Node / 2,800-Edge Layered Layout** | `31 ms` (BK orthogonal) / `95 ms` (standard) | < 1,000 ms | `cargo test -p alp-layout --release --offline --test perf` | **PASS** |
| **5,000-Shape Canvas Frame Cost** | `fit-all`, `25%`, `100%`, `200-selected` all pass Criterion benchmark (`--test` verification) | < 16 ms budget | `cargo bench -p alp-canvas --offline --bench frame -- --test` | **PASS** |
| **50k-Char Code Editor Frame Time** | Median `1.51 ms` (no-wrap), `1.60 ms` (wrap); max `2.65 ms` | < 8 ms budget | `cargo test -p alp-ui --release --offline --test perf` | **PASS** |
| **500-Node Flowchart End-to-End Load + SVG Export** | Load+Layout `13.4 ms`, SVG export `3.7 ms` (`215 KB`) | < 2,000 ms | `qa_runner::PERF-01` | **PASS** |
| **100-Icon AWS Architecture HLD Load + SVG Export** | Load+Layout `2.9 ms`, SVG export `2.7 ms` (`39.4 KB`) | < 2,000 ms | `qa_runner::PERF-01` | **PASS** |
| **9.5 MB Near-Limit Mermaid File Parse & Lex** | `analyze` `255.0 ms`, `highlight_all` `43.2 ms` | < 5,000 ms | `qa_runner::PERF-01` | **PASS** |
| **2× Software PNG Rasterization (1200×800 / 4000×2000)** | `36.2 ms` (`2400×1600`) / `38.2 ms` (`8000×4000`) | < 1,000 ms | `qa_runner::PERF-02` | **PASS** |
| **5000×300 Oversized Diagram PNG 2× Export** | Output clamped to `8192×600` at `zoom = 1.0` (`19.6 MB`), **silently cropping 904 pt** | Should fit-scale or warn | `qa_runner::FUNC-03` | **FAIL (BUG-003)** |
| **Architecture Deep Nesting (1,500 levels)** | `1,373.8 ms` in release binary (`depth()` loop runs per group, capped at 64) | No hang / stack overflow | `qa_runner::SEC-03` | **PASS** |

---

## 2. Performance & Reliability Bottlenecks Identified

### PERF-F1 (P1 High — Export Cropping & UI-Thread Buffer Allocation): `render_scene_rgba` Hard Clamp at 8192 px
- **Location:** `crates/alp-canvas/src/paint.rs:401-424`
- **Detail:** `render_scene_rgba` clamps `px_w` and `px_h` to `8192` (`max ~268 MB` RGBA buffer for `8192×8192`), yet leaves `Camera { origin: bounds.origin(), zoom: 1.0 }`. For any diagram wider or taller than `4096 pt` (at 2× export scale), pixels beyond `8192 px` are discarded instead of scaling `zoom` down proportionally to fit within the `8192 px` ceiling. Additionally, exporting runs synchronously on the UI thread, freezing UI repaint during large `rfd` + software PNG encoding.

### PERF-F2 (P3 Low — Frame Polling): Unconditional Continuous Frame Work
- **Location:** `crates/alp-app/src/main.rs:1421-1445`
- **Detail:** `macos::reduce_motion_enabled()` is polled via ObjC `msg_send!` every 1 second while active; `macos::centre_traffic_lights(f64::from(BAND_H))` traverses `NSApplication.windows` on **every UI frame** (good optimization guard: only writes `setFrameOrigin:` when off target). Negligible CPU under idle, but worth keeping watch on multi-window future milestones.

### PERF-F3 (Info): 9.5 MB Syntax Highlight Latency on Single Keystroke
- `highlight_all` completes in `43.2 ms` on 9.5 MB in release mode (`qa_runner::PERF-01`); however, in `debug` mode or on 50k+ line files, full-buffer re-lexing per debounce flush can momentarily dip frame smoothness below 60 Hz (`16 ms`). Incremental/line-windowed lexing would protect giant-diagram typing smoothness.

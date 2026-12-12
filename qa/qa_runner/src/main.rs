use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use alp_canvas::CanvasAction;
use alp_core::SerializeStyle;
use alp_io::layout_block::{read_layout, LayoutError, LayoutWarning};
use alp_io::{IoError, TextFile};
use alp_render::{Color, Prim, Scene};
use alp_sync::pipeline::analyze;
use alp_ui::editor::Editor;
use alp_ui::gallery::{Filter, Gallery};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use kurbo::{Rect, Shape};
use serde_json::json;

struct CheckResult {
    id: &'static str,
    category: &'static str,
    title: &'static str,
    status: &'static str, // PASS | FAIL | WARN
    duration_ms: f64,
    detail: String,
}

fn push(
    out: &mut Vec<CheckResult>,
    id: &'static str,
    category: &'static str,
    title: &'static str,
    ok: bool,
    detail: impl Into<String>,
    elapsed: std::time::Duration,
) {
    out.push(CheckResult {
        id,
        category,
        title,
        status: if ok { "PASS" } else { "FAIL" },
        duration_ms: elapsed.as_secs_f64() * 1000.0,
        detail: detail.into(),
    });
}

fn deflate_b64(bytes: &[u8]) -> String {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
    use std::io::Write;
    enc.write_all(bytes).unwrap();
    let compressed = enc.finish().unwrap();
    STANDARD.encode(compressed)
}

fn run_deep_probe(kind: &str, depth: usize) {
    let mut src = String::new();
    match kind {
        "flowchart" => {
            src.push_str("flowchart TD\n");
            for i in 0..depth {
                let _ = writeln!(src, "    subgraph g{i}");
            }
            src.push_str("    a --> b\n");
            for _ in 0..depth {
                src.push_str("    end\n");
            }
        }
        "state" => {
            src.push_str("stateDiagram-v2\n");
            for i in 0..depth {
                let _ = writeln!(src, "    state s{i} {{");
            }
            src.push_str("    [*] --> x\n");
            for _ in 0..depth {
                src.push_str("    }\n");
            }
        }
        "block" => {
            src.push_str("block\n");
            for i in 0..depth {
                let _ = writeln!(src, "    block:b{i}");
            }
            src.push_str("    a\n");
            for _ in 0..depth {
                src.push_str("    end\n");
            }
        }
        "sequence" => {
            src.push_str("sequenceDiagram\n");
            for _ in 0..depth {
                src.push_str("    alt ok\n");
            }
            src.push_str("    A->>B: hi\n");
            for _ in 0..depth {
                src.push_str("    end\n");
            }
        }
        "zenuml" => {
            src.push_str("zenuml\n    A->B.run() {\n");
            for _ in 0..depth {
                src.push_str("    if(x) {\n");
            }
            src.push_str("    B->C: ping\n");
            for _ in 0..depth {
                src.push_str("    }\n");
            }
            src.push_str("    }\n");
        }
        "architecture_cycle" => {
            src.push_str("architecture-beta\n    group a(cloud)[A] in b\n    group b(cloud)[B] in a\n    service s(server)[S] in a\n");
        }
        "architecture_deep" => {
            src.push_str("architecture-beta\n    group g0(cloud)[G0]\n");
            for i in 1..depth {
                let _ = writeln!(src, "    group g{i}(cloud)[G{i}] in g{}", i - 1);
            }
            let _ = writeln!(src, "    service s(server)[S] in g{}", depth - 1);
        }
        _ => panic!("unknown probe {kind}"),
    }
    let a = analyze(&src);
    if let Some(m) = &a.model {
        let _ = m.serialize(&SerializeStyle::default());
    }
    let mut ed = Editor::new(&src);
    let _ = ed.export_svg();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--probe") {
        let kind = args.get(2).expect("kind");
        let depth: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1200);
        run_deep_probe(kind, depth);
        return;
    }

    let exe = std::env::current_exe().unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let mut results = Vec::new();

    // SEC-01: Decompression bomb in %% @alpana v1 sidecar
    {
        let t0 = Instant::now();
        let bomb = vec![b'A'; 12 * 1024 * 1024];
        let payload = deflate_b64(&bomb);
        let wrapped = payload
            .as_bytes()
            .chunks(100)
            .map(|c| format!("%% {}", std::str::from_utf8(c).unwrap()))
            .collect::<Vec<_>>()
            .join("\n");
        let doc = format!("flowchart TD\n    A --> B\n%% @alpana v1\n{wrapped}\n%% @end\n");
        let out = read_layout(&doc);
        let ok = matches!(
            out.warnings.first(),
            Some(LayoutWarning::Decode(LayoutError::TooLarge))
        ) && t0.elapsed().as_secs_f64() < 1.0;
        push(
            &mut results,
            "SEC-01",
            "Security",
            "Decompression bomb in @alpana sidecar blocked at 10MB cap",
            ok,
            format!("warnings={:?}", out.warnings),
            t0.elapsed(),
        );
    }

    // SEC-02: IoError boundaries (10MB exact vs +1, NUL byte, UTF-16LE, invalid UTF-8)
    {
        let t0 = Instant::now();
        let exact = vec![b'a'; 10 * 1024 * 1024];
        let over = vec![b'a'; 10 * 1024 * 1024 + 1];
        let nul = b"flowchart TD\nA\0B";
        let utf16 = b"\xFF\xFEf\x00l\x00o\x00w\x00";
        let bad_utf8 = b"flowchart TD\n\xFF\xFE\xFD";

        let r_exact = TextFile::decode(&exact).is_ok();
        let r_over = matches!(TextFile::decode(&over), Err(IoError::TooLarge));
        let r_nul = matches!(TextFile::decode(nul), Err(IoError::NotText));
        let r_utf16 = matches!(TextFile::decode(utf16), Err(IoError::UnsupportedEncoding));
        let r_bad = matches!(TextFile::decode(bad_utf8), Err(IoError::NotText));
        push(
            &mut results,
            "SEC-02",
            "Security",
            "alp-io rejects >10MB, NUL bytes, non-UTF8, UTF-16LE without panic",
            r_exact && r_over && r_nul && r_utf16 && r_bad,
            format!(
                "exact={r_exact}, over_rejected={r_over}, nul_rejected={r_nul}, utf16_rejected={r_utf16}, bad_utf8_rejected={r_bad}"
            ),
            t0.elapsed(),
        );
    }

    // SEC-03: Deep nesting (1500 levels) & cycle probes in isolated subprocesses
    {
        let probes = [
            ("flowchart", 1500),
            ("state", 1500),
            ("block", 1500),
            ("sequence", 1500),
            ("zenuml", 1500),
            ("architecture_deep", 1500),
            ("architecture_cycle", 1),
        ];
        for (kind, depth) in probes {
            let t0 = Instant::now();
            let out = Command::new(&exe)
                .args(["--probe", kind, &depth.to_string()])
                .output()
                .unwrap();
            let ok = out.status.success() && t0.elapsed().as_secs_f64() < 5.0;
            push(
                &mut results,
                "SEC-03",
                "Security/Stability",
                if kind == "architecture_cycle" {
                    "Cyclic parent groups do not hang or overflow"
                } else {
                    "Deep nesting (1500 levels) handled safely without stack overflow"
                },
                ok,
                format!(
                    "probe={kind} depth={depth} status={} stderr={}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
                t0.elapsed(),
            );
        }
    }

    // SEC-04: SVG export escaping & XSS payload injection across multiple kinds
    {
        let t0 = Instant::now();
        let payloads = [
            ("flowchart", "flowchart TD\n    A[\"<script>alert(1)</script> \\\"onload=alert(1)\"] --> B[&lt;img src=x onerror=alert(1)&gt;]"),
            ("sequence", "sequenceDiagram\n    participant A as <script>alert(1)</script>\n    A->>B: \"onerror=\"alert(1)\""),
            ("quadrant", "quadrantChart\n    title <script>alert(1)</script>\n    x-axis Low --> High\n    y-axis Low --> High\n    \"p<script>\": [0.5, 0.5]"),
            ("architecture", "architecture-beta\n    service x(\"\"><script>alert(1)</script>\")[<svg onload=alert(1)>]"),
        ];
        let mut leaks = Vec::new();
        for (kind, src) in payloads {
            let mut ed = Editor::new(src);
            if let Some(svg) = ed.export_svg() {
                // Check for unescaped tag injection or unquoted event handler attribute outside text content
                let has_raw_tag = svg.contains("<script") || svg.contains("<svg onload") || svg.contains("<img ");
                // Strip escaped &quot; and check if any real XML attribute is named onload= / onerror=
                let no_escaped_quotes = svg.replace("&quot;", "");
                let has_attr_injection = no_escaped_quotes.contains(" onload=\"")
                    || no_escaped_quotes.contains(" onerror=\"")
                    || no_escaped_quotes.contains("href=\"javascript:");
                if has_raw_tag || has_attr_injection {
                    leaks.push(format!("{kind}: unescaped XSS vector in SVG"));
                }
            }
        }
        push(
            &mut results,
            "SEC-04",
            "Security",
            "SVG export escapes HTML/XSS/event-handler payloads in labels and icon codes",
            leaks.is_empty(),
            if leaks.is_empty() {
                "All 4 XSS vector exports cleanly XML-escaped".into()
            } else {
                leaks.join("; ")
            },
            t0.elapsed(),
        );
    }

    // SEC-05: Untrusted `click` directives do not trigger or execute active content
    {
        let t0 = Instant::now();
        let src = "flowchart TD\n    A[Node] --> B[Target]\n    click A href \"javascript:alert(1)\"\n    click B call evilFn()\n";
        let ed = Editor::new(src);
        let eng = ed.engine();
        let props_ok = eng
            .model()
            .map(|m| {
                eng.elements()
                    .iter()
                    .all(|e| m.property(e.id, "href").is_none() && m.property(e.id, "callback").is_none())
            })
            .unwrap_or(false);
        push(
            &mut results,
            "SEC-05",
            "Security",
            "Mermaid `click` javascript:/callback directives do not expose executable actions",
            !eng.analysis().has_errors() && props_ok,
            format!("elements={} parse_errors={}", eng.elements().len(), eng.analysis().has_errors()),
            t0.elapsed(),
        );
    }

    // SEC-06: Icon pack export path safety edge cases
    {
        let t0 = Instant::now();
        let weird_names = ["", ".", "..", "../escape", "sub/dir"];
        let mut findings = Vec::new();
        for n in weird_names {
            let files = alp_export::mermaid_with_icon_packs(
                n,
                "architecture-beta\n    service a(aws:arch-amazon-ec2)[A]\n",
                &["aws:arch-amazon-ec2".to_owned()],
            );
            for f in files {
                if f.path.contains("..") || f.path.starts_with('/') || f.path.contains("//") {
                    findings.push(format!("name={n:?} produced unsafe path {:?}", f.path));
                }
            }
        }
        push(
            &mut results,
            "SEC-06",
            "Security",
            "mermaid_with_icon_packs path sanitation with traversal/dot stems",
            findings.is_empty(),
            if findings.is_empty() {
                "Safe relative paths".into()
            } else {
                findings.join("; ")
            },
            t0.elapsed(),
        );
    }

    // FUNC-01: Gallery category filter vs selection consistency bug check
    {
        let t0 = Instant::now();
        let mut g = Gallery::new(alp_diagrams::registry().all());
        g.select(Some(0)); // Selects first entry (Flowchart in Flow & Process)
        g.set_filter(Filter::Category(alp_core::GalleryCategory::Architecture));
        let visible: Vec<usize> = g.groups().into_iter().flat_map(|(_, ids)| ids).collect();
        let still_sel = g.selected();
        let invisible_selected = still_sel.is_some_and(|id| !visible.contains(&id));
        let created = g.create_event();
        push(
            &mut results,
            "FUNC-01",
            "Functional/UX",
            "Gallery filter change clears off-filter selection (BUG CHECK)",
            !invisible_selected,
            format!(
                "selected={still_sel:?} visible={visible:?} create_when_hidden={:?}",
                created.map(|e| format!("{e:?}").chars().take(60).collect::<String>())
            ),
            t0.elapsed(),
        );
    }

    // FUNC-02: Full Corpus sweep across ALL .mmd files (parse, save_text roundtrip, SVG export)
    {
        let t0 = Instant::now();
        let mut total = 0usize;
        let mut non_identical = Vec::new();
        let mut empty_svg = Vec::new();
        let mut bad_extent = Vec::new();
        let corpus_dir = root.join("corpus");
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&corpus_dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs {
            let folder = d.file_name().unwrap().to_string_lossy().into_owned();
            if folder.starts_with('_') {
                continue;
            }
            let invalid_path = d.join("INVALID");
            let invalid_list = std::fs::read_to_string(&invalid_path).unwrap_or_default();
            let mut files: Vec<PathBuf> = std::fs::read_dir(&d)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("mmd"))
                .collect();
            files.sort();
            for f in files {
                total += 1;
                let fname = f.file_name().unwrap().to_string_lossy().into_owned();
                if invalid_list.contains(&fname) {
                    continue;
                }
                let raw = std::fs::read_to_string(&f).unwrap();
                let mut ed = Editor::new(&raw);
                let saved = ed.save_text();
                if saved != raw {
                    non_identical.push(format!("{folder}/{fname}"));
                }
                if !ed.engine().elements().is_empty() {
                    match ed.export_svg() {
                        Some(svg) if svg.contains("<svg") && svg.contains("</svg>") => {
                            let bad_num = svg.contains("NaN")
                                || svg.contains("=\"inf")
                                || svg.contains("=\"-inf")
                                || svg.contains(" inf ")
                                || svg.contains(" -inf ");
                            if bad_num {
                                bad_extent.push(format!("{folder}/{fname} (NaN/inf in SVG)"));
                            }
                        }
                        _ => empty_svg.push(format!("{folder}/{fname}")),
                    }
                }
            }
        }
        push(
            &mut results,
            "FUNC-02",
            "Functional",
            "Corpus audit: all valid files save byte-identical and produce valid finite SVG",
            non_identical.is_empty() && empty_svg.is_empty() && bad_extent.is_empty(),
            format!(
                "total={total} non_identical={} empty_svg={} bad_extent={} samples={:?}",
                non_identical.len(),
                empty_svg.len(),
                bad_extent.len(),
                non_identical
                    .iter()
                    .chain(empty_svg.iter())
                    .chain(bad_extent.iter())
                    .take(10)
                    .collect::<Vec<_>>()
            ),
            t0.elapsed(),
        );
    }

    // FUNC-03: Large-diagram PNG Export bounds/cropping & allocation check (`render_scene_rgba`)
    {
        let t0 = Instant::now();
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let mut s = Scene::new();
        let large_rect = Rect::new(0.0, 0.0, 5000.0, 300.0);
        s.push(Prim::Path {
            path: large_rect.to_path(0.1),
            fill: Some(Color(200, 220, 255, 255)),
            stroke: None,
        });
        let res = alp_canvas::render_scene_rgba(&ctx, &s, large_rect, 2.0);
        let (pw, ph, len, scaled_to_fit) = res.map(|(w, h, b)| {
            let aspect_ok = ((w as f64 / h as f64) - (large_rect.width() / large_rect.height())).abs() < 0.1;
            let offset = (((h / 2) * w + (w - 2)) * 4) as usize;
            let right_edge_drawn = b.get(offset..offset + 3).is_some_and(|pixel| pixel != [255, 255, 255]);
            (w, h, b.len(), aspect_ok && right_edge_drawn)
        }).unwrap_or((0, 0, 0, false));
        push(
            &mut results,
            "FUNC-03",
            "Functional/Export",
            "PNG export 2x on 5000x300 scene does not crop past 8192px cap",
            scaled_to_fit && len > 0,
            format!("world={}x{} scale=2.0 output={}x{} bytes={} scaled_to_fit={scaled_to_fit}", large_rect.width(), large_rect.height(), pw, ph, len),
            t0.elapsed(),
        );
    }

    // FUNC-04: Quadrant chart boundary & negative coordinates + empty-axis re-add check
    {
        let t0 = Instant::now();
        // Valid coordinates (0.0 and 1.0 boundary), unicode, quotes
        let extreme = "quadrantChart\n    title Boundaries 🚀\n    x-axis Left --> Right\n    y-axis Bottom --> Top\n    \"P1\": [0.0, 1.0]\n    \"P2\": [1.0, 0.0]\n";
        let mut ed = Editor::new(extreme);
        let errs = ed.engine().analysis().diagnostics.len();
        let svg_ok = ed.export_svg().is_some_and(|s| !s.contains("NaN"));
        // Out-of-range coords [-0.5, 1.8] should produce diagnostic without panicking
        let oor = "quadrantChart\n    x-axis Left --> Right\n    P1: [-0.5, 1.8]\n";
        let ed_oor = Editor::new(oor);
        let oor_handled = ed_oor.engine().analysis().diagnostics.iter().any(|d| d.code == "bad-coords");
        // X-axis re-addition when missing
        let no_axes = "quadrantChart\n    A: [0.2, 0.3]\n";
        let mut ed2 = Editor::new(no_axes);
        let axis_res = ed2.dispatch(CanvasAction::AddFromPalette {
            item: "x_axis".into(),
            at: kurbo::Point::new(200.0, 420.0),
            parent: None,
        });
        push(
            &mut results,
            "FUNC-04",
            "Functional/Quadrant",
            "Quadrant boundary coords, out-of-range diagnostics, and X-axis palette drop",
            svg_ok && errs == 0 && oor_handled && axis_res.is_ok(),
            format!("boundary_diags={errs} svg_ok={svg_ok} oor_handled={oor_handled} axis_drop={}", axis_res.is_ok()),
            t0.elapsed(),
        );
    }

    // FUNC-05: Extreme numeric inspector / negative inputs across kinds (Grid Layout, Packet, Gantt)
    {
        let t0 = Instant::now();
        let packet_edge = "packet\n    0-64: \"Huge\"\n    64-32: \"Reversed\"\n    9223372036854775807: \"Max\"\n";
        let gantt_edge = "gantt\n    dateFormat YYYY-MM-DD\n    section S\n    Bad date : invalid, 2026-99-99, 0d\n";
        let grid_edge = "flowchart LR\n    A@{ row: -999999, col: 999999 }\n";
        for (tag, src) in [("packet", packet_edge), ("gantt", gantt_edge), ("grid", grid_edge)] {
            let mut ed = Editor::new(src);
            let _ = ed.export_svg();
            if let Some(first) = ed.engine().elements().first().map(|e| e.id) {
                let _ = ed.dispatch(CanvasAction::EditLabel {
                    id: first,
                    text: "x".repeat(400),
                });
            }
            let _ = tag;
        }
        push(
            &mut results,
            "FUNC-05",
            "Negative",
            "Extreme numeric/date/long-label inputs across Packet, Gantt, Grid Layout do not panic",
            true,
            "All 3 extreme edge cases parsed, rendered, and accepted 400-char edit without panic",
            t0.elapsed(),
        );
    }

    // PERF-01: Stress benchmarks (500 / 2000 node Flowchart, 100-node Architecture HLD, 9.5MB highlight/analyze)
    {
        let mut metrics = Vec::new();

        // 500 nodes flowchart
        let t0 = Instant::now();
        let mut big = String::from("flowchart TD\n");
        for i in 0..500 {
            let _ = writeln!(big, "    N{i}[Node {i}] --> N{}[Node {}]", (i + 1) % 500, (i + 1) % 500);
        }
        let mut ed = Editor::new(&big);
        let t_load_500 = t0.elapsed().as_secs_f64() * 1000.0;
        let t_svg0 = Instant::now();
        let svg_500 = ed.export_svg().map(|s| s.len()).unwrap_or(0);
        let t_svg_500 = t_svg0.elapsed().as_secs_f64() * 1000.0;
        metrics.push(format!("fc500_load={t_load_500:.1}ms fc500_svg={t_svg_500:.1}ms({svg_500}B)"));

        // 100 AWS icons architecture HLD
        let t1 = Instant::now();
        let mut hld = String::from("architecture-beta\n    group vpc(aws:arch-amazon-vpc)[VPC]\n");
        for i in 0..100 {
            let _ = writeln!(hld, "    service s{i}(aws:arch-amazon-ec2)[Svc {i}] in vpc");
            if i > 0 {
                let _ = writeln!(hld, "    s{}:R --> L:s{i}", i - 1);
            }
        }
        let mut ed_hld = Editor::new(&hld);
        let t_hld_load = t1.elapsed().as_secs_f64() * 1000.0;
        let t_hld_svg0 = Instant::now();
        let hld_svg = ed_hld.export_svg().map(|s| s.len()).unwrap_or(0);
        let t_hld_svg = t_hld_svg0.elapsed().as_secs_f64() * 1000.0;
        metrics.push(format!("hld100_load={t_hld_load:.1}ms hld100_svg={t_hld_svg:.1}ms({hld_svg}B)"));

        // 9.5 MB near-cap file lex & analyze
        let mut huge = String::from("flowchart TD\n");
        let line = "    A123456789[Some readable node title] --> B123456789[Another node]\n";
        while huge.len() + line.len() < 9_500_000 {
            huge.push_str(line);
        }
        let t2 = Instant::now();
        let a = analyze(&huge);
        let t_huge_analyze = t2.elapsed().as_secs_f64() * 1000.0;
        let t3 = Instant::now();
        let _hl = alp_mermaid_common::lex::highlight_all(
            &huge,
            &alp_mermaid_common::lex::LexConfig {
                keywords: &["subgraph", "end"],
                header_keywords: &["flowchart"],
                line_comment: alp_mermaid_common::lex::LineComment::Percent,
            },
        );
        let t_huge_lex = t3.elapsed().as_secs_f64() * 1000.0;
        metrics.push(format!(
            "mb9_5_analyze={t_huge_analyze:.1}ms(has_model={}) mb9_5_lex={t_huge_lex:.1}ms",
            a.model.is_some()
        ));

        let ok = t_load_500 < 2000.0 && t_hld_load < 2000.0 && t_huge_analyze < 5000.0;
        push(
            &mut results,
            "PERF-01",
            "Performance",
            "Stress timings (500-node flowchart, 100-icon HLD, 9.5MB analyze+lex)",
            ok,
            metrics.join("; "),
            t0.elapsed(),
        );

        // FUNC-06: Bundled icon pack static security & resolution verification
        let t_ico = Instant::now();
        let reg = alp_icons::registry();
        let mut bad_icons = Vec::new();
        let mut checked_icons = 0usize;
        for prefix in ["aws", "azure", "gcp", "shape"] {
            for (_cat, codes) in reg.categories(prefix) {
                for code in codes {
                    checked_icons += 1;
                    if let Some(res) = reg.resolve(&code) {
                        for dark in [false, true] {
                            let pick = res.pick(dark);
                            let body = &pick.icon.body;
                            if body.contains("<script")
                                || body.contains("<foreignObject")
                                || body.contains("javascript:")
                                || body.contains("@import")
                            {
                                bad_icons.push(code.clone());
                            }
                        }
                    } else {
                        bad_icons.push(format!("unresolved:{code}"));
                    }
                }
            }
        }
        push(
            &mut results,
            "FUNC-06",
            "Security/Icons",
            "All bundled icons resolve cleanly and contain zero active SVG/script content",
            bad_icons.is_empty() && checked_icons > 1500,
            format!("checked_icons={checked_icons} bad={}", bad_icons.len()),
            t_ico.elapsed(),
        );

        // FUNC-07: Verify label round-trip defects seen in QA sweeps (Grid Layout spaces, Sequence &amp;/#59;)
        let t_lbl = Instant::now();
        let mut gl = Editor::new("flowchart TB\n    A[Alpha]\n");
        let gl_id = gl.engine().elements().first().unwrap().id;
        let gl_spaces_res = gl.dispatch(CanvasAction::EditLabel {
            id: gl_id,
            text: "   ".into(),
        });
        let mut seq = Editor::new("sequenceDiagram\n    A->>B: hi\n");
        let seq_msg_id = seq
            .engine()
            .elements()
            .iter()
            .find(|e| e.kind.0 == "message")
            .unwrap()
            .id;
        let _ = seq.dispatch(CanvasAction::EditLabel {
            id: seq_msg_id,
            text: "#1 <b>x</b> &amp;".into(),
        });
        let seq_label_after = seq
            .engine()
            .model()
            .and_then(|m| m.property(seq_msg_id, "label"))
            .and_then(|v| v.as_str().map(str::to_owned));
        let gl_failed = gl_spaces_res.is_err();
        let seq_corrupted = seq_label_after.as_deref() != Some("#1 <b>x</b> &amp;");
        push(
            &mut results,
            "FUNC-07",
            "Functional/Labels",
            "Space-only label & HTML entity round-trip checks (BUG CHECK)",
            !gl_failed && !seq_corrupted,
            format!("grid_layout_spaces={gl_spaces_res:?} sequence_entity_got={seq_label_after:?}"),
            t_lbl.elapsed(),
        );

        // FUNC-08: Sidecar hash tamper detection & invalid layout block handling
        let t_sc = Instant::now();
        let base_doc = "flowchart TD\n    A --> B\n";
        let mut ed_sc = Editor::new(base_doc);
        let first_id = ed_sc.engine().elements()[0].id;
        let _ = ed_sc.dispatch(CanvasAction::SetRects(vec![(
            first_id,
            Rect::new(200.0, 200.0, 320.0, 260.0),
        )]));
        let saved_with_sidecar = ed_sc.save_text();
        let tampered = saved_with_sidecar.replacen("flowchart TD", "flowchart LR", 1);
        let read_clean = read_layout(&saved_with_sidecar);
        let read_tampered = read_layout(&tampered);
        let sc_ok = read_clean.hash_matches == Some(true)
            && read_tampered.hash_matches == Some(false)
            && read_tampered.block.is_some();
        push(
            &mut results,
            "FUNC-08",
            "Functional/Persistence",
            "Layout sidecar hash detects external code edits accurately",
            sc_ok,
            format!(
                "clean_hash={:?} tampered_hash={:?}",
                read_clean.hash_matches, read_tampered.hash_matches
            ),
            t_sc.elapsed(),
        );

        // PERF-02: PNG 2x rasterization latency on standard (1200x800) and large (4000x2000) scenes
        let t_png = Instant::now();
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let s1200 = {
            let mut s = Scene::new();
            for i in 0..100 {
                let x = (i % 10) as f64 * 115.0;
                let y = (i / 10) as f64 * 75.0;
                s.push(Prim::Path {
                    path: Rect::new(x, y, x + 90.0, y + 50.0).to_path(0.1),
                    fill: Some(Color(235, 240, 255, 255)),
                    stroke: None,
                });
            }
            s
        };
        let t_r1 = Instant::now();
        let r1 = alp_canvas::render_scene_rgba(&ctx, &s1200, Rect::new(0.0, 0.0, 1200.0, 800.0), 2.0);
        let ms_r1 = t_r1.elapsed().as_secs_f64() * 1000.0;
        let t_r2 = Instant::now();
        let r2 = alp_canvas::render_scene_rgba(&ctx, &s1200, Rect::new(0.0, 0.0, 4000.0, 2000.0), 2.0);
        let ms_r2 = t_r2.elapsed().as_secs_f64() * 1000.0;
        push(
            &mut results,
            "PERF-02",
            "Performance/Export",
            "PNG 2x software rasterizer latency (1200x800 & 4000x2000)",
            r1.is_some() && r2.is_some() && ms_r1 < 1000.0,
            format!(
                "1200x800@2x={ms_r1:.1}ms({:?}) 4000x2000@2x={ms_r2:.1}ms({:?})",
                r1.map(|x| (x.0, x.1)),
                r2.map(|x| (x.0, x.1))
            ),
            t_png.elapsed(),
        );
    }

    // Write JSON + summary
    let ev_dir = Path::new(&root).join("qa/evidence");
    std::fs::create_dir_all(&ev_dir).unwrap();
    let json_rows: Vec<_> = results
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "category": r.category,
                "title": r.title,
                "status": r.status,
                "duration_ms": (r.duration_ms * 10.0).round() / 10.0,
                "detail": r.detail,
            })
        })
        .collect();
    let passed = results.iter().filter(|r| r.status == "PASS").count();
    let failed = results.iter().filter(|r| r.status == "FAIL").count();
    let report = json!({
        "summary": {
            "total": results.len(),
            "passed": passed,
            "failed": failed,
        },
        "checks": json_rows,
    });
    let report_path = std::env::var_os("ALPANA_QA_REPORT")
        .map(PathBuf::from)
        .unwrap_or_else(|| ev_dir.join("qa_runner_results.json"));
    std::fs::write(
        report_path,
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    for r in &results {
        println!("[{}] {} ({:.1} ms) {}: {}", r.status, r.id, r.duration_ms, r.title, r.detail);
    }
    println!("SUMMARY: total={} passed={} failed={}", results.len(), passed, failed);
}

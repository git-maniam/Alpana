//! QA sweeps D (inspector), E (camera), F (gallery), I (files), J (export), N (random ops).
#[path = "support/qa.rs"]
mod qa;

use alp_canvas::camera::{Camera, MAX_ZOOM, MIN_ZOOM};
use alp_canvas::CanvasAction;
use alp_core::{FieldType, PropValue};
use alp_ui::editor::Editor;
use alp_ui::gallery::{starter_text, Entry};
use alp_ui::inspector::InspectorEdit;
use kurbo::{Point, Rect, Vec2};
use qa::{kinds, Report};

#[test]
#[ignore = "qa"]
fn camera() {
    let mut r = Report::new("camera");
    let mut c = Camera::default();
    for f in [
        0.0,
        -1.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1e300,
        1e-300,
    ] {
        let mut c2 = c;
        c2.zoom_about((10.0, 10.0), f);
        r.check(
            c2.zoom.is_finite()
                && c2.zoom >= MIN_ZOOM
                && c2.zoom <= MAX_ZOOM
                && c2.origin.x.is_finite()
                && c2.origin.y.is_finite(),
            || {
                format!(
                    "zoom_about factor {f} -> zoom {} origin {:?}",
                    c2.zoom, c2.origin
                )
            },
        );
    }
    for s in [(f32::NAN, 0.0), (f32::INFINITY, 1.0)] {
        let mut c2 = c;
        c2.zoom_about(s, 2.0);
        r.check(c2.origin.x.is_finite() && c2.origin.y.is_finite(), || {
            format!(
                "zoom_about screen point {s:?} poisons origin: {:?}",
                c2.origin
            )
        });
    }
    // zoom in/out stepping reaches limits and returns
    for _ in 0..40 {
        c.step_zoom((0.0, 0.0), true);
    }
    r.check(c.zoom == MAX_ZOOM, || format!("step up ends at {}", c.zoom));
    for _ in 0..40 {
        c.step_zoom((0.0, 0.0), false);
    }
    r.check(c.zoom == MIN_ZOOM, || {
        format!("step down ends at {} (MIN {MIN_ZOOM})", c.zoom)
    });
    // zoom about a point keeps the world point fixed
    let mut c = Camera::default();
    let w0 = c.screen_to_world(300.0, 200.0);
    c.zoom_about((300.0, 200.0), 3.0);
    let w1 = c.screen_to_world(300.0, 200.0);
    r.check(
        (w0.x - w1.x).abs() < 1e-6 && (w0.y - w1.y).abs() < 1e-6,
        || "zoom_about does not keep the anchor fixed".into(),
    );
    // 100% from a non-step zoom, step up then down from 0.5 returns?
    let mut c = Camera::default();
    c.set_zoom_about((0.0, 0.0), 0.5);
    c.step_zoom((0.0, 0.0), true);
    r.check(c.zoom > 0.5, || {
        format!("step up from 0.5 gives {}", c.zoom)
    });
    // fit degenerate/NaN
    for w in [
        Rect::ZERO,
        Rect::new(0.0, 0.0, 0.0, 100.0),
        Rect::new(f64::NAN, 0.0, 1.0, 1.0),
        Rect::new(0.0, 0.0, 1e12, 1e12),
        Rect::new(0.0, 0.0, 1e-9, 1e-9),
    ] {
        for vp in [(0.0f32, 0.0f32), (800.0, 600.0), (1.0, 1.0)] {
            let mut c = Camera::default();
            c.fit(w, vp, 40.0);
            r.check(
                c.zoom.is_finite()
                    && c.zoom >= MIN_ZOOM
                    && c.zoom <= MAX_ZOOM
                    && c.origin.x.is_finite()
                    && c.origin.y.is_finite(),
                || {
                    format!(
                        "fit({w:?}, {vp:?}) -> zoom {} origin {:?}",
                        c.zoom, c.origin
                    )
                },
            );
        }
    }
    // pan far away keeps precision
    let mut c = Camera::default();
    c.pan_by_screen(1e9, 1e9);
    c.zoom_about((100.0, 100.0), 64.0);
    r.check(c.origin.x.is_finite(), || "pan far then zoom".into());
    r.write();
}

#[test]
#[ignore = "qa"]
fn inspector_fields() {
    let mut r = Report::new("inspector");
    for kind in kinds() {
        let id = kind.id().0;
        let text = starter_text(kind, 0);
        let ed0 = Editor::new(&text);
        if ed0.engine().has_errors() || ed0.engine().kind().is_none() {
            continue;
        }
        let schema = kind.inspector_schema();
        for sec in &schema.sections {
            for f in &sec.fields {
                // choose targets
                let targets: Vec<_> = ed0
                    .engine()
                    .elements()
                    .iter()
                    .filter(|e| sec.applies_to.is_empty() || sec.applies_to.contains(&e.kind))
                    .take(1)
                    .map(|e| e.id)
                    .collect();
                let mut values: Vec<PropValue> = vec![PropValue::None];
                match &f.ty {
                    FieldType::Text | FieldType::MultilineText | FieldType::Identifier => {
                        for s in [
                            "",
                            "  ",
                            "a\"b",
                            "x]y",
                            "%% c",
                            "end",
                            "世界😀",
                            "a\nb",
                            "{{",
                            &"z".repeat(300),
                        ] {
                            values.push(PropValue::Str(s.into()));
                        }
                    }
                    FieldType::Int { min, max } => {
                        for v in [
                            *min,
                            *max,
                            min.saturating_sub(1),
                            max.saturating_add(1),
                            0,
                            i64::MIN,
                            i64::MAX,
                        ] {
                            values.push(PropValue::Int(v));
                        }
                    }
                    FieldType::Lines { .. } => {
                        for v in ["", "a", "a\nb", "+x : int\n\n-y", "\n\n"] {
                            values.push(PropValue::Str(v.into()));
                        }
                    }
                    FieldType::Date => {
                        for v in [
                            "",
                            "2030-06-15",
                            "2030-02-30",
                            "0000-01-01",
                            "9999-12-31",
                            "x",
                            "2030-6-1",
                        ] {
                            values.push(PropValue::Str(v.into()));
                        }
                    }
                    FieldType::Bool => {
                        values.push(PropValue::Bool(true));
                        values.push(PropValue::Bool(false));
                    }
                    FieldType::Enum(opts) => {
                        for (v, _) in opts {
                            values.push(PropValue::Str(v.clone()));
                        }
                        values.push(PropValue::Str("bogus-value".into()));
                    }
                    FieldType::Color => {
                        for s in ["#ff0000", "red", "#xyz", "", "#12", "rgb(1,2,3)"] {
                            values.push(PropValue::Str(s.into()));
                        }
                    }
                    FieldType::ShapePicker => {}
                }
                for v in values {
                    let what = format!("[{id}] {} / {} = {:?}", sec.title, f.key, v);
                    let res = r.guard(&what, || {
                        let mut ed = Editor::new(&text);
                        let before = ed.source().to_owned();
                        let edit = if sec.applies_to.is_empty() {
                            InspectorEdit::Diagram {
                                key: f.key.to_string(),
                                value: v.clone(),
                            }
                        } else if targets.is_empty() {
                            return None;
                        } else {
                            InspectorEdit::Element {
                                ids: targets.clone(),
                                key: f.key.to_string(),
                                value: v.clone(),
                            }
                        };
                        let res = ed.apply_inspector_edit(edit);
                        if res.is_err() {
                            return None;
                        }
                        if ed.engine().has_errors() {
                            let d = ed
                                .engine()
                                .analysis()
                                .diagnostics
                                .first()
                                .map(|d| d.message.clone());
                            return Some(format!(
                                "document invalid after edit: {d:?}\n{}",
                                ed.source()
                            ));
                        }
                        ed.dispatch(CanvasAction::Undo).ok();
                        if ed.source() != before {
                            return Some("undo did not restore".into());
                        }
                        None
                    });
                    if let Some(Some(m)) = res {
                        r.bug(format!("{what}: {m}"));
                    } else {
                        r.check(true, String::new);
                    }
                }
            }
        }
    }
    r.write();
}

#[test]
#[ignore = "qa"]
fn gallery_and_export() {
    let mut r = Report::new("gallery");
    for kind in kinds() {
        let id = kind.id().0;
        let entry = Entry::new(kind);
        let n = entry.templates().len().max(1);
        for t in 0..n {
            let what = format!("[{id}] starter {t}");
            let res = r.guard(&what, || {
                let text = entry.starter(t);
                let mut ed = Editor::new(&text);
                let mut out = vec![];
                if !entry.is_code_only() {
                    if ed.engine().has_errors() {
                        out.push(format!(
                            "starter has errors: {:?}",
                            ed.engine()
                                .analysis()
                                .diagnostics
                                .iter()
                                .map(|d| d.message.clone())
                                .take(2)
                                .collect::<Vec<_>>()
                        ));
                    }
                    if ed.engine().elements().is_empty() {
                        out.push("starter has no elements".into());
                    }
                    match ed.export_svg() {
                        None => out.push("export_svg returned None".into()),
                        Some(svg) => {
                            if !svg.contains("<svg") || !svg.contains("</svg>") {
                                out.push("svg malformed".into());
                            }
                            let l = svg.to_lowercase();
                            if l.contains("kolam") || l.contains("alpana") {
                                out.push("svg contains brand decoration/name".into());
                            }
                            if svg.contains("NaN") || svg.contains("inf\"") {
                                out.push("svg contains NaN/inf".into());
                            }
                        }
                    }
                    let saved = ed.save_text();
                    let ed2 = Editor::new(&saved);
                    if ed2.engine().has_errors() {
                        out.push("saved text does not reopen cleanly".into());
                    }
                    if ed2.engine().elements().len() != ed.engine().elements().len() {
                        out.push("element count changes after save+reopen".into());
                    }
                    if ed2.save_text() != saved {
                        out.push("second save differs from first (not stable)".into());
                    }
                }
                let _ = &mut ed;
                out
            });
            if let Some(v) = res {
                if v.is_empty() {
                    r.check(true, String::new);
                } else {
                    r.bug(format!("{what}: {}", v.join("; ")));
                }
            }
        }
    }
    r.write();
}

#[test]
#[ignore = "qa"]
fn files_corpus_and_odd_inputs() {
    let mut r = Report::new("files");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut count = 0;
    for dir in std::fs::read_dir(&root).unwrap().flatten() {
        if !dir.path().is_dir() {
            continue;
        }
        let kd = dir.file_name().to_string_lossy().to_string();
        let invalid: Vec<String> = std::fs::read_to_string(dir.path().join("INVALID"))
            .unwrap_or_default()
            .lines()
            .map(|s| s.trim().to_owned())
            .collect();
        for f in std::fs::read_dir(dir.path()).unwrap().flatten() {
            let p = f.path();
            if p.extension().and_then(|e| e.to_str()) != Some("mmd") {
                continue;
            }
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if invalid.iter().any(|l| l.starts_with(&name)) {
                continue;
            }
            let src = std::fs::read_to_string(&p).unwrap();
            if src.len() > 200_000 {
                continue;
            }
            count += 1;
            let what = format!("corpus/{kd}/{name}");
            let res = r.guard(&what, || {
                let ed = Editor::new(&src);
                let mut out: Vec<String> = vec![];
                if ed.engine().has_errors() {
                    return vec![];
                } // parser coverage is the corpus test's job
                let saved = ed.save_text();
                if saved.trim_end() != src.trim_end() && !saved.starts_with(src.trim_end()) {
                    out.push("unchanged document does not re-save byte-identical".into());
                }
                let ed2 = Editor::new(&saved);
                if ed2.save_text() != saved {
                    out.push("second save differs".into());
                }
                out
            });
            if let Some(v) = res {
                if v.is_empty() {
                    r.check(true, String::new);
                } else {
                    r.bug(format!("{what}: {}", v.join("; ")));
                }
            }
        }
    }
    println!("corpus files: {count}");
    // odd inputs
    let big = format!("flowchart TD\n{}", "    a --> b\n".repeat(10));
    let odd: Vec<(&str, String)> = vec![
        ("empty", "".into()), ("only newline", "\n".into()), ("BOM", "\u{feff}flowchart TD\n    a-->b\n".into()),
        ("CRLF", "flowchart TD\r\n    a-->b\r\n".into()), ("only layout block", "%% @alpana v1 abc\n%% @end\n".into()),
        ("binary junk", String::from_utf8_lossy(&[0u8, 159, 146, 150, 0xff, 1, 2, 3]).into_owned()),
        ("only header", "flowchart".into()), ("unknown header", "wibble\n a-->b".into()),
        ("nul", "flowchart TD\n a[\0]-->b\n".into()), ("tabs", "flowchart TD\n\ta-->b\n".into()),
        ("deep subgraph", { let mut s = String::from("flowchart TD\n"); for i in 0..200 { s.push_str(&format!("subgraph s{i}\n")); } s.push_str("a\n"); for _ in 0..200 { s.push_str("end\n"); } s }),
        ("repeat", big),
        ("huge label", format!("flowchart TD\n a[\"{}\"]\n", "w".repeat(100_000))),
        ("bad layout hash", "flowchart TD\n    a-->b\n%% @alpana v1 hash=deadbeef\n%% eJzLSM3JyQcABiwCFQ==\n%% @end\n".into()),
        ("frontmatter only", "---\ntitle: x\n---\n".into()),
        ("frontmatter bad yaml", "---\ntitle: [x\n---\nflowchart TD\n a-->b\n".into()),
        ("directive init", "%%{init: {\"theme\":\"dark\"}}%%\nflowchart TD\n a-->b\n".into()),
        ("bad directive", "%%{init: {\"theme\":\n flowchart TD\n a-->b\n".into()),
    ];
    for (name, t) in odd {
        let what = format!("odd input `{name}`");
        let res = r.guard(&what, || {
            let mut ed = Editor::new(&t);
            let _ = ed.save_text();
            let _ = ed.export_svg();
            let _ = ed.dispatch(CanvasAction::AddFromPalette {
                item: "shape:rect".into(),
                at: Point::new(1.0, 1.0),
                parent: None,
            });
            let _ = ed.auto_arrange();
        });
        if res.is_some() {
            r.check(true, String::new);
        }
    }
    // 10 MB limit
    let huge = format!("flowchart TD\n{}", "    a --> b\n".repeat(1_000_000));
    let ok = r.guard("10MB input", || {
        let ed = Editor::new(&huge);
        ed.engine().has_errors()
    });
    if ok.is_some() {
        r.passed += 1;
    }
    r.write();
}

/// Seeded random operation sequences with undo-all must return the original text.
#[test]
#[ignore = "qa"]
fn random_ops_undo_all() {
    let mut r = Report::new("fuzz");
    for kind in kinds() {
        let id = kind.id().0;
        let text = starter_text(kind, 0);
        let probe = Editor::new(&text);
        if probe.engine().has_errors() || probe.engine().kind().is_none() {
            continue;
        }
        let items: Vec<String> = kind
            .palette()
            .sections
            .iter()
            .flat_map(|s| s.items.iter())
            .filter(|i| matches!(i.action, alp_core::PaletteAction::AddElement { .. }))
            .map(|i| i.id.clone())
            .collect();
        for seed in 0..6u64 {
            let what = format!("[{id}] seed {seed}");
            let res = r.guard(&what, || {
                let mut ed = Editor::new(&text);
                let original = ed.source().to_owned();
                let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(7);
                let mut next = move || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
                let mut steps = 0;
                let mut log = vec![];
                for _ in 0..25 {
                    let els: Vec<_> = ed.engine().elements().iter().map(|e| (e.id, e.ends.is_some())).collect();
                    let pick = |n: u64, len: usize| (n as usize) % len.max(1);
                    let a = next();
                    let act = match a % 6 {
                        0 if !items.is_empty() => { let it = items[pick(next(), items.len())].clone(); log.push(format!("add {it}")); Some(CanvasAction::AddFromPalette { item: it, at: Point::new((next()%800) as f64, (next()%600) as f64), parent: None }) }
                        1 if els.len() > 1 => { let x = els[pick(next(), els.len())].0; log.push("delete".into()); Some(CanvasAction::Delete(vec![x])) }
                        2 if !els.is_empty() => { let x = els[pick(next(), els.len())].0; log.push("dup".into()); Some(CanvasAction::Duplicate { ids: vec![x], offset: Vec2::new(20.0, 20.0) }) }
                        3 if els.len() > 1 => { let n: Vec<_> = els.iter().filter(|e| !e.1).collect(); if n.len() < 2 { None } else { let f = n[pick(next(), n.len())].0; let t = n[pick(next(), n.len())].0; log.push("connect".into()); Some(CanvasAction::Connect { from: f, to: t, at: Point::new(50.0, 50.0) }) } }
                        4 if !els.is_empty() => { let x = els[pick(next(), els.len())].0; log.push("label".into()); Some(CanvasAction::EditLabel { id: x, text: format!("L{}", next() % 100) }) }
                        _ => None,
                    };
                    if let Some(a) = act {
                        let before_n = ed.source().to_owned();
                        match ed.dispatch(a) {
                            Ok(rep) if rep.refused.is_none() && ed.source() != before_n => steps += 1,
                            _ => {}
                        }
                        if ed.engine().has_errors() { return Some(format!("invalid document after ops {log:?}:\n{}", ed.source())); }
                    }
                }
                for _ in 0..steps + 5 { let _ = ed.dispatch(CanvasAction::Undo); }
                if ed.source() != original { return Some(format!("undo-all did not restore (ops {log:?}):\n--- original\n{original}\n--- got\n{}", ed.source())); }
                None
            });
            if let Some(Some(m)) = res {
                r.bug(format!("{what}: {m}"));
            } else {
                r.check(true, String::new);
            }
        }
    }
    r.write();
}

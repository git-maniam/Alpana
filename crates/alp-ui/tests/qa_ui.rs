//! QA sweeps: PNG export, completion/hover robustness, diagnostic spans of the Code tab.
#[path = "support/qa.rs"]
mod qa;

use alp_ui::editor::Editor;
use alp_ui::gallery::starter_text;
use qa::{kinds, Report};

#[test]
#[ignore = "qa"]
fn png_export_every_kind() {
    let mut r = Report::new("png");
    let ctx = egui::Context::default();
    for kind in kinds() {
        let id = kind.id().0;
        let text = starter_text(kind, 0);
        let what = format!("[{id}] png export");
        let res = r.guard(&what, || {
            let mut ed = Editor::with_context(&ctx, &text);
            if ed.engine().has_errors() || ed.engine().elements().is_empty() {
                return None;
            }
            for scale in [1.0f32, 2.0] {
                let Some((w, h, px)) = ed.export_rgba(&ctx, scale) else {
                    return Some(format!(
                        "export_rgba({scale}) returned None for a non-empty diagram"
                    ));
                };
                if w == 0 || h == 0 || px.len() != (w * h * 4) as usize {
                    return Some(format!("bad buffer {w}x{h} len {}", px.len()));
                }
                let ink = px
                    .chunks(4)
                    .filter(|p| p[3] > 0 && (p[0] < 235 || p[1] < 235 || p[2] < 235))
                    .count();
                if ink == 0 {
                    return Some(format!("export at {scale}x is blank (no ink)"));
                }
                if w > 16384 || h > 16384 {
                    return Some(format!("export size {w}x{h} is huge"));
                }
            }
            None
        });
        if let Some(Some(m)) = res {
            r.bug(format!("{what}: {m}"));
        } else {
            r.check(true, String::new);
        }
    }
    r.write();
}

fn boundaries(s: &str) -> Vec<usize> {
    let mut v: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
    v.push(s.len());
    v
}

#[test]
#[ignore = "qa"]
fn completion_hover_and_diagnostic_spans() {
    let mut r = Report::new("codetab");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    for kind in kinds() {
        let id = kind.id().0;
        let mut texts = vec![starter_text(kind, 0), "héllo → 世界 😀\n".repeat(3)];
        // a few corpus files of the kind
        if let Ok(rd) = std::fs::read_dir(root.join(id)) {
            let mut files: Vec<_> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("mmd"))
                .collect();
            files.sort();
            for p in files.into_iter().take(3) {
                if let Ok(t) = std::fs::read_to_string(p) {
                    if t.len() < 6000 {
                        texts.push(t);
                    }
                }
            }
        }
        for t in texts {
            let what = format!("[{id}] complete/hover over {} bytes", t.len());
            let res = r.guard(&what, || {
                for at in boundaries(&t) {
                    if let Some(c) = kind.complete(&t, at) {
                        if c.replace.start > c.replace.end
                            || c.replace.end > t.len()
                            || !t.is_char_boundary(c.replace.start)
                            || !t.is_char_boundary(c.replace.end)
                        {
                            return Some(format!(
                                "complete at {at}: bad replace range {:?}",
                                c.replace
                            ));
                        }
                        if c.items
                            .iter()
                            .any(|i| i.insert.is_empty() && i.label.is_empty())
                        {
                            return Some(format!("complete at {at}: empty item"));
                        }
                    }
                    let _ = kind.hover(&t, at);
                }
                // diagnostic spans
                let ed = Editor::new(&t);
                for d in &ed.engine().analysis().diagnostics {
                    let s = &d.span;
                    if s.start > s.end || s.end > ed.engine().body().len() + 1_000_000 {
                        return Some(format!("diagnostic `{}` has a bad span {:?}", d.message, s));
                    }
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
    r.write();
}

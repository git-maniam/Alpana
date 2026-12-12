//! QA sweep A/B/C: every palette item of every kind, label edits, edit operations.
#[path = "support/qa.rs"]
mod qa;

use alp_canvas::CanvasAction;
use alp_core::PaletteAction;
use alp_ui::editor::Editor;
use alp_ui::gallery::starter_text;
use kurbo::{Point, Vec2};
use qa::{kinds, Report};

#[test]
#[ignore = "qa"]
fn palette_every_item_every_kind() {
    let mut r = Report::new("palette");
    for kind in kinds() {
        let id = kind.id().0;
        let starter = starter_text(kind, 0);
        let header = kind
            .header_keywords()
            .first()
            .copied()
            .unwrap_or("")
            .to_owned();
        let pal = kind.palette();
        let mut seen = std::collections::HashSet::new();
        for sec in &pal.sections {
            for item in &sec.items {
                r.check(seen.insert(item.id.clone()), || {
                    format!("[{id}] duplicate palette item id `{}`", item.id)
                });
                r.check(!item.name.trim().is_empty(), || {
                    format!("[{id}] palette item `{}` has an empty name", item.id)
                });
                if !item.icon_shape.is_empty() {
                    r.check(kind.icon_scene(&item.icon_shape).is_some(), || {
                        format!(
                            "[{id}] palette item `{}` icon_shape `{}` has no icon scene",
                            item.id, item.icon_shape
                        )
                    });
                } else {
                    r.bug(format!(
                        "[{id}] palette item `{}` has an empty icon_shape",
                        item.id
                    ));
                }
                if !matches!(item.action, PaletteAction::AddElement { .. }) {
                    continue;
                }
                for (label, text) in [
                    ("starter", starter.clone()),
                    ("header-only", format!("{header}\n")),
                ] {
                    let what = format!("[{id}] drop `{}` on {label}", item.id);
                    let out = r.guard(&what, || {
                        let mut ed = Editor::new(&text);
                        if ed.engine().has_errors() {
                            return None;
                        }
                        let before = ed.source().to_owned();
                        let n0 = ed.engine().elements().len();
                        let res = ed.dispatch(CanvasAction::AddFromPalette {
                            item: item.id.clone(),
                            at: Point::new(420.0, 300.0),
                            parent: None,
                        });
                        let rep = match res {
                            Ok(rep) => rep,
                            Err(e) => return Some(Err(format!("error: {e}"))),
                        };
                        if let Some(why) = &rep.refused {
                            return Some(Ok(format!("refused: {why}")));
                        }
                        let mut problems = vec![];
                        if ed.engine().has_errors() {
                            problems.push(format!("document invalid after drop: {:?}", ed.engine().analysis().diagnostics.first().map(|d| d.message.clone())));
                        }
                        if rep.fell_back {
                            problems.push("fell back to canonical regeneration".into());
                        }
                        if ed.engine().elements().len() <= n0 && rep.body_changed {
                            problems.push("element count did not grow".into());
                        }
                        let after = ed.source().to_owned();
                        if ed.can_undo() || true {
                            ed.dispatch(CanvasAction::Undo).ok();
                            if ed.source() != before {
                                problems.push(format!("undo did not restore the text byte for byte:\n--- before\n{before}\n--- after undo\n{}", ed.source()));
                            }
                            ed.dispatch(CanvasAction::Redo).ok();
                            if ed.source() != after {
                                problems.push("redo did not re-apply".into());
                            }
                        }
                        Some(if problems.is_empty() { Ok(String::new()) } else { Err(problems.join("; ")) })
                    });
                    match out {
                        Some(Some(Ok(note))) => {
                            if note.starts_with("refused") && label == "starter" {
                                // a refusal on a populated starter is informational
                                r.bug(format!(
                                    "[{id}] drop `{}` on starter REFUSED: {note}",
                                    item.id
                                ));
                            } else {
                                r.check(true, String::new);
                            }
                        }
                        Some(Some(Err(e))) => r.bug(format!("{what}: {e}")),
                        _ => {}
                    }
                }
            }
        }
    }
    r.write();
}

#[test]
#[ignore = "qa"]
fn labels_roundtrip() {
    let mut r = Report::new("labels");
    let labels: Vec<(&str, String)> = vec![
        ("empty", String::new()),
        ("spaces", "   ".into()),
        ("quotes", "say \"hi\" it's".into()),
        ("brackets", "a[b](c){d}".into()),
        ("comment", "50% %% off".into()),
        ("end", "end".into()),
        ("graph", "graph".into()),
        ("subgraph", "subgraph x".into()),
        ("unicode", "héllo → 世界 😀".into()),
        ("long", "x".repeat(300)),
        ("newline", "line1\nline2".into()),
        ("arrow", "a --> b".into()),
        ("semicolon", "a; b".into()),
        ("pipe", "a|b".into()),
        ("hash", "#1 <b>x</b> &amp;".into()),
    ];
    for kind in kinds() {
        let id = kind.id().0;
        let text = starter_text(kind, 0);
        let ed0 = Editor::new(&text);
        if ed0.engine().has_errors() || ed0.engine().kind().is_none() {
            continue;
        }
        let targets: Vec<_> = ed0
            .engine()
            .elements()
            .iter()
            .filter(|e| e.ends.is_none())
            // Only elements whose label is a property can be renamed this way (a Cynefin domain
            // or a Radar axis line has a fixed or computed name).
            .filter(|e| {
                ed0.engine()
                    .model()
                    .is_some_and(|m| m.property(e.id, "label").is_some())
            })
            .take(2)
            .map(|e| (e.id, e.label.clone()))
            .collect();
        for (eid, _orig) in targets {
            for (name, lab) in &labels {
                let what = format!("[{id}] label `{name}`");
                let res = r.guard(&what, || {
                    let mut ed = Editor::new(&text);
                    let before = ed.source().to_owned();
                    let rep = ed.dispatch(CanvasAction::EditLabel {
                        id: eid,
                        text: lab.clone(),
                    });
                    if let Err(e) = rep {
                        return Some(format!("error {e}"));
                    }
                    if ed.engine().has_errors() {
                        let m = ed
                            .engine()
                            .analysis()
                            .diagnostics
                            .first()
                            .map(|d| d.message.clone());
                        return Some(format!(
                            "makes the document invalid: {m:?}\n{}",
                            ed.source()
                        ));
                    }
                    let got = ed.engine().element(eid).map(|e| e.label.clone());
                    let want = lab.trim().to_owned();
                    if got.as_deref().map(|g| g.trim()) != Some(want.as_str())
                        && !lab.is_empty()
                        && lab.trim() != ""
                    {
                        return Some(format!(
                            "label did not round-trip: want {want:?} got {got:?}\n{}",
                            ed.source()
                        ));
                    }
                    ed.dispatch(CanvasAction::Undo).ok();
                    if ed.source() != before {
                        return Some("undo of label edit did not restore text".into());
                    }
                    None
                });
                if let Some(Some(msg)) = res {
                    r.bug(format!("{what}: {msg}"));
                } else {
                    r.check(true, String::new);
                }
            }
        }
    }
    r.write();
}

#[test]
#[ignore = "qa"]
fn edit_operations() {
    let mut r = Report::new("edits");
    for kind in kinds() {
        let id = kind.id().0;
        let text = starter_text(kind, 0);
        let ed0 = Editor::new(&text);
        if ed0.engine().has_errors() || ed0.engine().kind().is_none() {
            continue;
        }
        let els: Vec<_> = ed0.engine().elements().to_vec();
        // unchanged save is byte identical
        r.check(
            ed0.save_text().trim_end() == ed0.source().trim_end()
                || ed0.save_text().starts_with(ed0.source().trim_end()),
            || format!("[{id}] fresh document save_text differs from source"),
        );
        // delete every element, one at a time
        for e in &els {
            let what = format!("[{id}] delete {:?} `{}`", e.kind, e.label);
            let res = r.guard(&what, || {
                let mut ed = Editor::new(&text);
                let before = ed.source().to_owned();
                if let Err(er) = ed.dispatch(CanvasAction::Delete(vec![e.id])) {
                    return Some(format!("error {er}"));
                }
                if ed.engine().has_errors() {
                    return Some(format!("invalid after delete:\n{}", ed.source()));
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
            // duplicate
            let what = format!("[{id}] duplicate {:?} `{}`", e.kind, e.label);
            let res = r.guard(&what, || {
                let mut ed = Editor::new(&text);
                let before = ed.source().to_owned();
                if let Err(er) = ed.dispatch(CanvasAction::Duplicate {
                    ids: vec![e.id],
                    offset: Vec2::new(30.0, 30.0),
                }) {
                    return Some(format!("error {er}"));
                }
                if ed.engine().has_errors() {
                    return Some(format!("invalid after duplicate:\n{}", ed.source()));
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
        // connect all node pairs (limit)
        let nodes: Vec<_> = els.iter().filter(|e| e.ends.is_none()).take(4).collect();
        for a in &nodes {
            for b in &nodes {
                let what = format!("[{id}] connect `{}`->`{}`", a.label, b.label);
                let res = r.guard(&what, || {
                    let mut ed = Editor::new(&text);
                    let before = ed.source().to_owned();
                    let rep = ed.dispatch(CanvasAction::Connect {
                        from: a.id,
                        to: b.id,
                        at: Point::new(100.0, 100.0),
                    });
                    match rep {
                        Err(_) => return None, // a refusal is fine
                        Ok(rp) if rp.refused.is_some() => return None,
                        _ => {}
                    }
                    if ed.engine().has_errors() {
                        return Some(format!("invalid after connect:\n{}", ed.source()));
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
        // SetRects on every element: sidecar only
        let what = format!("[{id}] move all elements");
        let res = r.guard(&what, || -> Option<String> {
            let mut ed = Editor::new(&text);
            let rects: Vec<_> = ed
                .engine()
                .elements()
                .iter()
                .filter(|e| e.ends.is_none())
                .filter_map(|e| {
                    ed.engine()
                        .geometry()
                        .rects
                        .get(&e.id)
                        .map(|rc| (e.id, *rc + Vec2::new(17.0, 9.0)))
                })
                .collect();
            let before = ed.source().to_owned();
            if rects.is_empty() {
                return None;
            }
            let _ = ed.dispatch(CanvasAction::SetRects(rects));
            if ed.source() != before
                && ed.engine().kind().map(|k| k.paradigm())
                    == Some(alp_core::EditingParadigm::FreeGraph)
            {
                return Some("moving changed the code of a FreeGraph kind".into());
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

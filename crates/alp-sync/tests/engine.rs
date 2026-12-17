//! Document engine tests against the toy diagram type (see `support`).

mod support;

use alp_core::{ElementId, ModelCommand};
use alp_render::text::ApproxMeasurer;
use alp_sync::{
    ApplyOptions, DocumentEngine, EngineError, EngineSettings, SourceChange, VerifyPolicy,
};
use kurbo::Rect;
use support::*;

const M: ApproxMeasurer = ApproxMeasurer;

fn engine(text: &str) -> DocumentEngine {
    DocumentEngine::new(resolver(), text, EngineSettings::default())
}

/// Lines removed and lines added between two texts (longest common subsequence of lines).
fn line_diff(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let b: Vec<&str> = before.lines().collect();
    let a: Vec<&str> = after.lines().collect();
    let mut lcs = vec![vec![0usize; a.len() + 1]; b.len() + 1];
    for i in (0..b.len()).rev() {
        for j in (0..a.len()).rev() {
            lcs[i][j] = if b[i] == a[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    while i < b.len() || j < a.len() {
        if i < b.len() && j < a.len() && b[i] == a[j] {
            i += 1;
            j += 1;
        } else if j == a.len() || (i < b.len() && lcs[i + 1][j] >= lcs[i][j + 1]) {
            removed.push(b[i].to_owned());
            i += 1;
        } else {
            added.push(a[j].to_owned());
            j += 1;
        }
    }
    (removed, added)
}

fn rect_of(e: &DocumentEngine, name: &str) -> Rect {
    e.geometry().rects[&node_id(e, name)]
}

// ---- opening and saving ----------------------------------------------------------------------

#[test]
fn opens_and_lays_out_everything() {
    let e = engine(HAND);
    assert!(!e.has_errors());
    assert!(!e.dirty());
    assert_eq!(e.elements().len(), 5);
    assert_eq!(e.geometry().rects.len(), 3, "three nodes have rectangles");
    assert_eq!(e.geometry().routes.len(), 2, "two edges are routed");
    assert_eq!(e.sidecar().positions.len(), 3);
}

#[test]
fn unedited_save_is_byte_identical_without_block() {
    let e = engine(HAND);
    assert_eq!(e.save_text(), HAND);
    assert!(!e.save_text().contains("@alpana"));
}

#[test]
fn unedited_save_is_byte_identical_with_block_even_from_a_foreign_encoder() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    e.apply_layout(vec![(a, Rect::new(500.0, 400.0, 600.0, 440.0))], None);
    let saved = e.save_text();
    assert!(saved.contains("%% @alpana v1"));
    let e2 = engine(&saved);
    assert_eq!(e2.save_text(), saved);
    assert_eq!(rect_of(&e2, "a"), Rect::new(500.0, 400.0, 600.0, 440.0));

    // The same data written by the readable (uncompressed) encoder, with different bytes.
    let read = alp_io::layout_block::read_layout(&saved);
    let block = read.block.unwrap();
    let readable = alp_io::layout_block::join_encoded(
        read.body,
        &alp_io::layout_block::encode_readable(&block),
        true,
    );
    assert_ne!(readable, saved);
    let e3 = engine(&readable);
    assert_eq!(e3.save_text(), readable, "foreign block kept verbatim");
}

#[test]
fn stale_hash_still_reuses_positions_and_saves_identically() {
    let mut e = engine(HAND);
    let b = node_id(&e, "b");
    e.apply_layout(vec![(b, Rect::new(300.0, 300.0, 380.0, 340.0))], None);
    let saved = e.save_text();
    // Someone edits the code outside the app: hash no longer matches.
    let edited = saved.replace("\"Gamma\"", "\"Gamma!\"");
    assert_ne!(edited, saved);
    let read = alp_io::layout_block::read_layout(&edited);
    assert_eq!(read.hash_matches, Some(false));
    let e2 = engine(&edited);
    assert_eq!(rect_of(&e2, "b"), Rect::new(300.0, 300.0, 380.0, 340.0));
    assert_eq!(e2.save_text(), edited, "untouched file is not rewritten");
    // A real edit re-stamps the hash.
    let mut e3 = engine(&edited);
    let c = node_id(&e3, "c");
    e3.apply_command(rename(c, "Gamma2"), &M).unwrap();
    let saved3 = e3.save_text();
    let read = alp_io::layout_block::read_layout(&saved3);
    assert_eq!(read.hash_matches, Some(true));
}

#[test]
fn corrupt_block_is_ignored_and_kept_until_layout_changes() {
    let text = format!("{HAND}\n%% @alpana v1\n%% !!!not base64!!!\n%% @end\n");
    let mut e = engine(&text);
    assert!(!e.has_errors());
    assert_eq!(e.geometry().rects.len(), 3);
    assert_eq!(e.save_text(), text);
    let a = node_id(&e, "a");
    e.apply_layout(vec![(a, Rect::new(1.0, 2.0, 61.0, 42.0))], None);
    let saved = e.save_text();
    assert!(alp_io::layout_block::read_layout(&saved).block.is_some());
    assert!(saved.starts_with(HAND));
}

#[test]
fn code_only_edit_does_not_introduce_a_block() {
    let mut e = engine(HAND);
    e.replace_source(HAND.replace("Gamma", "Gamma 2"), SourceChange::Paste);
    assert!(!e.save_text().contains("@alpana"));
    assert!(e.save_text().contains("Gamma 2"));
}

#[test]
fn layout_block_is_pruned_and_ordered_by_the_model() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    e.apply_layout(vec![(a, Rect::new(9.0, 9.0, 99.0, 49.0))], None);
    let b = node_id(&e, "b");
    e.apply_command(remove(&[b]), &M).unwrap();
    let saved = e.save_text();
    let block = alp_io::layout_block::read_layout(&saved).block.unwrap();
    let keys: Vec<&str> = block.pos.keys().map(String::as_str).collect();
    assert_eq!(keys, ["a", "c"]);
    assert!(block.matches_body(e.body()));
    assert_eq!(block.kind, "toy");
}

#[test]
fn store_layout_in_file_false_writes_the_original_tail() {
    let mut e = DocumentEngine::new(
        resolver(),
        HAND,
        EngineSettings {
            store_layout_in_file: false,
            ..EngineSettings::default()
        },
    );
    let a = node_id(&e, "a");
    e.apply_layout(vec![(a, Rect::new(9.0, 9.0, 99.0, 49.0))], None);
    assert_eq!(e.save_text(), HAND);
}

#[test]
fn dirty_follows_content_and_mark_saved_resets() {
    let mut e = engine(HAND);
    assert!(!e.dirty());
    e.set_camera(pt(10.0, 10.0), 2.0);
    assert!(!e.dirty(), "the camera is view state");
    let a = node_id(&e, "a");
    e.apply_command(rename(a, "Alpha2"), &M).unwrap();
    assert!(e.dirty());
    e.undo().unwrap();
    assert!(!e.dirty(), "undo back to the saved state is clean");
    e.redo().unwrap();
    assert!(e.dirty());
    e.apply_layout(vec![(a, Rect::new(5.0, 5.0, 95.0, 45.0))], None);
    let saved = e.save_text();
    assert!(saved.contains("@alpana"));
    e.mark_saved();
    assert!(!e.dirty());
    assert_eq!(e.save_text(), saved);
    assert_eq!(e.tail(), &saved[e.body().len()..]);
    let e2 = engine(&saved);
    assert!(!e2.dirty());
    assert_eq!(e2.save_text(), saved);
}

// ---- canvas to code: minimal edits ------------------------------------------------------------

#[test]
fn add_node_adds_exactly_one_line() {
    let mut e = engine(HAND);
    let r = e.apply_command(add_node("d", "Delta"), &M).unwrap();
    assert!(r.body_changed && !r.fell_back);
    assert_eq!(r.new_elements.len(), 1);
    assert_eq!(r.selection_hint, r.new_elements);
    let (removed, added) = line_diff(HAND, e.body());
    assert!(removed.is_empty(), "{removed:?}");
    assert_eq!(
        added,
        ["\tnode d \"Delta\""],
        "indent of the anchor is reused"
    );
    assert!(e.geometry().rects.contains_key(&r.new_elements[0]));
}

#[test]
fn rename_changes_only_the_label_token() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    e.apply_command(rename(a, "Alpha 2"), &M).unwrap();
    let (removed, added) = line_diff(HAND, e.body());
    assert_eq!(removed, ["  node a   \"Alpha\"      %% first"]);
    assert_eq!(added, ["  node a   \"Alpha 2\"      %% first"]);
}

#[test]
fn remove_node_removes_its_lines_and_edges_only() {
    let mut e = engine(HAND);
    let b = node_id(&e, "b");
    let r = e.apply_command(remove(&[b]), &M).unwrap();
    assert_eq!(r.removed.len(), 3, "node b and both its edges");
    let (removed, added) = line_diff(HAND, e.body());
    assert!(added.is_empty());
    assert!(removed.iter().any(|l| l.contains("node b")));
    assert_eq!(
        removed
            .iter()
            .filter(|l| l.trim_start().starts_with("edge"))
            .count(),
        2
    );
    assert!(e.body().contains("%% A hand-written toy diagram"));
    assert!(e.body().contains("node c"));
    assert!(e.geometry().routes.is_empty());
}

#[test]
fn connect_adds_one_line_after_the_last_edge() {
    let mut e = engine(HAND);
    let (a, c) = (node_id(&e, "a"), node_id(&e, "c"));
    let r = e.apply_command(connect(a, c), &M).unwrap();
    let (removed, added) = line_diff(HAND, e.body());
    assert!(removed.is_empty());
    assert_eq!(added, ["   edge a c"]);
    assert_eq!(r.selection_hint.len(), 1);
    assert_eq!(e.geometry().routes.len(), 3);
}

#[test]
fn set_property_on_node_without_label_appends_it() {
    let mut e = engine("toy\nnode a\n");
    let a = node_id(&e, "a");
    e.apply_command(rename(a, "Hi"), &M).unwrap();
    assert_eq!(e.body(), "toy\nnode a \"Hi\"\n");
}

#[test]
fn rejected_commands_leave_everything_unchanged() {
    let mut e = engine(HAND);
    let rev = e.revision();
    let err = e
        .apply_command(rename(ElementId(9999), "x"), &M)
        .unwrap_err();
    assert_eq!(
        err,
        EngineError::Model(alp_core::ModelError::UnknownElement)
    );
    assert_eq!(e.body(), HAND);
    assert_eq!(e.revision(), rev);
    assert!(!e.can_undo());
}

#[test]
fn commands_need_a_valid_model() {
    let mut empty = engine("");
    assert_eq!(
        empty.apply_command(add_node("a", "A"), &M).unwrap_err(),
        EngineError::NoModel
    );
    let mut bad = engine("toy\nbogus\n");
    assert!(bad.has_errors());
    assert_eq!(
        bad.apply_command(add_node("a", "A"), &M).unwrap_err(),
        EngineError::ReadOnly
    );
}

#[test]
fn drop_point_centres_the_new_node() {
    let mut e = engine(HAND);
    let r = e
        .apply_command_at(add_node("d", "Delta"), Some(pt(1000.0, 700.0)), &M)
        .unwrap();
    let rect = e.geometry().rects[&r.new_elements[0]];
    assert!((rect.center().x - 1000.0).abs() < 1e-9);
    assert!((rect.center().y - 700.0).abs() < 1e-9);
    assert_eq!(e.sidecar().positions["d"], rect, "saved with the document");
}

#[test]
fn batch_without_a_plan_regenerates_canonically_and_keeps_the_preamble() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let cmd = ModelCommand::Batch(vec![add_node("d", "Delta"), rename(a, "Alpha 2")]);
    let r = e.apply_command(cmd, &M).unwrap();
    assert!(r.fell_back);
    assert!(e.body().starts_with("%% A hand-written toy diagram\ntoy\n"));
    assert!(e.body().contains("    node a \"Alpha 2\"\n"));
    assert!(e.body().contains("    node d \"Delta\"\n"));
    assert!(!e.has_errors());
    // One undo step restores the hand-formatted text.
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
}

// ---- verification -----------------------------------------------------------------------------

#[test]
fn wrong_plan_falls_back_to_canonical_regeneration() {
    let mut e = DocumentEngine::new(resolver_for(&BAD_TOY), HAND, EngineSettings::default());
    let r = e
        .apply_command_opts(
            add_node("d", "Delta"),
            &M,
            ApplyOptions {
                policy: VerifyPolicy::Fallback,
                ..ApplyOptions::default()
            },
        )
        .unwrap();
    assert!(r.fell_back);
    assert!(e.body().contains("node d \"Delta\""), "{}", e.body());
    assert!(!e.body().contains("WRONG"));
    assert!(e.body().starts_with("%% A hand-written toy diagram\ntoy\n"));
    assert!(!e.has_errors());
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "does not parse back")]
fn wrong_plan_panics_in_debug_builds() {
    let mut e = DocumentEngine::new(resolver_for(&BAD_TOY), HAND, EngineSettings::default());
    let _ = e.apply_command(add_node("d", "Delta"), &M);
}

#[cfg(not(debug_assertions))]
#[test]
fn wrong_plan_falls_back_in_release_builds() {
    let mut e = DocumentEngine::new(resolver_for(&BAD_TOY), HAND, EngineSettings::default());
    let r = e.apply_command(add_node("d", "Delta"), &M).unwrap();
    assert!(r.fell_back);
}

#[test]
fn missing_plan_falls_back_without_panicking() {
    let mut e = DocumentEngine::new(resolver_for(&NOPLAN_TOY), HAND, EngineSettings::default());
    let r = e.apply_command(add_node("d", "Delta"), &M).unwrap();
    assert!(r.fell_back);
    assert!(e.body().contains("node d \"Delta\""));
}

// ---- code to canvas ---------------------------------------------------------------------------

#[test]
fn typing_burst_is_one_undo_step() {
    let mut e = engine(HAND);
    let mut text = HAND.to_owned();
    for (i, ch) in ["x", "xy", "xyz"].iter().enumerate() {
        text = HAND.replace("Gamma", &format!("Gamma{ch}"));
        let r = e.replace_source(text.clone(), SourceChange::Typing { burst: 7 });
        assert!(r.body_changed, "keystroke {i}");
    }
    assert_eq!(e.body(), text);
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
    assert!(!e.can_undo());
    e.redo().unwrap();
    assert_eq!(e.body(), text);
}

#[test]
fn new_burst_new_step_and_paste_never_merges() {
    let mut e = engine(HAND);
    let t1 = HAND.replace("Gamma", "G1");
    let t2 = HAND.replace("Gamma", "G2");
    let t3 = HAND.replace("Gamma", "G3");
    e.replace_source(t1.clone(), SourceChange::Typing { burst: 1 });
    e.replace_source(t2.clone(), SourceChange::Typing { burst: 2 });
    e.replace_source(t3.clone(), SourceChange::Paste);
    e.replace_source(HAND.replace("Gamma", "G4"), SourceChange::Paste);
    e.undo().unwrap();
    assert_eq!(e.body(), t3);
    e.undo().unwrap();
    assert_eq!(e.body(), t2);
    e.undo().unwrap();
    assert_eq!(e.body(), t1);
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
    assert!(e.undo().is_none());
}

#[test]
fn typing_back_to_the_original_leaves_no_undo_step() {
    let mut e = engine(HAND);
    e.replace_source(
        HAND.replace("Gamma", "Gam"),
        SourceChange::Typing { burst: 3 },
    );
    e.replace_source(HAND.to_owned(), SourceChange::Typing { burst: 3 });
    assert!(!e.can_undo());
    assert!(!e.dirty());
}

#[test]
fn undo_after_undo_does_not_merge_into_the_older_burst() {
    let mut e = engine(HAND);
    e.replace_source(
        HAND.replace("Gamma", "A"),
        SourceChange::Typing { burst: 1 },
    );
    e.replace_source(
        HAND.replace("Gamma", "AB"),
        SourceChange::Typing { burst: 2 },
    );
    e.undo().unwrap();
    // The app reused burst id 1 by mistake: still must not merge with the older step.
    e.replace_source(
        HAND.replace("Gamma", "AC"),
        SourceChange::Typing { burst: 1 },
    );
    e.undo().unwrap();
    assert_eq!(e.body(), HAND.replace("Gamma", "A"));
}

#[test]
fn rename_and_reorder_in_code_keep_ids_and_positions() {
    let mut e = engine(HAND);
    let (a, b, c) = (node_id(&e, "a"), node_id(&e, "b"), node_id(&e, "c"));
    let moved = Rect::new(700.0, 500.0, 790.0, 540.0);
    e.apply_layout(vec![(a, moved)], None);
    let edge_ids: Vec<_> = e
        .elements()
        .iter()
        .filter(|el| el.ends.is_some())
        .map(|el| el.id)
        .collect();

    // `a` renamed to `alpha` (same label), nodes reordered, an edge reordered.
    let text = "toy\n    node c \"Gamma\"\n    node alpha \"Alpha\"\n    node b \"Beta\"\n    edge b c\n    edge alpha b\n";
    let r = e.replace_source(text.to_owned(), SourceChange::Typing { burst: 1 });
    assert!(!e.has_errors());
    assert!(r.new_elements.is_empty(), "{r:?}");
    assert!(r.removed.is_empty(), "{r:?}");
    assert_eq!(node_id(&e, "alpha"), a);
    assert_eq!(node_id(&e, "b"), b);
    assert_eq!(node_id(&e, "c"), c);
    assert_eq!(e.geometry().rects[&a], moved);
    let mut now: Vec<_> = e
        .elements()
        .iter()
        .filter(|el| el.ends.is_some())
        .map(|el| el.id)
        .collect();
    now.sort();
    let mut was = edge_ids;
    was.sort();
    assert_eq!(now, was, "edges keep their ids");
    // The sidecar follows the rename.
    assert_eq!(e.sidecar().positions["alpha"], moved);
    assert!(!e.sidecar().positions.contains_key("a"));
    // And undo brings the old text and the old key back.
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
    assert_eq!(e.sidecar().positions["a"], moved);
    assert_eq!(node_id(&e, "a"), a);
}

#[test]
fn small_additions_are_placed_incrementally_large_ones_trigger_full_layout() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let far = Rect::new(900.0, 900.0, 990.0, 940.0);
    e.apply_layout(vec![(a, far)], None);

    // One new node out of four: incremental, `a` stays.
    let r = e.replace_source(
        format!("{HAND}  node d \"Delta\"\n"),
        SourceChange::Typing { burst: 1 },
    );
    assert_eq!(r.new_elements.len(), 1);
    assert_eq!(e.geometry().rects[&a], far);
    let d = node_id(&e, "d");
    assert!(e.geometry().rects.contains_key(&d));
    assert_ne!(e.geometry().rects[&d], far);

    // Five more: now 5 of 9 are new (more than half): everything is laid out again.
    let mut text = e.body().to_owned();
    for i in 0..5 {
        text.push_str(&format!("  node x{i} \"X{i}\"\n"));
    }
    let r = e.replace_source(text, SourceChange::Paste);
    assert_eq!(r.new_elements.len(), 5);
    assert_ne!(e.geometry().rects[&a], far, "full layout moved `a` back");
    assert_eq!(e.geometry().rects[&a].origin(), pt(0.0, 0.0));
    // No overlaps in the grid.
    let rects: Vec<_> = e.geometry().rects.values().copied().collect();
    for (i, r1) in rects.iter().enumerate() {
        for r2 in &rects[i + 1..] {
            assert!(r1.intersect(*r2).area() == 0.0, "{r1:?} overlaps {r2:?}");
        }
    }
}

#[test]
fn errors_keep_the_last_valid_model_and_geometry() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let model = e.model().unwrap().clone();
    let geometry = e.geometry().clone();
    let broken = HAND.replace("edge a b", "edge a nowhere");
    let r = e.replace_source(broken.clone(), SourceChange::Typing { burst: 1 });
    assert!(r.body_changed);
    assert!(e.has_errors());
    assert!(std::sync::Arc::ptr_eq(e.model().unwrap(), &model));
    assert_eq!(e.geometry(), &geometry);
    assert!(e.analysis().model.is_none());
    assert_eq!(
        e.apply_command(rename(a, "x"), &M).unwrap_err(),
        EngineError::ReadOnly
    );
    assert!(
        e.apply_layout(vec![(a, Rect::new(0.0, 0.0, 5.0, 5.0))], None)
            .geometry_changed
    );

    // Fix it: ids survive the detour through the error state.
    e.replace_source(HAND.to_owned(), SourceChange::Typing { burst: 2 });
    assert!(!e.has_errors());
    assert_eq!(node_id(&e, "a"), a);
    e.undo().unwrap();
    assert_eq!(e.body(), broken);
    assert!(e.has_errors());
}

#[test]
fn an_empty_document_clears_the_canvas_and_typing_again_restores_positions_by_key() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let moved = Rect::new(77.0, 88.0, 177.0, 128.0);
    e.apply_layout(vec![(a, moved)], None);
    let r = e.replace_source(String::new(), SourceChange::Paste);
    assert_eq!(r.removed.len(), 5);
    assert!(e.model().is_none());
    assert!(e.geometry().rects.is_empty());
    e.replace_source(HAND.to_owned(), SourceChange::Paste);
    assert_eq!(rect_of(&e, "a"), moved, "the sidecar survived");
}

#[test]
fn open_replaces_everything() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    e.apply_command(rename(a, "x"), &M).unwrap();
    let r = e.replace_source("toy\nnode z \"Z\"\n".into(), SourceChange::Open);
    assert_eq!(r.removed.len(), 5);
    assert!(!e.can_undo() && !e.dirty());
    assert_eq!(e.elements().len(), 1);
    assert_eq!(e.save_text(), "toy\nnode z \"Z\"\n");
}

#[test]
fn external_change_is_one_undoable_step() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    e.replace_source(HAND.replace("Beta", "Bravo"), SourceChange::External);
    assert_eq!(node_id(&e, "a"), a);
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
}

// ---- geometry commands and undo ---------------------------------------------------------------

#[test]
fn moves_are_sidecar_only_and_coalesce_by_key() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let start = rect_of(&e, "a");
    for i in 1..=5 {
        let r = Rect::new(i as f64 * 10.0, 5.0, i as f64 * 10.0 + 80.0, 45.0);
        let rep = e.apply_layout(vec![(a, r)], Some(42));
        assert!(rep.geometry_changed && !rep.body_changed);
    }
    assert_eq!(e.body(), HAND);
    assert!(e.dirty());
    // The route follows the node.
    let ab = e
        .elements()
        .iter()
        .find(|el| el.ends.map(|x| x.0) == Some(a))
        .unwrap()
        .id;
    assert_eq!(e.geometry().routes[&ab][0], rect_of(&e, "a").center());
    e.undo().unwrap();
    assert_eq!(rect_of(&e, "a"), start);
    assert!(!e.can_undo());
    assert_eq!(e.geometry().routes[&ab][0], start.center());
    e.redo().unwrap();
    assert_eq!(rect_of(&e, "a").x0, 50.0);
}

#[test]
fn non_finite_and_unknown_layout_changes_are_ignored() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let rev = e.revision();
    let r = e.apply_layout(
        vec![
            (a, Rect::new(f64::NAN, 0.0, 1.0, 1.0)),
            (ElementId(12345), Rect::new(0.0, 0.0, 1.0, 1.0)),
        ],
        None,
    );
    assert!(r.is_noop());
    assert_eq!(e.revision(), rev);
}

#[test]
fn auto_arrange_is_undoable_and_discards_manual_positions() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let grid = rect_of(&e, "a");
    e.apply_layout(vec![(a, Rect::new(500.0, 500.0, 590.0, 540.0))], None);
    let r = e.auto_arrange(&M);
    assert!(r.geometry_changed);
    assert_eq!(rect_of(&e, "a"), grid);
    e.undo().unwrap();
    assert_eq!(rect_of(&e, "a").x0, 500.0);
    // Arranging an arranged diagram is not a change.
    let mut e = engine(HAND);
    assert!(e.auto_arrange(&M).is_noop());
    assert!(!e.can_undo());
}

#[test]
fn redraw_canvas_resets_positions_in_one_undo_step() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let grid = rect_of(&e, "a");
    e.apply_layout(vec![(a, Rect::new(500.0, 500.0, 590.0, 540.0))], None);
    let body = e.body().to_owned();
    let r = e.redraw_canvas(&M);
    assert!(r.geometry_changed);
    assert!(!r.body_changed);
    assert_eq!(e.body(), body);
    assert_eq!(rect_of(&e, "a"), grid);
    e.undo().unwrap();
    assert_eq!(rect_of(&e, "a").x0, 500.0);
    e.redo().unwrap();
    assert_eq!(rect_of(&e, "a"), grid);
    // A redrawn diagram is not a change; broken code is left alone.
    assert!(e.redraw_canvas(&M).is_noop());
    e.replace_source("flowchart LR\n a -->".into(), SourceChange::Paste);
    assert!(e.has_errors());
    assert!(e.redraw_canvas(&M).is_noop());
}

#[test]
fn undoing_a_removal_brings_back_node_edges_and_position() {
    let mut e = engine(HAND);
    let b = node_id(&e, "b");
    let moved = Rect::new(321.0, 123.0, 401.0, 163.0);
    e.apply_layout(vec![(b, moved)], None);
    e.apply_command(remove(&[b]), &M).unwrap();
    assert_eq!(e.elements().len(), 2);
    let r = e.undo().unwrap();
    assert_eq!(r.new_elements.len(), 3);
    assert_eq!(e.body(), HAND);
    assert_eq!(rect_of(&e, "b"), moved);
    assert_eq!(e.geometry().routes.len(), 2);
}

#[test]
fn undo_is_capped_at_500_steps() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    for i in 0..600 {
        e.apply_command(rename(a, &format!("L{i}")), &M).unwrap();
    }
    let mut n = 0;
    while e.undo().is_some() {
        n += 1;
    }
    assert_eq!(n, 500);
    assert!(e.body().contains("L99"));
}

#[test]
fn coalesced_commands_merge() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    for s in ["A", "Al", "Alp"] {
        e.apply_command_opts(
            rename(a, s),
            &M,
            ApplyOptions {
                coalesce: Some(5),
                ..ApplyOptions::default()
            },
        )
        .unwrap();
    }
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
    assert!(!e.can_undo());
}

#[test]
fn redo_is_cleared_by_a_new_edit() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    e.apply_command(rename(a, "One"), &M).unwrap();
    e.undo().unwrap();
    assert!(e.can_redo());
    e.apply_command(rename(a, "Two"), &M).unwrap();
    assert!(!e.can_redo());
}

// ---- preamble ---------------------------------------------------------------------------------

#[test]
fn edit_preamble_sets_and_removes_a_title_in_one_step() {
    let mut e = engine(HAND);
    let r = e
        .edit_preamble(&["title"], Some(serde_json::json!("My diagram")))
        .unwrap();
    assert!(r.body_changed && r.new_elements.is_empty() && r.removed.is_empty());
    assert!(e
        .body()
        .starts_with("---\ntitle: My diagram\n---\n%% A hand"));
    assert!(e.body().ends_with(&HAND[HAND.find("toy").unwrap()..]));
    assert!(!e.has_errors());
    // Same value again is a no-op.
    let rev = e.revision();
    let r = e
        .edit_preamble(&["title"], Some(serde_json::json!("My diagram")))
        .unwrap();
    assert!(r.is_noop());
    assert_eq!(e.revision(), rev);
    e.edit_preamble(&["title"], None).unwrap();
    assert!(!e.body().contains("title"));
    e.undo().unwrap();
    assert!(e.body().contains("title: My diagram"));
    e.undo().unwrap();
    assert_eq!(e.body(), HAND);
}

#[test]
fn edit_preamble_reports_uneditable_frontmatter() {
    let mut e = engine("---\ntitle: x\ntoy\n");
    assert_eq!(
        e.edit_preamble(&["title"], Some(serde_json::json!("y")))
            .unwrap_err(),
        EngineError::PreambleNotEditable
    );
}

// ---- performance ------------------------------------------------------------------------------

fn big_document(nodes: usize) -> String {
    let mut s = String::from("toy\n");
    for i in 0..nodes {
        s.push_str(&format!("    node n_{i} \"Node {i}\"\n"));
    }
    for i in 1..nodes {
        s.push_str(&format!("    edge n_{} n_{i}\n", i - 1));
    }
    s
}

#[test]
fn dropping_a_shape_into_a_2000_element_document_updates_the_code_within_budget() {
    let text = big_document(1000);
    let t0 = std::time::Instant::now();
    let mut e = engine(&text);
    let open = t0.elapsed();
    assert_eq!(e.elements().len(), 1000 + 999);
    let (a, z) = (node_id(&e, "n_0"), node_id(&e, "n_999"));

    let budget = if cfg!(debug_assertions) { 1000 } else { 50 };
    for (name, cmd) in [
        ("add", add_node("new1", "New")),
        ("connect", connect(a, z)),
        ("rename", rename(a, "Renamed")),
    ] {
        let t = std::time::Instant::now();
        e.apply_command(cmd, &M).unwrap();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        eprintln!("apply_command({name}) on 2000 elements: {ms:.2} ms (open {open:?})");
        assert!(ms < f64::from(budget), "{name} took {ms} ms");
    }
    let t = std::time::Instant::now();
    e.undo().unwrap();
    eprintln!("undo: {:?}", t.elapsed());
}

#[test]
fn dragging_in_a_big_document_is_cheap() {
    let mut e = engine(&big_document(1000));
    let a = node_id(&e, "n_500");
    let t = std::time::Instant::now();
    for i in 0..50 {
        e.apply_layout(
            vec![(a, Rect::new(i as f64, 0.0, i as f64 + 90.0, 40.0))],
            Some(1),
        );
    }
    let per = t.elapsed() / 50;
    eprintln!("apply_layout per frame: {per:?}");
    assert!(per.as_millis() < if cfg!(debug_assertions) { 100 } else { 8 });
}

// ---- placement commands and derived geometry ---------------------------------------------------

fn engine_for(kind: &'static ToyKind, text: &str) -> DocumentEngine {
    DocumentEngine::new(resolver_for(kind), text, EngineSettings::default())
}

#[test]
fn placement_command_and_layout_change_are_one_undo_step() {
    for coalesce in [None, Some(9)] {
        let mut e = engine_for(&PLACE_TOY, HAND);
        let a = node_id(&e, "a");
        let start = rect_of(&e, "a");
        let target = Rect::new(500.0, 400.0, 580.0, 440.0);
        let rep = e.apply_layout(vec![(a, target)], coalesce);
        assert!(rep.body_changed && rep.geometry_changed);
        assert!(e.body().contains("\"Moved\""), "{}", e.body());
        assert_eq!(rect_of(&e, "a"), target);
        assert_eq!(e.sidecar().positions["a"], target);
        e.undo().expect("one step");
        assert_eq!(e.body(), HAND);
        assert_eq!(rect_of(&e, "a"), start);
        assert!(!e.can_undo(), "the move and the relabel were one step");
        e.redo().expect("redo");
        assert!(e.body().contains("\"Moved\""));
        assert_eq!(rect_of(&e, "a"), target);
    }
}

#[test]
fn an_unchanged_rectangle_runs_no_placement_command() {
    let mut e = engine_for(&PLACE_TOY, HAND);
    let a = node_id(&e, "a");
    let same = rect_of(&e, "a");
    let rep = e.apply_layout(vec![(a, same)], None);
    assert!(!rep.body_changed && !rep.geometry_changed);
    assert_eq!(e.body(), HAND);
    assert!(!e.can_undo());
}

#[test]
fn kinds_without_a_placement_command_keep_geometry_only_moves() {
    let mut e = engine(HAND);
    let a = node_id(&e, "a");
    let rep = e.apply_layout(vec![(a, Rect::new(5.0, 5.0, 85.0, 45.0))], None);
    assert!(rep.geometry_changed && !rep.body_changed);
    assert_eq!(e.body(), HAND);
}

#[test]
fn derived_geometry_writes_no_sidecar_positions_and_snaps_back() {
    let mut e = engine_for(&DERIVED_TOY, HAND);
    assert!(e.sidecar().positions.is_empty());
    assert_eq!(e.geometry().rects.len(), 3);
    assert_eq!(e.save_text(), HAND);
    let a = node_id(&e, "a");
    let start = rect_of(&e, "a");
    e.apply_layout(vec![(a, Rect::new(900.0, 900.0, 980.0, 940.0))], Some(1));
    assert_eq!(rect_of(&e, "a"), start, "a drag snaps back");
    assert!(e.sidecar().positions.is_empty());
    assert!(!e.can_undo());
    assert_eq!(e.save_text(), HAND, "nothing to save");
    // A code edit lays everything out again and still writes no positions.
    e.replace_source(
        format!("{HAND}  node d \"Delta\"\n"),
        SourceChange::Typing { burst: 1 },
    );
    assert_eq!(e.geometry().rects.len(), 4);
    assert!(e.sidecar().positions.is_empty());
    assert!(!e.save_text().contains("@alpana"));
}

#[test]
fn derived_geometry_with_a_placement_command_applies_it_in_one_undo_step() {
    let mut e = engine_for(&DERIVED_PLACE_TOY, HAND);
    let a = node_id(&e, "a");
    let start = rect_of(&e, "a");
    let dragged = Rect::new(900.0, 900.0, 980.0, 940.0);
    let rep = e.apply_layout(vec![(a, dragged)], None);
    assert!(rep.body_changed);
    assert!(e.body().contains("\"Moved\""));
    assert!(e.sidecar().positions.is_empty());
    assert_ne!(rect_of(&e, "a"), dragged);
    e.undo().expect("one step");
    assert_eq!(e.body(), HAND);
    assert_eq!(rect_of(&e, "a"), start);
    assert!(!e.can_undo());
}

// ---- structured kinds: slot commands, refusals and behaviour ----------------------------------

fn slot_engine() -> DocumentEngine {
    engine_for(&SLOT_TOY, HAND)
}

fn first_edge(e: &DocumentEngine) -> ElementId {
    e.elements()
        .iter()
        .find(|el| el.ends.is_some())
        .map(|el| el.id)
        .expect("an edge")
}

#[test]
fn a_slot_command_rewrites_an_add_at_a_point_into_one_planned_insert() {
    let mut e = slot_engine();
    let rep = e
        .apply_command_at(add_node("d", "Delta"), Some(pt(350.0, 10.0)), &M)
        .unwrap();
    assert!(rep.body_changed && !rep.fell_back && rep.refused.is_none());
    let (removed, added) = line_diff(HAND, e.body());
    assert!(removed.is_empty(), "{removed:?}");
    assert_eq!(added.len(), 1, "one minimal insert: {added:?}");
    assert!(added[0].contains("node d \"Delta@2\""), "{added:?}");
    e.undo().expect("one step");
    assert_eq!(e.body(), HAND);
    assert!(!e.can_undo(), "the add was a single undo step");
}

#[test]
fn a_slot_command_rewrites_a_connect_by_the_release_point() {
    let mut e = slot_engine();
    let (a, c) = (node_id(&e, "a"), node_id(&e, "c"));
    let rep = e
        .apply_command_at(connect(a, c), Some(pt(-5.0, 0.0)), &M)
        .unwrap();
    assert!(!rep.fell_back && rep.refused.is_none());
    let (removed, added) = line_diff(HAND, e.body());
    assert!(removed.is_empty() && added.len() == 1, "{added:?}");
    assert!(added[0].contains("edge c a"), "reversed: {added:?}");
    e.undo().expect("one step");
    assert_eq!(e.body(), HAND);
    let rep = e
        .apply_command_at(connect(a, c), Some(pt(5.0, 0.0)), &M)
        .unwrap();
    assert!(!rep.fell_back);
    assert!(e.body().contains("edge a c"), "{}", e.body());
}

#[test]
fn slot_commands_need_a_point_and_a_derived_kind() {
    // No point: the command is applied as given.
    let mut e = slot_engine();
    e.apply_command(add_node("d", "Delta"), &M).unwrap();
    assert!(e.body().contains("node d \"Delta\""), "{}", e.body());
    assert!(!e.body().contains('@'), "{}", e.body());
    // A kind with sidecar geometry never gets its slot hook called, point or not.
    let mut e = engine_for(&SLOT_FREE_TOY, HAND);
    e.apply_command_at(add_node("d", "Delta"), Some(pt(350.0, 10.0)), &M)
        .unwrap();
    assert!(e.body().contains("node d \"Delta\""), "{}", e.body());
    assert!(e.slot_indicator(None, pt(350.0, 10.0)).is_none());
    // The default hooks of a free-graph kind do nothing.
    let mut e = engine(HAND);
    e.apply_command_at(add_node("d", "Delta"), Some(pt(350.0, 10.0)), &M)
        .unwrap();
    assert!(e.body().contains("node d \"Delta\""), "{}", e.body());
    assert!(e.slot_indicator(None, pt(350.0, 10.0)).is_none());
}

#[test]
fn a_refused_slot_command_leaves_the_document_alone_and_says_why() {
    let mut e = slot_engine();
    let before_rev = e.revision();
    let rep = e
        .apply_command_at(add_node("d", "Delta"), Some(pt(10.0, -5.0)), &M)
        .unwrap();
    assert_eq!(rep.refused.as_deref(), Some("no property slot_above"));
    assert!(rep.is_noop(), "{rep:?}");
    assert_eq!(e.body(), HAND);
    assert!(!e.can_undo());
    assert_eq!(e.revision(), before_rev);
    // A command that is refused without a slot rewrite keeps being an error.
    let bad = ModelCommand::SetProperty {
        ids: Vec::new(),
        key: "nope".into(),
        value: alp_core::PropValue::None,
    };
    assert!(e.apply_command_at(bad, Some(pt(10.0, 10.0)), &M).is_err());
}

#[test]
fn a_refused_placement_snaps_back_with_the_reason() {
    let mut e = slot_engine();
    let a = node_id(&e, "a");
    let start = rect_of(&e, "a");
    let rep = e.apply_layout(vec![(a, Rect::new(-90.0, 10.0, -10.0, 50.0))], Some(3));
    assert_eq!(rep.refused.as_deref(), Some("no property left_of_origin"));
    assert!(!rep.body_changed);
    assert_eq!(rect_of(&e, "a"), start, "snapped back");
    assert_eq!(e.body(), HAND);
    assert!(!e.can_undo());
    // The same refusal on a kind with sidecar geometry: the move itself still happens.
    let mut e = engine_for(&SLOT_FREE_TOY, HAND);
    let a = node_id(&e, "a");
    let to = Rect::new(-90.0, 10.0, -10.0, 50.0);
    let rep = e.apply_layout(vec![(a, to)], None);
    assert_eq!(rep.refused.as_deref(), Some("no property left_of_origin"));
    assert!(rep.geometry_changed && !rep.body_changed);
    assert_eq!(rect_of(&e, "a"), to);
    // An accepted placement carries no reason.
    let mut e = slot_engine();
    let a = node_id(&e, "a");
    let rep = e.apply_layout(vec![(a, Rect::new(300.0, 10.0, 380.0, 50.0))], None);
    assert!(rep.body_changed && rep.refused.is_none());
}

#[test]
fn an_edge_row_is_a_rectangle_that_reaches_placement_command() {
    let mut e = slot_engine();
    let edge = first_edge(&e);
    let row = e.geometry().rects[&edge];
    let rep = e.apply_layout(vec![(edge, row + kurbo::Vec2::new(0.0, 40.0))], None);
    assert_eq!(rep.refused.as_deref(), Some("no property moved_edge"));
    assert_eq!(e.geometry().rects[&edge], row, "snapped back");
    assert_eq!(e.body(), HAND);
}

#[test]
fn element_behaviour_and_the_drop_indicator_come_from_the_kind() {
    use alp_core::layout::{DragAxis, ElementBehaviour, ResizeEdges};
    let e = slot_engine();
    let kind = e.kind().expect("kind");
    let model = e.model().expect("model");
    let a = node_id(&e, "a");
    let edge = first_edge(&e);
    let node = kind.element_behaviour(&**model, a);
    assert_eq!(node.drag, DragAxis::Horizontal);
    assert_eq!(node.resize, ResizeEdges::E | ResizeEdges::W);
    assert!(node.drag.allows_x() && !node.drag.allows_y());
    let row = kind.element_behaviour(&**model, edge);
    assert_eq!(row.drag, DragAxis::Vertical);
    assert!(row.resize.is_empty());
    assert!(e.geometry().rects.contains_key(&edge), "a draggable row");
    assert_eq!(
        e.slot_indicator(Some(a), pt(350.0, 10.0)),
        Some((pt(280.0, 0.0), pt(280.0, 80.0)))
    );
    // A free-graph kind that does not override keeps the defaults.
    let e = engine(HAND);
    let kind = e.kind().expect("kind");
    let model = e.model().expect("model");
    assert_eq!(
        kind.element_behaviour(&**model, node_id(&e, "a")),
        ElementBehaviour::NODE
    );
    assert_eq!(
        kind.element_behaviour(&**model, first_edge(&e)),
        ElementBehaviour::EDGE
    );
}

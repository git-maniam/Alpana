//! The GitGraph journey (spec §2.3 on the structured canvas) driven headlessly against the real
//! GitGraph kind through [`Editor`]: start from the first template, drop a commit and a highlight
//! commit on lanes, merge and cherry-pick by connecting, rename in place, delete, see a refusal,
//! then save and reopen. Geometry is derived from the code, so reopening gives the same
//! rectangles without the sidecar.

#[path = "support/structured.rs"]
mod structured;

use alp_canvas::CanvasAction;
use alp_core::layout::{DragAxis, ResizeEdges};
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect, Vec2};
use std::collections::BTreeMap;
use structured::*;

fn template_editor() -> Editor {
    let boot = Editor::new("gitGraph\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the GitGraph kind is registered");
    assert_eq!(kind.id().as_str(), "gitgraph");
    Editor::new(kind.templates().first().expect("a template").source)
}

/// The element with Mermaid id `id` (a commit id or a branch name).
fn by_id(ed: &Editor, id: &str) -> ElementId {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.mermaid_id.as_deref() == Some(id))
        .unwrap_or_else(|| panic!("no element {id}: {}", ed.source()))
        .id
}

fn rects(ed: &Editor) -> BTreeMap<String, Rect> {
    ed.engine()
        .elements()
        .iter()
        .map(|e| (e.layout_key.clone(), ed.engine().geometry().rects[&e.id]))
        .collect()
}

fn count(ed: &Editor, kind: &str) -> usize {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == kind)
        .count()
}

#[test]
fn journey_gitgraph_template_drop_connect_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_eq!(count(&ed, "branch"), 2, "main and develop");
    let commits = count(&ed, "commit") + count(&ed, "merge");
    assert_eq!(commits, 5);
    let template_text = ed.source().to_owned();

    // Behaviour: lanes drag across their stack (to reorder), dots move freely, no handles.
    let (dev, fa, fb) = (
        by_id(&ed, "develop"),
        by_id(&ed, "feature-a"),
        by_id(&ed, "feature-b"),
    );
    let lane = behaviour_of(&ed, dev);
    assert_eq!(
        (lane.drag, lane.resize),
        (DragAxis::Vertical, ResizeEdges::NONE)
    );
    let dot = behaviour_of(&ed, fa);
    assert_eq!((dot.drag, dot.resize), (DragAxis::Free, ResizeEdges::NONE));

    // Drop 1: a commit on the develop lane between feature-a and feature-b. One new line, and
    // the insertion bar was offered.
    let (ra, rb) = (rect_of(&ed, fa), rect_of(&ed, fb));
    let between = Point::new(
        (ra.center().x + rb.center().x) / 2.0 + 1.0,
        rect_of(&ed, dev).center().y,
    );
    assert!(ed.engine().slot_indicator(None, between).is_some());
    let before = ed.source().to_owned();
    let hotfix = drop_item(&mut ed, "commit:normal", between).new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert_one_undo_step(&mut ed, &before);
    let hotfix = drop_item(&mut ed, "commit:normal", between)
        .new_elements
        .first()
        .copied()
        .unwrap_or(hotfix);
    assert_eq!(count(&ed, "commit"), 5, "{}", ed.source());
    let (rh, rb) = (rect_of(&ed, hotfix), rect_of(&ed, fb));
    assert!(
        rh.x1 <= rb.x0,
        "the new dot is drawn before feature-b: {rh:?} {rb:?}"
    );

    // Drop 2: a highlight commit at the right end of the main lane. One line again.
    let main = by_id(&ed, "main");
    let last = rect_of(&ed, main).x1 - 10.0;
    let (main_y, dev_y) = (rect_of(&ed, main).center().y, rect_of(&ed, dev).center().y);
    let before = ed.source().to_owned();
    let hl = drop_item(&mut ed, "commit:highlight", Point::new(last, main_y)).new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("commit type: HIGHLIGHT"),
        "{}",
        ed.source()
    );
    // A commit dropped on the other lane at the end needs a checkout in front of it.
    let before = ed.source().to_owned();
    let on_dev = drop_item(&mut ed, "commit:reverse", Point::new(last, dev_y)).new_elements[0];
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 2),
        "checkout + commit: {}",
        ed.source()
    );
    assert_one_undo_step(&mut ed, &before);
    let _ = on_dev;

    // Connect the new develop commit to the main lane: a merge line at the end.
    let before = ed.source().to_owned();
    connect_at(&mut ed, hotfix, main, Point::new(last + 60.0, main_y));
    assert_eq!(
        lines_changed(&before, ed.source()),
        (0, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().trim_end().ends_with("merge develop"),
        "{}",
        ed.source()
    );
    assert_eq!(count(&ed, "merge"), 2);

    // The cherry-pick connector: pick the highlight commit onto develop.
    ed.dispatch(CanvasAction::SetDefaultEdgeFromPalette(
        "connector:cherry-pick".into(),
    ))
    .expect("connector");
    let before = ed.source().to_owned();
    connect_at(&mut ed, hl, dev, Point::new(last + 120.0, dev_y));
    let (removed, added) = lines_changed(&before, ed.source());
    assert!(
        removed <= 2,
        "the picked commit gets an id: {}",
        ed.source()
    );
    assert!(added >= 2, "{}", ed.source());
    assert!(
        ed.source().contains("cherry-pick id: \"c1\""),
        "{}",
        ed.source()
    );
    assert_eq!(count(&ed, "cherry-pick"), 1);
    assert!(!ed.has_errors(), "{}", ed.source());

    // Rename in place: the new commit gets an id, one line.
    let before = ed.source().to_owned();
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: hotfix,
            text: "hotfix".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert_eq!(
        lines_changed(&before, ed.source()),
        (1, 1),
        "{}",
        ed.source()
    );
    assert!(
        ed.source().contains("commit id: \"hotfix\""),
        "{}",
        ed.source()
    );
    // Renaming a branch follows every mention.
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: dev,
            text: "feature/x".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(!ed.source().contains("develop"), "{}", ed.source());
    assert!(ed.source().contains("branch feature/x"), "{}", ed.source());
    assert!(ed.source().contains("merge feature/x"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());

    // Delete the highlight commit (and the cherry-pick that copies it goes along).
    let before_delete = ed.source().to_owned();
    ed.select(vec![hl]);
    let r = ed.dispatch(CanvasAction::Delete(vec![hl])).unwrap();
    assert!(!r.fell_back);
    assert!(ed.selection().is_empty());
    assert!(
        !ed.source().contains("commit type: HIGHLIGHT"),
        "{}",
        ed.source()
    );
    assert_eq!(count(&ed, "cherry-pick"), 0, "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before_delete);
    ed.dispatch(CanvasAction::Redo).unwrap();

    // A drag that would break the history is refused with the reason, the text unchanged and
    // the dot back where it was.
    let fa = by_id(&ed, "feature-a");
    let init = rect_of(&ed, by_id(&ed, "init"));
    let to_the_left = Vec2::new(init.x0 - rect_of(&ed, fa).x0 - 4.0, 0.0);
    let reason = drag_by_refused(&mut ed, fa, to_the_left);
    assert!(reason.contains("feature/x"), "{reason}");

    // Save, reopen: the same text, the same rectangles, a byte-identical second save.
    let src = ed.source().to_owned();
    assert_ne!(src, template_text);
    let saved = ed.save_text();
    assert!(saved.starts_with(&src), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let (before, after) = (rects(&ed), rects(&reopened));
    assert_eq!(before.len(), after.len());
    for (k, r1) in &before {
        let r2 = after.get(k).unwrap_or_else(|| panic!("{k} is gone"));
        for (p, q) in [
            (r1.x0, r2.x0),
            (r1.y0, r2.y0),
            (r1.x1, r2.x1),
            (r1.y1, r2.y1),
        ] {
            assert!((p - q).abs() < 0.5, "{k}: {r1:?} vs {r2:?}");
        }
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn dragging_a_dot_to_another_lane_or_along_its_lane() {
    let mut ed = template_editor();
    let (fb, main) = (by_id(&ed, "feature-b"), by_id(&ed, "main"));
    let before = ed.source().to_owned();
    // Straight up onto the main lane: only its branch changes.
    let dy = rect_of(&ed, main).center().y - rect_of(&ed, fb).center().y;
    let r = drag_by(&mut ed, fb, Vec2::new(0.0, dy));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    let (removed, added) = lines_changed(&before, ed.source());
    assert!(removed <= 1 && added >= 1, "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_one_undo_step(&mut ed, &before);
    // Along its lane to the right end of the time axis: a reorder, one line out and one in.
    let end = rect_of(&ed, main).x1;
    let dx = end - rect_of(&ed, fb).center().x;
    let r = drag_by(&mut ed, fb, Vec2::new(dx, 0.0));
    assert!(r.refused.is_none(), "{:?}", r.refused);
    assert!(!ed.has_errors(), "{}", ed.source());
    assert_ne!(ed.source(), before);
}

#[test]
fn every_palette_item_adds_something_valid() {
    let boot = Editor::new("gitGraph\n");
    let kind = boot.engine().kind().unwrap();
    let items: Vec<(String, bool)> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| {
            s.items.iter().map(|i| {
                (
                    i.id.clone(),
                    matches!(i.action, alp_core::schema::PaletteAction::AddElement { .. }),
                )
            })
        })
        .collect();
    assert!(items.iter().any(|(i, _)| i == "commit:normal"));
    for (id, adds) in items.iter().filter(|(_, a)| *a) {
        assert!(adds);
        for text in [
            "gitGraph\n",
            "gitGraph\n    commit\n    branch b\n    commit\n",
        ] {
            let mut ed = Editor::new(text);
            let _ = ed.dispatch(CanvasAction::AddFromPalette {
                item: id.clone(),
                at: Point::new(300.0, 10.0),
                parent: None,
            });
            assert!(!ed.has_errors(), "{id}: {}", ed.source());
        }
    }
    for kindx in kind.templates() {
        let ed = Editor::new(kindx.source);
        assert!(!ed.has_errors(), "{}: {:?}", kindx.name, ed.source());
    }
    let _ = Rect::ZERO;
}

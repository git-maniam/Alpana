//! The Requirement journey (spec §2.3 applied to Requirement diagrams) driven headlessly against
//! the real Requirement kind through [`Editor`]: start from the first template, draw, connect,
//! edit in place, delete, save and reopen.

use alp_canvas::CanvasAction;
use alp_core::ElementId;
use alp_ui::editor::Editor;
use kurbo::{Point, Rect};

/// An editor on the first Requirement template.
fn template_editor() -> Editor {
    let boot = Editor::new("requirementDiagram\n");
    let kind = boot
        .engine()
        .kind()
        .expect("the Requirement kind is registered");
    assert_eq!(kind.id().as_str(), "requirement");
    let template = kind
        .templates()
        .first()
        .expect("Requirement has a template");
    Editor::new(template.source)
}

fn nodes(ed: &Editor) -> Vec<(ElementId, String, Rect)> {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.kind.0 == "requirement" || e.kind.0 == "element")
        .map(|e| {
            let name = e.mermaid_id.clone().unwrap_or_default();
            (e.id, name, ed.engine().geometry().rects[&e.id])
        })
        .collect()
}

fn relations(ed: &Editor) -> usize {
    ed.engine()
        .elements()
        .iter()
        .filter(|e| e.ends.is_some())
        .count()
}

fn add(ed: &mut Editor, item: &str, at: (f64, f64)) -> ElementId {
    let r = ed
        .dispatch(CanvasAction::AddFromPalette {
            item: item.into(),
            at: Point::new(at.0, at.1),
            parent: None,
        })
        .unwrap_or_else(|e| panic!("add {item}: {e:?}"));
    assert_eq!(r.new_elements.len(), 1, "one element per palette drop");
    assert!(!r.fell_back, "{item} is a minimal edit, not a regeneration");
    r.new_elements[0]
}

fn name_of(ed: &Editor, id: ElementId) -> String {
    ed.engine()
        .elements()
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.mermaid_id.clone())
        .expect("an element with a Mermaid id")
}

#[test]
fn journey_requirement_template_draw_connect_edit_delete_save_reopen() {
    let mut ed = template_editor();
    assert!(!ed.has_errors(), "{:?}", ed.source());
    let start = nodes(&ed).len();
    let rels = relations(&ed);
    assert!(
        start >= 3 && rels >= 2,
        "the template has blocks and relations"
    );
    let template_text = ed.source().to_owned();

    // Two palette drops land where they were dropped and do not overlap.
    let a = add(&mut ed, "req:functional", (900.0, 0.0));
    let b = add(&mut ed, "element:plain", (900.0, 300.0));
    assert_eq!(nodes(&ed).len(), start + 2);
    let src = ed.source().to_owned();
    assert!(
        src.starts_with(template_text.trim_end()),
        "existing lines are untouched:\n{src}"
    );
    assert!(src.contains("functionalRequirement req1 {"), "{src}");
    assert!(
        src.contains("element elem1 {") && src.contains("type: component"),
        "{src}"
    );
    assert!(!ed.has_errors(), "{src}");
    let ra = ed.engine().geometry().rects[&a];
    let rb = ed.engine().geometry().rects[&b];
    assert!(
        ra.x1 <= rb.x0 || rb.x1 <= ra.x0 || ra.y1 <= rb.y0 || rb.y1 <= ra.y0,
        "{ra:?} {rb:?}"
    );

    // Connect them: one more relation, one more line.
    let lines_before = ed.source().lines().count();
    let r = ed
        .dispatch(CanvasAction::Connect {
            from: b,
            to: a,
            at: kurbo::Point::ZERO,
        })
        .expect("connect");
    assert_eq!(r.new_elements.len(), 1, "one relation");
    assert!(!r.fell_back, "connect is a minimal edit");
    assert_eq!(relations(&ed), rels + 1);
    let (na, nb) = (name_of(&ed, a), name_of(&ed, b));
    let src = ed.source().to_owned();
    assert!(src.contains(&format!("{nb} - traces -> {na}")), "{src}");
    assert_eq!(ed.source().lines().count(), lines_before + 1, "{src}");

    // Edit the relation's word and a block's name in place.
    let rel = r.new_elements[0];
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: rel,
            text: "verifies".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains(&format!("{nb} - verifies -> {na}")),
        "{}",
        ed.source()
    );
    let r = ed
        .dispatch(CanvasAction::EditLabel {
            id: a,
            text: "login_req".into(),
        })
        .unwrap();
    assert!(!r.fell_back);
    assert!(
        ed.source().contains("functionalRequirement login_req {"),
        "{}",
        ed.source()
    );
    assert!(
        ed.source()
            .contains(&format!("{nb} - verifies -> login_req")),
        "{}",
        ed.source()
    );
    assert!(!ed.has_errors(), "{}", ed.source());

    // Delete the first drop: its relation goes with it, nothing else changes.
    ed.select(vec![a]);
    let r = ed.dispatch(CanvasAction::Delete(vec![a])).unwrap();
    assert!(!r.fell_back, "delete is a minimal edit");
    assert!(ed.selection().is_empty());
    assert_eq!(nodes(&ed).len(), start + 1);
    assert_eq!(relations(&ed), rels);
    assert!(!ed.source().contains("login_req"), "{}", ed.source());
    assert!(!ed.has_errors(), "{}", ed.source());

    // Undo brings it back, redo removes it again.
    ed.dispatch(CanvasAction::Undo).unwrap();
    assert_eq!(nodes(&ed).len(), start + 2);
    ed.dispatch(CanvasAction::Redo).unwrap();
    assert_eq!(nodes(&ed).len(), start + 1);

    // Save, reopen: same text, same rectangles, and a second save is byte identical.
    let src = ed.source().to_owned();
    let saved = ed.save_text();
    assert!(saved.contains("%% @alpana"), "{saved}");
    let reopened = Editor::new(&saved);
    assert_eq!(reopened.source(), src);
    let mut before = nodes(&ed);
    let mut after = nodes(&reopened);
    before.sort_by(|x, y| x.1.cmp(&y.1));
    after.sort_by(|x, y| x.1.cmp(&y.1));
    assert_eq!(before.len(), after.len());
    for ((_, n1, r1), (_, n2, r2)) in before.iter().zip(&after) {
        assert_eq!(n1, n2);
        for (p, q) in [
            (r1.x0, r2.x0),
            (r1.y0, r2.y0),
            (r1.x1, r2.x1),
            (r1.y1, r2.y1),
        ] {
            assert!((p - q).abs() < 0.5, "{n1}: {r1:?} vs {r2:?}");
        }
    }
    assert_eq!(reopened.save_text(), saved, "re-save is byte identical");
}

#[test]
fn every_palette_item_adds_something_valid() {
    let boot = Editor::new("requirementDiagram\n");
    let kind = boot.engine().kind().unwrap();
    let ids: Vec<String> = kind
        .palette()
        .sections
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.id.clone()))
        .collect();
    assert!(ids.iter().any(|i| i == "element:plain") && ids.iter().any(|i| i == "req:requirement"));
    for item in kind.palette().sections.iter().flat_map(|s| &s.items) {
        assert!(
            kind.icon_scene(&item.icon_shape)
                .is_some_and(|s| !s.is_empty()),
            "{}: icon",
            item.id
        );
    }
    for id in ids.iter().filter(|i| !i.starts_with("rel:")) {
        let mut ed = Editor::new("requirementDiagram\n");
        add(&mut ed, id, (0.0, 0.0));
        assert!(!ed.has_errors(), "{id}: {}", ed.source());
    }
}

//! Canvas-only styles and the preset live in the layout block: they never touch the Mermaid text,
//! undo and redo, survive a save and reopen, and follow their element through a code edit.

use alp_core::{ElementId, ModelCommand, PropValue};
use alp_render::text::ApproxMeasurer;
use alp_sync::{DocumentEngine, EngineSettings};

const DOC: &str =
    "architecture-beta\n    service a(cloud)[A]\n    service b(server)[B]\n    a:R -- L:b\n";
const M: ApproxMeasurer = ApproxMeasurer;

fn id_of(e: &DocumentEngine, mermaid_id: &str) -> ElementId {
    e.elements()
        .iter()
        .find(|x| x.mermaid_id.as_deref() == Some(mermaid_id))
        .unwrap()
        .id
}

fn edge(e: &DocumentEngine) -> ElementId {
    e.elements().iter().find(|x| x.ends.is_some()).unwrap().id
}

#[test]
fn style_changes_touch_only_the_layout_block() {
    let mut e = DocumentEngine::from_registry(DOC, EngineSettings::default());
    let body = e.body().to_owned();
    let id = edge(&e);
    e.set_style(id, "line", Some("dotted"), None);
    e.set_style(id, "curve", Some("curved"), None);
    assert_eq!(e.body(), body, "the Mermaid text is untouched");
    assert_eq!(e.styles()["a\u{2192}b#0"]["line"], "dotted");
    let saved = e.save_text();
    assert!(
        saved.starts_with(&body),
        "the saved text starts with the unchanged body"
    );
    assert!(
        saved.contains("%% @alpana v1"),
        "the style travels in the block"
    );
    // Reopen: the same styles come back.
    let again = DocumentEngine::from_registry(&saved, EngineSettings::default());
    assert_eq!(again.styles(), e.styles());
    assert_eq!(
        again.save_text(),
        saved,
        "an unchanged reopen saves byte-identical"
    );
}

#[test]
fn undo_and_redo_restore_styles_and_preset() {
    let mut e = DocumentEngine::from_registry(DOC, EngineSettings::default());
    let id = edge(&e);
    e.set_style(id, "line", Some("dashed"), None);
    e.set_preset(Some("aws"));
    assert_eq!(e.preset(), Some("aws"));
    e.undo();
    assert_eq!(e.preset(), None);
    assert!(e.styles().contains_key("a\u{2192}b#0"));
    e.undo();
    assert!(e.styles().is_empty());
    e.redo();
    e.redo();
    assert_eq!(
        (e.preset(), e.styles()["a\u{2192}b#0"]["line"].as_str()),
        (Some("aws"), "dashed")
    );
}

#[test]
fn clearing_the_last_property_removes_the_entry_and_unknown_ids_are_ignored() {
    let mut e = DocumentEngine::from_registry(DOC, EngineSettings::default());
    let id = edge(&e);
    e.set_style(id, "line", Some("dotted"), None);
    e.set_style(id, "line", None, None);
    assert!(e.styles().is_empty());
    e.set_style(ElementId(9999), "line", Some("dotted"), None);
    assert!(e.styles().is_empty());
}

#[test]
fn styles_follow_their_element_through_code_edits() {
    let mut e = DocumentEngine::from_registry(DOC, EngineSettings::default());
    let id = edge(&e);
    e.set_style(id, "line", Some("dotted"), None);
    let a = id_of(&e, "a");
    // Renaming the label keeps the edge key; the style stays.
    let cmd = ModelCommand::SetProperty {
        ids: vec![a],
        key: "label".into(),
        value: PropValue::Str("Alpha".into()),
    };
    e.apply_command(cmd, &M).unwrap();
    assert_eq!(e.styles()["a\u{2192}b#0"]["line"], "dotted");
    // Removing the node removes its edge and drops the orphaned style from the saved block.
    let cmd = ModelCommand::RemoveElements {
        ids: vec![a],
        keep_children: false,
    };
    e.apply_command(cmd, &M).unwrap();
    assert!(
        e.styles().is_empty(),
        "the orphaned style is dropped: {:?}",
        e.styles()
    );
}

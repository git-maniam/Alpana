//! Foreign shapes in a Mermaid diagram (ADR-0028): shapes of another kind live in the layout
//! block, so the Mermaid text stays byte-identical and valid.

use alp_core::{is_foreign_id, ElementId};
use alp_sync::{DocumentEngine, EngineSettings};
use kurbo::Rect;

const SRC: &str = "flowchart TD\n    A[Start] --> B[End]\n";

fn engine(text: &str) -> DocumentEngine {
    DocumentEngine::from_registry(text, EngineSettings::default())
}

fn id_of(e: &DocumentEngine, name: &str) -> ElementId {
    e.elements()
        .iter()
        .find(|r| r.mermaid_id.as_deref() == Some(name))
        .unwrap()
        .id
}

fn add_actor(e: &mut DocumentEngine) -> ElementId {
    e.add_foreign(
        "sequence",
        "part:actor",
        "Alice",
        Rect::new(10.0, 20.0, 90.0, 80.0),
    )
    .expect("added")
}

#[test]
fn adding_leaves_the_body_byte_identical_and_valid() {
    let mut e = engine(SRC);
    let before = e.elements().len();
    let id = add_actor(&mut e);
    assert!(is_foreign_id(id));
    assert_eq!(e.body(), SRC);
    assert!(!e.has_errors());
    assert_eq!(e.elements().len(), before);
    assert!(e.has_foreign());
    assert_eq!(e.foreign_shape(id).unwrap().name, "Actor");
}

#[test]
fn it_survives_save_and_reopen_and_resave_is_byte_identical() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    let a = id_of(&e, "A");
    let link = e.add_foreign_link(a, id, Some("calls"), &[]).expect("link");
    assert!(is_foreign_id(link));
    let saved = e.save_text();
    assert!(saved.starts_with(SRC));
    let mut e2 = engine(&saved);
    assert_eq!(e2.foreign().len(), 1);
    assert_eq!(e2.foreign()[0].1.label, "Alice");
    assert_eq!(e2.foreign_links().len(), 1);
    e2.mark_saved();
    assert_eq!(e2.save_text(), saved);
    assert!(!e2.dirty());
}

#[test]
fn delete_clears_the_flag_and_undo_brings_it_back_in_one_step() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    let a = id_of(&e, "A");
    e.add_foreign_link(a, id, None, &[]).unwrap();
    e.remove_foreign(id);
    assert!(!e.has_foreign());
    assert!(e.foreign_links().is_empty());
    e.undo();
    assert!(e.has_foreign());
    assert_eq!(e.foreign_links().len(), 1);
    e.redo();
    assert!(!e.has_foreign());
}

#[test]
fn moves_and_labels_are_undoable_and_coalesce() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    e.set_foreign_rects(&[(id, Rect::new(0.0, 0.0, 50.0, 50.0))], Some(7));
    e.set_foreign_rects(&[(id, Rect::new(5.0, 5.0, 55.0, 55.0))], Some(7));
    e.set_foreign_label(id, "Bob");
    assert_eq!(e.foreign_shape(id).unwrap().label, "Bob");
    e.undo();
    assert_eq!(e.foreign_shape(id).unwrap().label, "Alice");
    e.undo();
    assert_eq!(
        e.foreign_shape(id).unwrap().rect,
        Rect::new(10.0, 20.0, 90.0, 80.0)
    );
}

#[test]
fn unknown_and_invalid_entries_are_dropped_on_read() {
    let mut e = engine(SRC);
    add_actor(&mut e);
    let saved = e.save_text();
    // Rewrite the readable block by hand with bad entries.
    let body = SRC;
    let json = r#"{"v":1,"kind":"flowchart","foreign":{
        "fx1":{"kind":"nokind","item":"part:actor","rect":[0,0,1,1]},
        "fx2":{"kind":"sequence","item":"nothing","rect":[0,0,1,1]},
        "fx3":{"kind":"sequence","item":"part:actor","label":"ok","rect":[0,0,1,1]}}}"#;
    let mut text = String::from(body);
    text.push_str("%% @alpana v1\n");
    for l in json.lines() {
        text.push_str("%% ");
        text.push_str(l.trim());
        text.push('\n');
    }
    text.push_str("%% @end\n");
    let e2 = engine(&text);
    assert_eq!(e2.foreign().len(), 1, "{saved}");
    assert_eq!(e2.foreign()[0].1.label, "ok");
}

#[test]
fn code_edits_and_kind_changes_keep_foreign_shapes() {
    let mut e = engine(SRC);
    add_actor(&mut e);
    e.replace_source(
        "flowchart TD\n    A[Start] --> B[End]\n    B --> C\n".to_owned(),
        alp_sync::SourceChange::Paste,
    );
    assert!(e.has_foreign());
    e.replace_source(
        "flowchart TD\n    A[Start\n".to_owned(),
        alp_sync::SourceChange::Paste,
    );
    assert!(e.has_foreign());
}

#[test]
fn removing_a_model_node_in_code_drops_its_foreign_links() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    let b = id_of(&e, "B");
    e.add_foreign_link(b, id, None, &[]).unwrap();
    e.replace_source(
        "flowchart TD\n    A[Start]\n".to_owned(),
        alp_sync::SourceChange::Paste,
    );
    assert!(e.foreign_links().is_empty());
    assert!(e.has_foreign());
}

#[test]
fn problems_get_one_warning_per_shape() {
    let mut e = engine(SRC);
    add_actor(&mut e);
    add_actor(&mut e);
    let d = e.foreign_diagnostics();
    assert_eq!(d.len(), 2);
    assert!(d[0]
        .message
        .contains("Actor (Sequence) is not Mermaid; only Python includes it"));
}

#[test]
fn python_has_a_node_per_foreign_shape_and_an_edge_per_link() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    let a = id_of(&e, "A");
    e.add_foreign_link(a, id, Some("asks"), &[]).unwrap();
    let py = alp_sync::python::for_document(&e);
    assert!(py.contains("Alice"), "{py}");
    assert!(py.contains("asks"), "{py}");
}

#[test]
fn unknown_kind_or_item_is_refused() {
    let mut e = engine(SRC);
    assert!(e.add_foreign("nokind", "x", "", Rect::ZERO).is_err());
    assert!(e.add_foreign("sequence", "nope", "", Rect::ZERO).is_err());
    assert!(!e.has_foreign());
}

fn style(line: &str, end: &str) -> Vec<(String, alp_core::PropValue)> {
    vec![
        ("line".to_owned(), alp_core::PropValue::Str(line.to_owned())),
        (
            "end_marker".to_owned(),
            alp_core::PropValue::Str(end.to_owned()),
        ),
    ]
}

#[test]
fn a_link_remembers_its_style_through_save_and_reopen() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    let a = id_of(&e, "A");
    let link = e
        .add_foreign_link(a, id, None, &style("thick", "arrow"))
        .unwrap();
    let l = e.foreign_link(link).unwrap();
    assert_eq!((l.line.as_str(), l.end.as_str()), ("thick", "arrow"));
    let saved = e.save_text();
    let mut e2 = engine(&saved);
    let (lid, ..) = e2.foreign_links()[0];
    let l = e2.foreign_link(lid).unwrap();
    assert_eq!(
        (l.line.as_str(), l.start.as_str(), l.end.as_str()),
        ("thick", "none", "arrow")
    );
    e2.mark_saved();
    assert_eq!(e2.save_text(), saved);
}

#[test]
fn an_unstyled_link_defaults_to_an_arrow_and_python_follows_the_direction() {
    let mut e = engine(SRC);
    let id = add_actor(&mut e);
    let a = id_of(&e, "A");
    let link = e.add_foreign_link(id, a, None, &[]).unwrap();
    assert_eq!(e.foreign_link(link).unwrap().end, "arrow");
    let py = alp_sync::python::for_document(&e);
    assert!(py.contains("g.edge(\"n2\", \"A\")"), "{py}");
}

#[test]
fn old_links_without_a_style_load_and_bad_values_are_reset() {
    let json = r#"{"v":1,"kind":"flowchart","pos":{"A":[0,0,50,30]},"foreign":{
        "fx1":{"kind":"sequence","item":"part:actor","label":"x","rect":[0,0,1,1]}},
        "foreign_links":{
        "fl1":{"from":"A","to":"fx1"},
        "fl2":{"from":"fx1","to":"A","line":"zigzag","end":"<script>"}}}"#;
    let mut text = String::from(SRC);
    text.push_str("%% @alpana v1\n");
    for l in json.lines() {
        text.push_str("%% ");
        text.push_str(l.trim());
        text.push('\n');
    }
    text.push_str("%% @end\n");
    let e = engine(&text);
    let links = e.foreign_links();
    assert_eq!(links.len(), 2);
    for (id, ..) in links {
        let l = e.foreign_link(id).unwrap();
        assert_eq!(
            (l.line.as_str(), l.start.as_str(), l.end.as_str()),
            ("solid", "none", "none")
        );
    }
}

//! Clearing a label must give an empty label, never the id (flowchart, the shared graph-like
//! engine). Nodes write `A[" "]` (Mermaid 12.3 rejects `""`); edges drop the label (and its pipes).

use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::text::ApproxMeasurer;
use alp_sync::{DocumentEngine, EngineSettings};

const SRC: &str = "flowchart TD\n    A[Start] --> B[End]\n    B -->|Yes| C\n    C -- go --> A\n";

fn engine(src: &str) -> DocumentEngine {
    DocumentEngine::from_registry(src, EngineSettings::default())
}

fn node(e: &DocumentEngine, name: &str) -> ElementId {
    e.elements()
        .iter()
        .find(|r| r.mermaid_id.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name}"))
        .id
}

fn edge(e: &DocumentEngine, from: &str, to: &str) -> ElementId {
    let (f, t) = (node(e, from), node(e, to));
    e.elements()
        .iter()
        .find(|r| r.ends == Some((f, t)))
        .expect("edge")
        .id
}

fn set(e: &mut DocumentEngine, id: ElementId, v: PropValue) {
    let r = e
        .apply_command(
            ModelCommand::SetProperty {
                ids: vec![id],
                key: "label".into(),
                value: v,
            },
            &ApproxMeasurer,
        )
        .expect("set label");
    assert!(!r.fell_back, "fell back to canonical regeneration");
}

fn label(e: &DocumentEngine, id: ElementId) -> Option<PropValue> {
    e.model().and_then(|m| m.property(id, "label"))
}

#[test]
fn clearing_a_node_label_writes_an_explicit_empty_label() {
    let mut e = engine(SRC);
    let a = node(&e, "A");
    set(&mut e, a, PropValue::Str(String::new()));
    assert_eq!(
        e.body(),
        SRC.replace("A[Start]", "A[\" \"]"),
        "only the label span changes"
    );
    assert_eq!(label(&e, a), Some(PropValue::Str(String::new())));
    // Saving and reopening keeps it empty and is byte-identical.
    let saved = e.save_text();
    let e2 = engine(&saved);
    let a2 = node(&e2, "A");
    assert_eq!(label(&e2, a2), Some(PropValue::Str(String::new())));
    assert_eq!(e2.save_text(), saved);
}

#[test]
fn clearing_a_bare_node_label_does_not_show_the_id() {
    let mut e = engine(SRC);
    let c = node(&e, "C");
    set(&mut e, c, PropValue::Str(String::new()));
    assert!(e.body().contains("C[\" \"]"), "{}", e.body());
    assert_eq!(label(&e, c), Some(PropValue::Str(String::new())));
}

#[test]
fn undo_and_redo_of_an_empty_label() {
    let mut e = engine(SRC);
    let a = node(&e, "A");
    set(&mut e, a, PropValue::Str(String::new()));
    assert!(e.undo().is_some());
    assert_eq!(e.body(), SRC);
    assert_eq!(label(&e, a), Some(PropValue::Str("Start".into())));
    assert!(e.redo().is_some());
    assert!(e.body().contains("A[\" \"]"));
    assert_eq!(label(&e, a), Some(PropValue::Str(String::new())));
}

#[test]
fn clearing_an_edge_label_removes_the_pipes() {
    let mut e = engine(SRC);
    let id = edge(&e, "B", "C");
    set(&mut e, id, PropValue::Str(String::new()));
    assert_eq!(e.body(), SRC.replace("-->|Yes| C", "--> C"));
    assert!(!e.body().contains("||"));
    assert_eq!(label(&e, id), Some(PropValue::Str(String::new())));
}

#[test]
fn clearing_an_inline_edge_label_removes_it() {
    let mut e = engine(SRC);
    let id = edge(&e, "C", "A");
    set(&mut e, id, PropValue::Str(String::new()));
    assert!(!e.body().contains("go"), "{}", e.body());
    assert!(!e.body().contains("\"\""), "{}", e.body());
    assert_eq!(label(&e, id), Some(PropValue::Str(String::new())));
}

#[test]
fn none_on_an_edge_label_removes_it_too() {
    let mut e = engine(SRC);
    let id = edge(&e, "B", "C");
    set(&mut e, id, PropValue::None);
    assert_eq!(e.body(), SRC.replace("-->|Yes| C", "--> C"));
}

#[test]
fn an_emptied_inspector_field_sends_none_and_still_gives_an_empty_label() {
    let mut e = engine(SRC);
    let a = node(&e, "A");
    set(&mut e, a, PropValue::None);
    assert!(e.body().contains("A[\" \"]"), "{}", e.body());
    assert_eq!(label(&e, a), Some(PropValue::Str(String::new())));
}

#[test]
fn an_empty_label_in_the_source_reads_as_empty_and_saves_byte_identical() {
    let src = "flowchart TD\n    A[\" \"] --> B\n    subgraph S [\" \"]\n        B\n    end\n";
    let e = engine(src);
    assert!(!e.has_errors());
    assert_eq!(
        label(&e, node(&e, "A")),
        Some(PropValue::Str(String::new()))
    );
    assert_eq!(e.save_text(), src);
}

#[test]
fn clearing_a_subgraph_title_writes_the_empty_form() {
    let src = "flowchart TD\n    subgraph S [Group]\n        B\n    end\n";
    let mut e = engine(src);
    let s = node(&e, "S");
    set(&mut e, s, PropValue::Str(String::new()));
    assert_eq!(e.body(), src.replace("[Group]", "[\" \"]"));
    assert_eq!(label(&e, s), Some(PropValue::Str(String::new())));
}

#[test]
fn a_cleared_label_can_be_set_again() {
    let mut e = engine(SRC);
    let a = node(&e, "A");
    set(&mut e, a, PropValue::Str(String::new()));
    set(&mut e, a, PropValue::Str("Back".into()));
    assert_eq!(e.body(), SRC.replace("A[Start]", "A[Back]"));
}

/// Mermaid 12.3 itself must accept what we write and show no text (acceptance 4 of spec 16.3).
#[test]
#[ignore = "oracle"]
fn oracle_accepts_the_empty_forms() {
    use alp_testkit::{oracle_available, render_batch};
    if !oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let mut e = engine(SRC);
    let a = node(&e, "A");
    set(&mut e, a, PropValue::Str(String::new()));
    let edge_id = edge(&e, "B", "C");
    set(&mut e, edge_id, PropValue::Str(String::new()));
    let inline = edge(&e, "C", "A");
    set(&mut e, inline, PropValue::None);
    let mut docs = vec![e.save_text()];
    let g = "flowchart TD\n    subgraph S [Group]\n        B\n    end\n";
    let mut e = engine(g);
    let s = node(&e, "S");
    set(&mut e, s, PropValue::None);
    docs.push(e.save_text());
    for (doc, r) in docs.iter().zip(render_batch(&docs)) {
        assert!(r.is_ok(), "{doc}: {r:?}");
    }
}

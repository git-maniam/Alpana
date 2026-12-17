//! A document without OpenTofu data saves as it did before CR-010 (`docs/OPENTOFU.md` §7): the
//! same text and the same layout JSON, member order included. The compressed bytes are not
//! compared, because they depend on which deflate backend the build selects. The expected files
//! were written by commit `3cf6a86`; regenerate only on a deliberate change of the block format,
//! with `ALPANA_WRITE_FIXTURES=1`.

use alp_io::layout_block;
use alp_render::text::ApproxMeasurer;
use alp_sync::{DocumentEngine, EngineSettings};
use kurbo::Rect;

const ARCH: &str =
    "architecture-beta\n    service a(cloud)[A]\n    service b(server)[B]\n    a:R -- L:b\n";
const FLOW: &str = "flowchart LR\n    A[One] --> B[Two]\n";
const M: ApproxMeasurer = ApproxMeasurer;

fn open(text: &str) -> DocumentEngine {
    DocumentEngine::from_registry(text, EngineSettings::default())
}

fn styled_architecture() -> String {
    let mut e = open(ARCH);
    e.set_preset(Some("aws"));
    let edge = e
        .elements()
        .iter()
        .find(|x| x.ends.is_some())
        .expect("an edge")
        .id;
    e.set_style(edge, "line", Some("dotted"), None);
    e.auto_arrange(&M);
    e.save_text()
}

fn flowchart_with_foreign_shape() -> String {
    let mut e = open(FLOW);
    let shape = e
        .add_foreign(
            "sequence",
            "part:actor",
            "Alice",
            Rect::new(10.0, 20.0, 90.0, 80.0),
        )
        .expect("added");
    let node = e.elements()[0].id;
    e.add_foreign_link(node, shape, Some("calls"), &[])
        .expect("link");
    e.save_text()
}

/// The Mermaid text and the layout block as JSON.
fn parts(saved: &str) -> (&str, String) {
    let (body, raw) = layout_block::split_layout_block(saved);
    let block =
        layout_block::decode_block_text(raw.expect("a layout block").text).expect("readable");
    (body, serde_json::to_string(&block).expect("json"))
}

fn check(name: &str, saved: &str) {
    let path = format!("{}/tests/pre_tofu/{name}.mmd", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("ALPANA_WRITE_FIXTURES").is_some() {
        std::fs::write(&path, saved).expect("write fixture");
    }
    let expected = std::fs::read_to_string(&path).expect("fixture");
    assert_eq!(parts(saved), parts(&expected), "{name}");
    assert_eq!(open(&expected).save_text(), expected, "{name} reopened");
}

#[test]
fn files_without_opentofu_data_are_unchanged() {
    check("architecture", &styled_architecture());
    check("foreign", &flowchart_with_foreign_shape());
}

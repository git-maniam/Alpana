#![no_main]
//! Fuzz the preamble parser and the frontmatter edit planners: no panics, spans stay valid, and
//! every edit list applies cleanly.

use alp_mermaid_common::diag::apply_edits;
use alp_mermaid_common::preamble::{
    convert_directives_to_frontmatter, parse_acc_statements, parse_preamble, remove_frontmatter_value,
    set_frontmatter_value,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Arbitrary bytes: lossy UTF-8 keeps invalid sequences interesting without leaving `&str`.
    let text = String::from_utf8_lossy(data);
    let src: &str = &text;
    let p = parse_preamble(src);
    assert!(p.body_start <= src.len() && src.is_char_boundary(p.body_start));
    for d in &p.diagnostics {
        assert!(src.get(d.span.clone()).is_some());
        for f in &d.fixes {
            assert!(apply_edits(src, &f.edits).is_some());
        }
    }
    let _ = parse_acc_statements(src);
    for edits in [
        set_frontmatter_value(src, &["config", "theme"], serde_json::json!("dark")),
        set_frontmatter_value(src, &["config", "flowchart", "curve"], serde_json::json!({"a": [1, 2]})),
        remove_frontmatter_value(src, &["config", "theme"]),
        convert_directives_to_frontmatter(src),
    ]
    .into_iter()
    .flatten()
    {
        assert!(apply_edits(src, &edits).is_some());
    }
});

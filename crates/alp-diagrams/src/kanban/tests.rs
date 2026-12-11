//! Parser, model and serializer tests for Kanban.

use super::model::Board;
use super::parser;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

pub(super) fn parse(src: &str) -> (Board, Vec<Diagnostic>) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &pre
                .frontmatter
                .as_ref()
                .map_or(serde_json::Value::Null, |f| f.config.clone()),
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            let m = out.model.expect("a model");
            let b = m.as_any().downcast_ref::<Board>().expect("a board").clone();
            (b, out.diagnostics)
        }
        ParseOutcome::NotYetImplemented => panic!("kanban has a parser"),
    }
}

pub(super) fn canon(src: &str) -> String {
    parse(src).0.serialize(&SerializeStyle::default())
}

fn errors(d: &[Diagnostic]) -> Vec<&'static str> {
    d.iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

#[test]
fn columns_and_cards_by_width() {
    let (b, d) = parse("kanban\n  a[A]\n    t[T]\n      u[U]\n  b\n    [V]\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(b.columns.len(), 2);
    assert_eq!(b.columns[0].tasks.len(), 2, "a deeper node is still a card");
    assert_eq!(b.columns[1].node.id.as_deref(), Some("b"));
    assert_eq!(b.columns[1].node.label(), "b");
    assert_eq!(b.columns[1].tasks[0].id, None);
    assert_eq!(b.columns[1].tasks[0].label(), "V");
}

#[test]
fn canonical_form_is_four_space_and_idempotent() {
    let src = "kanban\n  todo[Todo]\n    t1[Task one]@{ ticket: 'MC-1', priority: \"High\" }\n  [In progress]\n    Plain card\n";
    let c1 = canon(src);
    assert_eq!(
        c1,
        "kanban\n    todo[Todo]\n        t1[Task one]@{ ticket: MC-1, priority: High }\n    [In progress]\n        Plain card\n"
    );
    assert_eq!(canon(&c1), c1);
}

#[test]
fn titles_needing_quotes_are_quoted() {
    let (b, d) = parse("kanban\n  a[A]\n    t[\"Fix (urgent)\"]\n");
    assert!(errors(&d).is_empty());
    assert_eq!(b.columns[0].tasks[0].label(), "Fix (urgent)");
    assert!(canon("kanban\n  a[A]\n    t[\"Fix (urgent)\"]\n").contains("t[\"Fix (urgent)\"]"));
}

#[test]
fn a_node_narrower_than_the_columns_is_ok_only_last() {
    let (b, d) = parse("kanban\n    a[A]\n  t[T]\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(b.columns[0].tasks.len(), 1);
    let (_, d) = parse("kanban\n    a[A]\n  t[T]\n  b[B]\n");
    assert_eq!(errors(&d), vec!["items-without-section"]);
}

#[test]
fn errors_use_stable_codes() {
    for (src, code) in [
        ("kanban\n  a[A]\n    t[]\n", "empty-title"),
        ("kanban\n  a[A]\n    t[T] @{ ticket: X }\n", "unexpected-text"),
        ("kanban\n  a[A]\n    kanban[T]\n", "reserved-word"),
        ("kanban\n  a[A]\n    t[T]@{ a: 1, a: 2 }\n", "duplicate-meta-key"),
        ("kanban\n  a[A]\n    t[Fix (it)]\n", "bad-node"),
        ("kanban a[A]\n", "header-extra"),
    ] {
        let (_, d) = parse(src);
        assert!(errors(&d).contains(&code), "{src:?}: {d:?}");
    }
}

#[test]
fn comments_blank_lines_and_crlf_are_fine() {
    let src = "kanban\r\n  %% c\r\n  a[A] %% trailing\r\n\r\n    t[T]\r\n";
    let (b, d) = parse(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(b.columns[0].tasks.len(), 1);
}

#[test]
fn duplicate_ids_warn_and_keep_unique_layout_keys() {
    let (b, d) = parse("kanban\n  a[A]\n    t[T]\n    t[U]\n  b[B]\n    t[V]\n");
    assert!(errors(&d).is_empty());
    let warns = b
        .validate()
        .iter()
        .filter(|d| d.code == "duplicate-id")
        .count();
    assert_eq!(warns, 2);
    let els = b.elements();
    let mut keys: Vec<&String> = els.iter().map(|e| &e.layout_key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), els.len());
}

#[test]
fn metadata_reads_block_and_flow_style() {
    let (b, d) = parse("kanban\n  a[A]\n    t[T]@{\n      ticket: X\n      priority: 'High'\n    }\n    u[U]@{ assigned: 'it''s', foo: bar }\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    let t = &b.columns[0].tasks[0];
    assert!(!t.flow_meta);
    assert_eq!(t.meta_get("priority"), Some("High"));
    let u = &b.columns[0].tasks[1];
    assert_eq!(u.meta_get("assigned"), Some("it's"));
    assert_eq!(u.meta_get("foo"), Some("bar"));
    assert!(canon("kanban\n  a[A]\n    u[U]@{ assigned: 'it''s' }\n").contains("'it''s'"));
}

#[test]
fn a_meta_label_overrides_the_title() {
    let (b, _) = parse("kanban\n  a[A]\n    t[T]@{ label: Other }\n");
    assert_eq!(b.columns[0].tasks[0].label(), "Other");
}

#[test]
fn section_width_and_header_only_board() {
    let (b, d) = parse("---\nconfig:\n  kanban:\n    sectionWidth: 260\n---\nkanban\n");
    assert!(errors(&d).is_empty());
    assert_eq!(b.section_width, Some(260.0));
    assert!(b.columns.is_empty());
}

#[test]
fn every_prefix_parses_without_panic() {
    let src = "kanban\n  a[\"é\"]@{ ticket: 'é' }\n    t((x))\n    u{{y}}\n";
    for (i, _) in src.char_indices() {
        let _ = parse(&src[..i]);
    }
}

fn valid_corpus() -> Vec<alp_testkit::corpus::CorpusFile> {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("kanban")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    alp_testkit::corpus::list("kanban")
        .into_iter()
        .filter(|f| !invalid.contains(&f.name))
        .collect()
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let files = valid_corpus();
    assert!(files.len() >= 15, "the corpus is there: {}", files.len());
    for f in files {
        let (_, d) = parse(&f.text);
        assert!(errors(&d).is_empty(), "{}: {d:?}", f.name);
        let c1 = canon(&f.text);
        assert_eq!(canon(&c1), c1, "{}", f.name);
    }
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("kanban") {
        let f = alp_testkit::corpus::list("kanban")
            .into_iter()
            .find(|f| f.name == name)
            .expect(&name);
        let (_, d) = parse(&f.text);
        assert!(errors(&d).contains(&code.as_str()), "{name}: {d:?}");
    }
}

/// A committed text snapshot of what the parser makes of every valid corpus file. Review the
/// diff against the docs page when it changes; `ALPANA_UPDATE_SNAPSHOTS=1` rewrites it.
#[test]
fn corpus_model_snapshot() {
    use std::fmt::Write;
    let mut out = String::new();
    for f in valid_corpus() {
        let (b, _) = parse(&f.text);
        let _ = writeln!(out, "== {}", f.name);
        for c in &b.columns {
            let _ = writeln!(out, "  column {:?} {:?} {:?}", c.node.id, c.node.label(), c.node.meta);
            for t in &c.tasks {
                let _ = writeln!(out, "    task {:?} {:?} {:?}", t.id, t.label(), t.meta);
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/kanban/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

//! Round-trip tests of the ER kind: parser, serializer, corpus, operator table, snapshot.
//! Minimal-edit tests are in `tests_edits.rs`; the shared conformance suites run from `alp-sync`.

use super::model::Er;
use super::parser;
use super::syntax::Card;
use alp_core::ParseInput;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_mermaid_common::Severity;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use std::fmt::Write as _;

/// A parsed document: model, CST and the error codes.
pub(super) struct Parsed {
    pub er: Er,
    pub cst: Cst,
    pub errors: Vec<String>,
}

pub(super) fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(o) => {
            let errors = o
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| d.code.to_string())
                .collect();
            let m = o.model.expect("model");
            let er = m.as_any().downcast_ref::<Er>().expect("an ER model").clone();
            Parsed { er, cst: o.cst.expect("cst"), errors }
        }
        ParseOutcome::NotYetImplemented => panic!("the ER kind parses"),
    }
}

pub(super) fn canon(src: &str) -> (String, Vec<String>) {
    let p = parse(src);
    (p.er.serialize(&SerializeStyle::default()), p.errors)
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("er").into_iter().map(|(f, _)| f).collect();
    let mut failures = Vec::new();
    let mut n = 0;
    for file in alp_testkit::corpus::list("er") {
        if invalid.contains(&file.name) {
            continue;
        }
        n += 1;
        let (s1, e1) = canon(&file.text);
        let (s2, e2) = canon(&s1);
        if !e1.is_empty() || !e2.is_empty() || s1 != s2 {
            failures.push(format!("{}: {e1:?} {e2:?}\n--- first\n{s1}\n--- second\n{s2}", file.name));
        }
    }
    assert!(n >= 30, "the corpus is there: {n} files");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("er") {
        let file = alp_testkit::corpus::list("er").into_iter().find(|f| f.name == name).expect(&name);
        let p = parse(&file.text);
        assert!(p.errors.contains(&code), "{name}: {:?}", p.errors);
    }
}

/// Every symbolic operator: 4 left x 4 right cardinalities x 2 line styles.
#[test]
fn every_symbolic_operator_round_trips() {
    for l in Card::ALL {
        for r in Card::ALL {
            for identifying in [true, false] {
                let line = if identifying { "--" } else { ".." };
                let op = format!("{}{line}{}", l.symbol(true), r.symbol(false));
                let src = format!("erDiagram\n    A {op} B : t\n");
                let p = parse(&src);
                assert!(p.errors.is_empty(), "{op}: {:?}", p.errors);
                let rel = &p.er.relationships[0];
                assert_eq!((rel.op.left, rel.op.right, rel.op.identifying), (l, r, identifying), "{op}");
                assert_eq!(p.er.serialize(&SerializeStyle::default()), src, "{op}");
            }
        }
    }
}

/// Word forms are accepted and kept as written; the meaning is what the docs say.
#[test]
fn word_forms_are_kept_as_written() {
    let cases = [
        ("one or zero to many", Card::ZeroOrOne, Card::ZeroOrMore, true),
        ("only one optionally to one or more", Card::ExactlyOne, Card::OneOrMore, false),
        ("1 to 1+", Card::ExactlyOne, Card::OneOrMore, true),
        ("zero or one to zero or more", Card::ZeroOrOne, Card::ZeroOrMore, true),
        ("many(0) to many(1)", Card::ZeroOrMore, Card::OneOrMore, true),
        ("0+ to 1", Card::ZeroOrMore, Card::ExactlyOne, true),
    ];
    for (op, l, r, identifying) in cases {
        let src = format!("erDiagram\n    A {op} B : t\n");
        let p = parse(&src);
        assert!(p.errors.is_empty(), "{op}: {:?}", p.errors);
        let rel = &p.er.relationships[0];
        assert_eq!((rel.op.left, rel.op.right, rel.op.identifying), (l, r, identifying), "{op}");
        assert_eq!(p.er.serialize(&SerializeStyle::default()), src, "kept as written: {op}");
    }
}

#[test]
fn relationship_to_a_subgraph_resolves_to_the_container() {
    let src = "erDiagram\n    subgraph shop\n        CART\n    end\n    USER ||--o{ shop : uses\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let rel = &p.er.relationships[0];
    assert!(rel.to.sub && !rel.from.sub);
    assert!(p.er.resolve(&rel.to).is_some());
    assert_eq!(p.er.serialize(&SerializeStyle::default()), src);
}

#[test]
fn syntax_mermaid_rejects_is_reported_not_guessed() {
    for (src, code) in [
        ("erDiagram\n    A ||--o{ B\n", "bad-relationship"),
        ("erDiagram\n    A ||--o{ B : x %% c\n", "trailing-comment"),
        ("erDiagram\n    subgraph s\n        A\n", "unterminated-subgraph"),
        ("erDiagram\n    end\n", "stray-end"),
        ("erDiagram\n    A {\n        string a\n", "unterminated-block"),
        ("erDiagram\n    direction XX\n", "bad-direction"),
        ("flowchart TD\n    A\n", "missing-header"),
    ] {
        let p = parse(src);
        assert!(p.errors.iter().any(|c| c == code), "{src:?}: {:?}", p.errors);
    }
}

/// Never panics and never loops on any prefix of any corpus file or on random bytes.
#[test]
fn no_prefix_of_any_corpus_file_panics() {
    for file in alp_testkit::corpus::list("er") {
        let text = &file.text;
        let step = (text.len() / 400).max(1);
        let mut at = 0;
        while at <= text.len() {
            while !text.is_char_boundary(at) {
                at += 1;
            }
            let p = std::panic::catch_unwind(|| canon(&text[..at]));
            assert!(p.is_ok(), "{} at {at}", file.name);
            at += step;
        }
    }
}

#[test]
fn nesting_is_capped_without_recursion() {
    let mut src = String::from("erDiagram\n");
    for i in 0..3000 {
        let _ = writeln!(src, "subgraph g{i}");
    }
    src.push_str("LEAF\n");
    for _ in 0..3000 {
        src.push_str("end\n");
    }
    let p = parse(&src);
    assert!(p.errors.iter().any(|c| c == "nesting-too-deep"), "{:?}", p.errors);
}

#[test]
fn oversized_input_is_refused() {
    let src = format!("erDiagram\n    A ||--o{{ B : \"{}\"\n", "x".repeat(11 * 1024 * 1024));
    let pre = parse_preamble(&src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src: &src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    let ParseOutcome::Parsed(o) = parser::parse(&input) else { panic!("parses") };
    assert!(o.diagnostics.iter().any(|d| d.code == "input-too-large"), "{:?}", o.diagnostics);
}

/// A committed text snapshot of what the parser makes of every valid corpus file. Review the
/// diff against the docs page when it changes; `ALPANA_UPDATE_SNAPSHOTS=1` rewrites it.
#[test]
fn corpus_model_snapshot() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("er").into_iter().map(|(f, _)| f).collect();
    let mut out = String::new();
    for file in alp_testkit::corpus::list("er") {
        if invalid.contains(&file.name) {
            continue;
        }
        let p = parse(&file.text);
        let _ = writeln!(out, "== {}", file.name);
        let name_of = |id| {
            p.er.elements()
                .into_iter()
                .find(|e| e.id == id)
                .and_then(|e| e.mermaid_id)
                .unwrap_or_default()
        };
        for e in p.er.elements() {
            let parent = e.parent.map(&name_of).map(|n| format!(" in {n}")).unwrap_or_default();
            match e.ends {
                Some((a, b)) => {
                    let r = p.er.rel_by_eid(e.id).map(|(_, r)| r.op.text()).unwrap_or_default();
                    let _ = writeln!(out, "  rel {} {r} {} : {:?}{parent}", name_of(a), name_of(b), e.label);
                }
                None => {
                    let attrs = p.er.entity_by_eid(e.id).map_or(0, |x| x.attrs.len());
                    let id = e.mermaid_id.clone().unwrap_or_default();
                    let _ = writeln!(out, "  {} {id} {:?} attrs={attrs}{parent}", e.kind.0, e.label);
                }
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/er/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

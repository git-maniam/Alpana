//! Round-trip tests of the Requirement kind: parser, serializer, corpus, grammar edge cases,
//! snapshot. Minimal-edit tests are in `tests_edits.rs`; the shared conformance suites run from
//! `alp-sync`.

use super::model::Requirement;
use super::parser;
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
    pub m: Requirement,
    pub cst: Cst,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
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
            let codes = |sev| o.diagnostics.iter().filter(|d| d.severity == sev).map(|d| d.code.to_string()).collect();
            let (errors, warnings) = (codes(Severity::Error), codes(Severity::Warning));
            let model = o.model.expect("model");
            let m = model.as_any().downcast_ref::<Requirement>().expect("a Requirement model").clone();
            Parsed { m, cst: o.cst.expect("cst"), errors, warnings }
        }
        ParseOutcome::NotYetImplemented => panic!("the Requirement kind parses"),
    }
}

pub(super) fn canon(src: &str) -> (String, Vec<String>) {
    let p = parse(src);
    (p.m.serialize(&SerializeStyle::default()), p.errors)
}

fn codes(src: &str) -> Vec<String> {
    parse(src).errors
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("requirement").into_iter().map(|(f, _)| f).collect();
    let mut failures = Vec::new();
    let mut n = 0;
    for file in alp_testkit::corpus::list("requirement") {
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
    assert!(n >= 9, "the corpus is there: {n} files");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("requirement") {
        let file = alp_testkit::corpus::list("requirement").into_iter().find(|f| f.name == name).expect(&name);
        let p = parse(&file.text);
        assert!(p.errors.contains(&code), "{name}: {:?}", p.errors);
    }
}

#[test]
fn bare_values_follow_the_lexer() {
    let ok = "requirementDiagram\n    requirement r1 {\n        text: a; b (c) d/e. f\n        id: 1.2.3\n    }\n";
    assert!(codes(ok).is_empty(), "{:?}", codes(ok));
    let p = parse(ok);
    assert_eq!(p.m.nodes["r1"].value(super::syntax::Key::Text), Some("a; b (c) d/e. f"));
    for (field, code) in [
        ("text: well-formed", "bad-value"),
        ("text: a, b", "bad-value"),
        ("text: a: b", "bad-value"),
        ("text: a<br/>b", "bad-value"),
        ("text: test the system", "bad-value"),
        ("text: \u{e9}t\u{e9}", "bad-value"),
        ("text: \"\"", "bad-value"),
        ("text:", "bad-value"),
        ("risk: critical", "bad-risk"),
        ("risk: \"high\"", "bad-risk"),
        ("verifymethod: review", "bad-verifymethod"),
        ("bogus: 1", "unknown-field"),
        ("type: x", "wrong-field"),
    ] {
        let src = format!("requirementDiagram\n    requirement r1 {{\n        {field}\n    }}\n");
        assert!(codes(&src).iter().any(|c| c == code), "{field}: {:?}", codes(&src));
    }
    for good in ["text: tester", "text: the test", "text: \"well-formed, test: yes\"", "text: \"<b>x</b>\"", "risk: HIGH", "verifyMethod: Test"] {
        let src = format!("requirementDiagram\n    requirement r1 {{\n        {good}\n    }}\n");
        assert!(codes(&src).is_empty(), "{good}: {:?}", codes(&src));
    }
}

#[test]
fn syntax_mermaid_rejects_is_reported_not_guessed() {
    for (src, code) in [
        ("requirementDiagram\n    requirement r1 { id: 1 }\n", "bad-block"),
        ("requirementDiagram\n    requirement r1 {   \n        id: 1\n    }\n", "trailing-space"),
        ("requirementDiagram\n    requirement r1 {\n        id: 1\n", "unterminated-block"),
        ("requirementDiagram\n    requirement a-b {\n    }\n", "bad-block"),
        ("requirementDiagram\n    requirement element {\n    }\n", "bad-name"),
        ("requirementDiagram\n    requirement \"\" {\n    }\n", "bad-name"),
        ("requirementDiagram\n    requirement r1:::a:::b {\n    }\n", "bad-mark"),
        ("requirementDiagram\n    requirement r1 {\n    }\n    r2 - traces -> r1\n", "undeclared-name"),
        ("requirementDiagram\n    requirement r1 {\n    }\n    r1 - traces -> r1;\n", "undeclared-name"),
        ("requirementDiagram\n    requirement r1 {\n    }\n    r1 - bogus -> r1\n", "bad-relation"),
        ("requirementDiagram\n    requirement r1 {\n    }\n    r1 -> traces -> r1\n", "bad-relation"),
        ("requirementDiagram\n    requirement r1 {\n    }\n    r1 - traces - > r1\n", "bad-statement"),
        ("requirementDiagram\n    requirement r1:::c {\n    }\n    r1:::c - traces -> r1\n", "bad-statement"),
        ("requirementDiagram\n    direction TD\n", "bad-direction"),
        ("flowchart TD\n    A\n", "missing-header"),
    ] {
        assert!(codes(src).iter().any(|c| c == code), "{src:?}: {:?}", codes(src));
    }
}

#[test]
fn backward_relations_round_trip() {
    let src = "requirementDiagram\n    requirement a {\n    }\n    element b {\n    }\n    a <- copies - b\n    b - verifies -> a\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let r = &p.m.relations[0];
    assert_eq!((r.from.as_str(), r.to.as_str(), r.backward), ("b", "a", true));
    assert_eq!(p.m.serialize(&SerializeStyle::default()), src);
}

#[test]
fn keywords_keep_the_source_case_and_the_last_field_wins() {
    let src = "requirementDiagram\n  REQUIREMENT r1 {\n    ID: 1\n    id: 2\n    Risk: High\n    verifyMethod: TEST\n  }\n  element e {\n    DocRef: x\n  }\n  e - SATISFIES -> r1\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(
        p.m.serialize(&SerializeStyle::default()),
        "requirementDiagram\n    REQUIREMENT r1 {\n        id: 2\n        risk: High\n        verifymethod: TEST\n    }\n    element e {\n        docref: x\n    }\n    e - SATISFIES -> r1\n"
    );
}

#[test]
fn a_duplicate_name_is_kept_but_not_drawn() {
    let src = "requirementDiagram\n    requirement r1 {\n        id: 1\n    }\n    element r1 {\n        type: x\n    }\n";
    let p = parse(src);
    assert!(p.errors.is_empty() && p.warnings == ["duplicate-name"], "{:?} {:?}", p.errors, p.warnings);
    assert_eq!(p.m.nodes.len(), 1);
    let (s1, _) = canon(src);
    assert_eq!(canon(&s1).0, s1);
}

#[test]
fn comments_may_sit_anywhere_a_statement_could() {
    let src = "requirementDiagram %% c\n%% c\n# c\n    requirement r1 { %% c\n        %% c\n        id: 1\n        # c\n    } %% c\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.m.nodes["r1"].value(super::syntax::Key::Id), Some("1"));
}

#[test]
fn quoted_names_and_values_are_written_back_quoted() {
    let src = "requirementDiagram\n    requirement \"my-req\" {\n        id: \"a-b\"\n    }\n    element e {\n    }\n    e - traces -> \"my-req\"\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.m.serialize(&SerializeStyle::default()), src);
}

/// Never panics and never loops on any prefix of any corpus file.
#[test]
fn no_prefix_of_any_corpus_file_panics() {
    for file in alp_testkit::corpus::list("requirement") {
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
fn hostile_input_is_linear_and_safe() {
    let mut src = String::from("requirementDiagram\n");
    for _ in 0..3000 {
        src.push_str("requirement \"{{{ ::: <<< \"\" -- ==\n    id: \"\n}\n");
    }
    let (out, errors) = canon(&src);
    assert!(!errors.is_empty() && !out.is_empty());
}

#[test]
fn oversized_input_is_refused() {
    let src = format!("requirementDiagram\n    requirement r1 {{\n        text: \"{}\"\n    }}\n", "x".repeat(11 * 1024 * 1024));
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
    let invalid: Vec<String> = alp_testkit::corpus::invalid("requirement").into_iter().map(|(f, _)| f).collect();
    let mut out = String::new();
    for file in alp_testkit::corpus::list("requirement") {
        if invalid.contains(&file.name) {
            continue;
        }
        let p = parse(&file.text);
        let _ = writeln!(out, "== {}", file.name);
        if let Some(d) = p.m.direction {
            let _ = writeln!(out, "  direction {}", d.as_str());
        }
        for n in p.m.nodes.values() {
            let fields: Vec<String> = n.sites.iter().map(|s| format!("{}={:?}", s.key.name(), s.value)).collect();
            let class = n.class.as_deref().map(|c| format!(" :::{c}")).unwrap_or_default();
            let _ = writeln!(out, "  {} {:?}{class} [{}]", n.type_name(), n.name, fields.join(" "));
        }
        for r in &p.m.relations {
            let arrow = if r.backward { "backward" } else { "forward" };
            let _ = writeln!(out, "  relation {:?} -{}-> {:?} ({arrow})", r.from, r.rel, r.to);
        }
        let styling = p.m.class_defs.len() + p.m.class_assigns.len() + p.m.styles.len();
        if styling > 0 {
            let _ = writeln!(out, "  styling statements: {styling}");
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/requirement/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

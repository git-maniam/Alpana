//! Round-trip tests of the GitGraph kind: parser, serializer, replay diagnostics, corpus,
//! grammar edge cases, snapshot. Minimal-edit tests are in `tests_edits.rs`; the shared
//! conformance suites run from `alp-sync`.

use super::model::{Body, GitGraph};
use super::parser;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;
use std::fmt::Write as _;

/// A parsed document: model, CST and the diagnostic codes.
pub(super) struct Parsed {
    pub m: GitGraph,
    pub cst: Cst,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub(super) fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    let site = serde_json::Value::Null;
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &site,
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
        ParseOutcome::Parsed(o) => {
            let codes = |sev| {
                o.diagnostics
                    .iter()
                    .filter(|d| d.severity == sev)
                    .map(|d| d.code.to_string())
                    .collect()
            };
            let (errors, warnings) = (codes(Severity::Error), codes(Severity::Warning));
            let model = o.model.expect("model");
            let m = model
                .as_any()
                .downcast_ref::<GitGraph>()
                .expect("a GitGraph model")
                .clone();
            Parsed {
                m,
                cst: o.cst.expect("cst"),
                errors,
                warnings,
            }
        }
        ParseOutcome::NotYetImplemented => panic!("the GitGraph kind parses"),
    }
}

pub(super) fn canon(src: &str) -> (String, Vec<String>) {
    let p = parse(src);
    (p.m.serialize(&SerializeStyle::default()), p.errors)
}

fn errors(src: &str) -> Vec<String> {
    parse(src).errors
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("gitgraph")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut n = 0;
    for file in alp_testkit::corpus::list("gitgraph") {
        if invalid.contains(&file.name) {
            continue;
        }
        let (c1, e) = canon(&file.text);
        assert!(e.is_empty(), "{}: {e:?}", file.name);
        let head = &file.text[..parse_preamble(&file.text).body_start];
        let (c2, e2) = canon(&format!("{head}{c1}"));
        assert!(e2.is_empty(), "{}: {e2:?}\n{c1}", file.name);
        assert_eq!(c1, c2, "{}", file.name);
        assert_eq!(parse(&file.text).cst.to_text(), file.text, "{}", file.name);
        n += 1;
    }
    assert!(n >= 35, "the corpus is there: {n} files");
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("gitgraph") {
        let file = alp_testkit::corpus::list("gitgraph")
            .into_iter()
            .find(|f| f.name == name)
            .expect(&name);
        assert!(
            errors(&file.text).contains(&code),
            "{name}: wanted {code}, got {:?}",
            errors(&file.text)
        );
    }
}

#[test]
fn header_forms_are_kept_as_written() {
    for (src, head) in [
        ("gitGraph\n  commit\n", "gitGraph"),
        ("gitGraph:\n  commit\n", "gitGraph:"),
        ("gitGraph LR:\n  commit\n", "gitGraph LR:"),
        ("gitGraph TB:\n  commit\n", "gitGraph TB:"),
        ("gitGraph BT :\n  commit\n", "gitGraph BT:"),
    ] {
        let (c, e) = canon(src);
        assert!(e.is_empty(), "{src}: {e:?}");
        assert!(c.starts_with(&format!("{head}\n")), "{c}");
    }
    assert_eq!(errors("gitGraph TB\n  commit\n"), ["bad-header"]);
    assert_eq!(errors("gitGraph lr:\n  commit\n"), ["bad-header"]);
    assert_eq!(errors("graph TD\n"), ["missing-header"]);
}

#[test]
fn canonical_text_orders_attributes_and_quotes_names() {
    let src = "gitGraph\n  commit tag:\"v1\" type:HIGHLIGHT id:\"a\"\n  branch \"feat x\" order:2\n  merge main id:'m' type:REVERSE tag:\"t\"\n  cherry-pick tag:\"x\" parent:\"p\" id:\"a\"\n";
    let (c, _) = canon(src);
    assert_eq!(
        c,
        "gitGraph\n    commit id: \"a\" type: HIGHLIGHT tag: \"v1\"\n    branch \"feat x\" order: 2\n    merge main id: 'm' tag: \"t\" type: REVERSE\n    cherry-pick id: \"a\" parent: \"p\" tag: \"x\"\n"
    );
}

#[test]
fn comments_titles_and_trailing_comments_survive() {
    let src = "gitGraph\n    %% first\n    title Hello World\n    accTitle: t\n    accDescr {\n      long\n      text\n    }\n    commit %% trail\n";
    let (c, e) = canon(src);
    assert!(e.is_empty(), "{e:?}");
    let (c2, _) = canon(&c);
    assert_eq!(c, c2);
    assert!(c.contains("%% first") && c.contains("title Hello World") && c.contains("commit  %% trail"), "{c}");
    assert!(c.contains("accDescr {") && c.contains("long"), "{c}");
}

#[test]
fn mermaid_runtime_errors_are_reported_with_codes() {
    let cases: [(&str, &str); 8] = [
        ("gitGraph\n commit\n checkout nope\n", "unknown-branch"),
        ("gitGraph\n commit\n branch b\n branch b\n", "branch-exists"),
        ("gitGraph\n commit\n merge main\n", "merge-self"),
        ("gitGraph\n commit id:\"A\"\n branch b\n checkout main\n merge b\n", "merge-same-head"),
        ("gitGraph\n commit id:\"A\"\n cherry-pick id:\"A\"\n", "cherry-pick-same-branch"),
        ("gitGraph\n commit\n cherry-pick id:\"zzz\"\n", "cherry-pick-unknown-commit"),
        ("gitGraph\n merge x\n", "merge-no-commits"),
        ("gitGraph\n commit id:\"A\"\n branch b\n commit id:\"B\"\n checkout main\n merge b id:\"A\"\n", "merge-duplicate-id"),
    ];
    for (src, code) in cases {
        assert_eq!(errors(src), [code], "{src}");
    }
    let (_, w) = (0, parse("gitGraph\n commit id:\"A\"\n commit id:\"A\"\n").warnings);
    assert_eq!(w, ["duplicate-commit-id"]);
}

#[test]
fn syntax_errors_the_oracle_reports_are_errors() {
    for (src, code) in [
        ("gitGraph\n  commit foo\n", "bad-attribute"),
        ("gitGraph\n  hello world\n", "unknown-statement"),
        ("gitGraph\n  commit id: A\n", "bad-value"),
        ("gitGraph\n  commit type: FOO\n", "bad-commit-type"),
        ("gitGraph\n  branch\n", "missing-name"),
        ("gitGraph\n  branch 1abc\n", "bad-branch-name"),
        ("gitGraph\n  commit id: \"abc\n", "unterminated-string"),
        ("gitGraph\n  title: Hello\n", "unknown-statement"),
        ("gitGraph\n  # no\n", "unknown-statement"),
    ] {
        assert!(errors(src).contains(&code.to_owned()), "{src}: {:?}", errors(src));
    }
}

#[test]
fn main_branch_name_and_order_come_from_the_config() {
    let src = "---\nconfig:\n  gitGraph:\n    mainBranchName: 'trunk'\n    mainBranchOrder: 2\n    parallelCommits: true\n---\ngitGraph\n  commit\n  branch dev\n  checkout trunk\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!((p.m.main_name.as_str(), p.m.main_order, p.m.parallel), ("trunk", 2, true));
}

#[test]
fn input_cap_and_prefixes_never_panic() {
    let big = format!("gitGraph\n{}", "commit\n".repeat(10));
    assert!(parse(&big).errors.is_empty());
    let sample = "gitGraph LR:\n  commit id: \"é\" tag: 'x'\n  branch \"a b\" order: 3\n  accDescr {\n   x\n  }\n  merge main\n";
    let mut at = 0;
    while at <= sample.len() {
        while !sample.is_char_boundary(at) {
            at += 1;
        }
        let _ = parse(&sample[..at]);
        at += 1;
    }
    let pre = parse_preamble("gitGraph\n");
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &serde_json::Value::Null,
            directives: &serde_json::Value::Null,
            site: &serde_json::Value::Null,
        },
        &super::KIND.defaults(),
    );
    let huge = "x".repeat((10 << 20) + 1);
    let input = ParseInput {
        src: &huge,
        body_start: 0,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(o) = parser::parse(&input) else {
        panic!("parses")
    };
    assert!(o.diagnostics.iter().any(|d| d.code == "input-too-large"));
}

/// A committed text snapshot of what the parser makes of every valid corpus file. Review the
/// diff against the docs page when it changes; `ALPANA_UPDATE_SNAPSHOTS=1` rewrites it.
#[test]
fn corpus_model_snapshot() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("gitgraph")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut out = String::new();
    for file in alp_testkit::corpus::list("gitgraph") {
        if invalid.contains(&file.name) {
            continue;
        }
        let m = parse(&file.text).m;
        let _ = writeln!(out, "== {}", file.name);
        let _ = writeln!(
            out,
            "  header {} main {:?} order {} parallel {}",
            m.header.text(),
            m.main_name,
            m.main_order,
            m.parallel
        );
        let lanes: Vec<String> = m
            .rp
            .order
            .iter()
            .map(|l| m.rp.lanes[*l].name.clone())
            .collect();
        let _ = writeln!(out, "  lanes {}", lanes.join(" "));
        let _ = writeln!(
            out,
            "  commits {} diagnostics {}",
            m.rp.commits.len(),
            m.rp.diags.len()
        );
        for (i, s) in m.stmts.iter().enumerate() {
            if let Body::Cmd(c) = &s.body {
                let lane = &m.rp.lanes[m.rp.ctx_before[i]].name;
                let _ = writeln!(out, "  [{lane}] {}", super::serialize::cmd_text(c));
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/gitgraph/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

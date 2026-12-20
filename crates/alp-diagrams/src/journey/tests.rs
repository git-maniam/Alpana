//! Parser, model and serializer tests for User Journey.

use super::model::Journey;
use super::parser;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

pub(super) fn parse(src: &str) -> (Journey, Vec<Diagnostic>) {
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
            let j = m
                .as_any()
                .downcast_ref::<Journey>()
                .expect("a journey")
                .clone();
            (j, out.diagnostics)
        }
        ParseOutcome::NotYetImplemented => panic!("journey has a parser"),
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

fn warnings(d: &[Diagnostic]) -> Vec<&'static str> {
    d.iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| d.code)
        .collect()
}

/// Parser diagnostics followed by the model's own (`validate`).
fn all_diags(src: &str) -> Vec<Diagnostic> {
    let (j, mut d) = parse(src);
    d.extend(j.validate());
    d
}

const DOCS: &str = "journey\n    title My working day\n    section Go to work\n      Make tea: 5: Me\n      Go upstairs: 3: Me\n      Do work: 1: Me, Cat\n    section Go home\n      Go downstairs: 5: Me\n      Sit down: 5: Me\n";

#[test]
fn the_docs_example_parses_without_diagnostics() {
    let (j, d) = parse(DOCS);
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(j.title.as_ref().map(|t| t.text.as_str()), Some("My working day"));
    assert_eq!(j.sections.len(), 2);
    assert_eq!(j.sections[0].tasks.len(), 3);
    let work = &j.sections[0].tasks[2];
    assert_eq!(work.name, "Do work");
    assert_eq!(work.score, "1");
    assert_eq!(work.actors, ["Me", "Cat"]);
    let names: Vec<_> = j.actors.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Me", "Cat"]);
}

#[test]
fn canonical_form_is_four_space_and_idempotent() {
    let c1 = canon(DOCS);
    assert_eq!(
        c1,
        "journey\n    title My working day\n    section Go to work\n        Make tea: 5: Me\n        Go upstairs: 3: Me\n        Do work: 1: Me, Cat\n    section Go home\n        Go downstairs: 5: Me\n        Sit down: 5: Me\n"
    );
    assert_eq!(canon(&c1), c1);
}

#[test]
fn scores_follow_the_oracle() {
    // Verified against mmdc 12.3.0: all of these render.
    for (src, value) in [
        ("journey\n  section S\n    A: 0: Me\n", Some(0.0)),
        ("journey\n  section S\n    A: 7: Me\n", Some(7.0)),
        ("journey\n  section S\n    A: 3.5: Me\n", Some(3.5)),
        ("journey\n  section S\n    A: -2: Me\n", Some(-2.0)),
        ("journey\n  section S\n    A: : Me\n", Some(0.0)),
        ("journey\n  section S\n    A: abc: Me\n", None),
    ] {
        let (j, d) = parse(src);
        assert!(errors(&d).is_empty(), "{src:?}: {d:?}");
        assert_eq!(j.sections[0].tasks[0].score_value(), value, "{src:?}");
    }
    let d = all_diags("journey\n  section S\n    A: 7: Me\n    B: abc: Me\n    C: 3: Me\n");
    assert_eq!(warnings(&d), vec!["score-range", "bad-score"]);
}

#[test]
fn a_task_needs_no_actor_and_no_section() {
    let src = "journey\n  A: 3\n  B: 4:\n  section S\n    C: 2\n";
    let d = all_diags(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(warnings(&d), vec!["no-actors", "no-actors", "no-actors"]);
    let (j, _) = parse(src);
    assert_eq!(j.lead.len(), 2);
    assert!(j.lead[0].actors.is_empty());
    assert_eq!(j.sections[0].tasks.len(), 1);
    assert_eq!(
        canon("journey\n  A: 3\n  B: 4:\n"),
        "journey\n    A: 3\n    B: 4\n"
    );
    assert!(j.actors.is_empty());
}

#[test]
fn text_after_the_second_colon_is_ignored_with_a_warning() {
    let (j, d) = parse("journey\n  section S\n    A: 3: Me: 5: x\n");
    assert!(errors(&d).is_empty());
    assert_eq!(warnings(&d), vec!["ignored-text"]);
    assert_eq!(j.sections[0].tasks[0].actors, ["Me"]);
}

#[test]
fn empty_and_repeated_actors_warn() {
    let src = "journey\n  section S\n    A: 3: Me,,You, Me\n";
    let d = all_diags(src);
    let (j, _) = parse(src);
    assert!(errors(&d).is_empty());
    assert_eq!(warnings(&d), vec!["empty-actor", "duplicate-actor"]);
    assert_eq!(j.sections[0].tasks[0].actors, ["Me", "You", "Me"]);
    assert_eq!(j.actors.len(), 2);
}

#[test]
fn comments_blank_lines_crlf_and_trailing_blanks() {
    let src = "journey\r\n  # note\r\n  %% c\r\n\r\n  section S   \r\n    A  : 3 : Me  # trailing\r\n";
    let (j, d) = parse(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(j.sections[0].name, "S");
    let t = &j.sections[0].tasks[0];
    assert_eq!((t.name.as_str(), t.score.as_str()), ("A", "3"));
    assert_eq!(t.actors, ["Me"]);
    assert_eq!(&src[t.spans.name.clone()], "A");
    assert_eq!(&src[t.spans.actors.clone().unwrap()], "Me");
}

#[test]
fn accessibility_statements_are_kept() {
    let src = "journey\n  accTitle: Day\n  accDescr {\n    Two\n    lines\n  }\n  section S\n    A: 3: Me\n";
    let (j, d) = parse(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(j.acc.len(), 2);
    let c = canon(src);
    assert!(c.contains("    accTitle: Day\n    accDescr {\n    Two\n    lines\n  }\n"), "{c}");
    assert_eq!(canon(&c), c);
    let (_, d) = parse("journey\n  accDescr {\n   open\n  section S\n");
    assert!(errors(&d).contains(&"unterminated-acc") || errors(&d).is_empty());
}

#[test]
fn the_last_title_wins() {
    let (j, d) = parse("journey\n  title One\n  title Two\n");
    assert_eq!(j.title.unwrap().text, "Two");
    assert_eq!(warnings(&d), vec!["duplicate-title"]);
}

#[test]
fn errors_use_stable_codes() {
    for (src, code) in [
        ("journey\n  section S\n    A\n", "missing-colon"),
        ("journey\n  section S\n    A:\n", "missing-score"),
        ("journey\n  section S\n    : 3: Me\n", "empty-name"),
        ("journey\n  section\n", "empty-name"),
        ("journey\n  title\n", "empty-title"),
        ("journey\n  section A: B\n", "bad-name"),
        ("journey\n  section S\n    A: 3: Me; B: 4: You\n", "unexpected-text"),
        ("journey\n  title A; B\n", "unexpected-text"),
        ("flowchart\n", "missing-header"),
    ] {
        let (_, d) = parse(src);
        assert!(errors(&d).contains(&code), "{src:?}: {d:?}");
    }
}

#[test]
fn keyword_like_task_names_are_tasks_only_without_a_blank() {
    let (j, d) = parse("journey\n  section S\n    titled: 3: Me\n    sectional: 3: Me\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(j.sections[0].tasks.len(), 2);
}

#[test]
fn unicode_names_round_trip() {
    let c = canon("journey\n  section Sé 日本\n    Ä: 3: Mé\n");
    assert_eq!(c, "journey\n    section Sé 日本\n        Ä: 3: Mé\n");
}

#[test]
fn every_prefix_of_every_valid_file_parses_without_panic() {
    for src in [DOCS, "journey\n  accDescr {\n a\n }\n  A: 3\n"] {
        for i in 0..=src.len() {
            if src.is_char_boundary(i) {
                let _ = parse(&src[..i]);
            }
        }
    }
}

fn valid_corpus() -> Vec<alp_testkit::corpus::CorpusFile> {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("journey")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    alp_testkit::corpus::list("journey")
        .into_iter()
        .filter(|f| !invalid.contains(&f.name))
        .collect()
}

#[test]
fn valid_corpus_files_have_no_errors() {
    for f in valid_corpus() {
        let (_, d) = parse(&f.text);
        assert!(errors(&d).is_empty(), "{}: {d:?}", f.name);
    }
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("journey") {
        let f = alp_testkit::corpus::list("journey")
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
        let (j, _) = parse(&f.text);
        let _ = writeln!(out, "== {}", f.name);
        if let Some(t) = &j.title {
            let _ = writeln!(out, "  title {:?}", t.text);
        }
        for t in &j.lead {
            let _ = writeln!(out, "  task {:?} {:?} {:?}", t.name, t.score, t.actors);
        }
        for s in &j.sections {
            let _ = writeln!(out, "  section {:?}", s.name);
            for t in &s.tasks {
                let _ = writeln!(out, "    task {:?} {:?} {:?}", t.name, t.score, t.actors);
            }
        }
        let names: Vec<&str> = j.actors.iter().map(|a| a.name.as_str()).collect();
        let _ = writeln!(out, "  actors {names:?}");
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/journey/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

#[test]
fn a_statement_may_share_the_header_line_and_edits_regenerate_the_body() {
    let src = "journey title My day\n    section Work\n      Code: 5: Me\n";
    let (m, d) = parse(src);
    assert!(d.iter().all(|d| d.severity != Severity::Error), "{d:?}");
    assert_eq!(m.title.as_ref().map(|t| t.text.as_str()), Some("My day"));
    assert!(m.header_inline);
    // Canonical output puts the title on its own line and parses back to the same model.
    let canon = m.serialize(&SerializeStyle::default());
    assert!(canon.starts_with("journey\n"), "{canon}");
    assert_eq!(parse(&canon).0.title.map(|t| t.text), Some("My day".to_owned()));
    // The planner declines (the engine regenerates the body instead).
    let task = m.tasks().next().map(|(_, _, t)| t.eid).expect("a task");
    let cmd = alp_core::model::ModelCommand::SetProperty {
        ids: vec![task],
        key: "score".into(),
        value: alp_core::model::PropValue::Int(3),
    };
    let mut b = alp_mermaid_common::cst::CstBuilder::new(src);
    b.token(alp_mermaid_common::cst::TokKind::Other, src.len());
    assert!(super::plan::plan(&m, &b.finish(), &cmd).is_none());
}

//! Parser, model and serializer tests for Timeline.

use super::model::Timeline;
use super::parser;
use super::syntax::Dir;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

pub(super) fn parse(src: &str) -> (Timeline, Vec<Diagnostic>) {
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
            let t = m
                .as_any()
                .downcast_ref::<Timeline>()
                .expect("a timeline")
                .clone();
            (t, out.diagnostics)
        }
        ParseOutcome::NotYetImplemented => panic!("timeline has a parser"),
    }
}

pub(super) fn canon(src: &str) -> String {
    parse(src).0.serialize(&SerializeStyle::default())
}

pub(super) fn errors(d: &[Diagnostic]) -> Vec<&'static str> {
    d.iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

#[test]
fn periods_events_and_continuations() {
    let (t, d) = parse("timeline\n    2002 : LinkedIn\n    2004 : Facebook : Google\n         : Flickr\n    2005\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.loose.len(), 3);
    let texts: Vec<&str> = t.loose[1].events.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["Facebook", "Google", "Flickr"]);
    assert!(t.loose[2].events.is_empty());
    assert!(!t.loose[1].spans.scattered);
}

#[test]
fn sections_group_the_periods_after_them() {
    let (t, d) = parse("timeline\n  title T\n  section A\n    1 : x\n    2 : y\n  section B\n    3 : z\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.title.as_ref().unwrap().text, "T");
    assert_eq!(t.sections.len(), 2);
    assert_eq!(t.sections[0].periods.len(), 2);
    assert_eq!(t.sections[1].periods[0].text, "3");
    assert!(t.loose.is_empty());
}

#[test]
fn canonical_form_is_four_space_and_idempotent() {
    let src = "timeline TD\n title X\n section S <br> two\n  2002 : A : B\n      : C\n  2003\n";
    let c1 = canon(src);
    assert_eq!(
        c1,
        "timeline TD\n    title X\n    section S <br> two\n        2002 : A\n            : B\n            : C\n        2003\n"
    );
    assert_eq!(canon(&c1), c1);
}

#[test]
fn direction_forms() {
    assert_eq!(parse("timeline LR\n").0.direction, Some(Dir::Lr));
    assert_eq!(parse("timeline td\n").0.direction, Some(Dir::Td));
    assert_eq!(parse("timeline\n").0.direction, None);
    let (_, d) = parse("timeline TB\n    2002 : x\n");
    assert_eq!(errors(&d), vec!["header-extra"]);
    let (_, d) = parse("timeline LR %% note\n    2002 : x\n");
    assert!(errors(&d).is_empty(), "{d:?}");
}

#[test]
fn colon_without_space_stays_in_the_event() {
    let (t, d) = parse("timeline\n    2002 : see http://x.y/z : second\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.loose[0].events[0].text, "see http://x.y/z");
    assert_eq!(t.loose[0].events[1].text, "second");
}

#[test]
fn a_hash_after_a_period_starts_a_comment() {
    let (t, d) = parse("timeline\n    C#dev : x\n    2 : C# and F#\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.loose[0].text, "C");
    assert!(t.loose[0].events.is_empty());
    assert!(t.loose[0].spans.hash_comment);
    assert_eq!(t.loose[1].events[0].text, "C# and F#");
}

#[test]
fn comments_blank_lines_and_crlf_are_fine() {
    let src = "timeline\r\n    %% c\r\n    % single\r\n    # hash\r\n\r\n    2002 : a : b\r\n    %% between\r\n         : c\r\n";
    let (t, d) = parse(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.loose[0].events.len(), 3);
    assert!(!t.loose[0].spans.scattered, "comments do not scatter");
}

#[test]
fn a_continuation_after_a_section_line_scatters_the_period() {
    let (t, d) = parse("timeline\n    2002 : x\n    section S\n        : y\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.loose[0].events.len(), 2);
    assert!(t.loose[0].spans.scattered);
    assert!(t.sections[0].periods.is_empty());
}

#[test]
fn errors_use_stable_codes() {
    for (src, code) in [
        ("timeline\n    : orphan\n", "orphan-event"),
        ("timeline\n    2002 : a :\n", "bad-event"),
        ("timeline\n    2002 :\n", "bad-event"),
        ("timeline\n    2002 :x\n", "bad-event"),
        ("timeline\n    2002 : : b\n", "empty-event"),
        ("timeline\n    section\n    2002 : x\n", "bad-section"),
        ("timeline\n    section A: b\n    2002 : x\n", "bad-section"),
        ("timeline\n    title\n    2002 : x\n", "empty-title"),
        ("timeline\ntimeline\n    2002 : x\n", "reserved-word"),
        ("timeline\n    timeline of things : x\n", "reserved-word"),
        ("timeline\n    accDescr {\n    unclosed\n", "unclosed-acc"),
    ] {
        let (_, d) = parse(src);
        assert!(errors(&d).contains(&code), "{src:?}: {d:?}");
    }
}

#[test]
fn keywords_in_any_case_and_period_look_alikes() {
    let (t, d) = parse("timeline\n    TITLE Big\n    SECTION s\n    sectional : x\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.title.as_ref().unwrap().text, "Big");
    assert_eq!(t.sections[0].name, "s");
    assert_eq!(t.sections[0].periods[0].text, "sectional");
}

#[test]
fn accessibility_statements_are_kept() {
    let src = "timeline\n    accTitle: T\n    accDescr {\n      d1\n      d2\n    }\n    title X\n    2002 : x\n";
    let (t, d) = parse(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert_eq!(t.acc.len(), 2);
    let c = canon(src);
    assert_eq!(
        c,
        "timeline\n    title X\n    accTitle: T\n    accDescr {\n      d1\n      d2\n    }\n    2002 : x\n"
    );
    assert_eq!(canon(&c), c);
}

#[test]
fn disable_multicolor_comes_from_the_config() {
    let (t, d) = parse("---\nconfig:\n  timeline:\n    disableMulticolor: true\n---\ntimeline\n    2002 : x\n");
    assert!(errors(&d).is_empty(), "{d:?}");
    assert!(t.disable_multicolor);
}

#[test]
fn validate_warns_about_hidden_periods_and_repeated_sections() {
    let (t, _) = parse("timeline\n    1 : a\n    section S\n    section S\n        2 : b\n");
    let codes: Vec<&str> = t.validate().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["period-before-section", "duplicate-section"]);
}

#[test]
fn every_prefix_parses_without_panic() {
    let src = "timeline TD\n  title é\n  section ü\n    ä : ö : x\n      : y\n  accDescr {\n a\n }\n";
    for (i, _) in src.char_indices() {
        let _ = parse(&src[..i]);
    }
}

#[test]
fn deep_and_long_inputs_do_not_recurse() {
    let mut src = String::from("timeline\n");
    for i in 0..5000 {
        src.push_str(&format!("{}p{i} : e\n", " ".repeat(i % 400)));
    }
    let (t, d) = parse(&src);
    assert!(errors(&d).is_empty());
    assert_eq!(t.loose.len(), 5000);
}

fn valid_corpus() -> Vec<alp_testkit::corpus::CorpusFile> {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("timeline")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    alp_testkit::corpus::list("timeline")
        .into_iter()
        .filter(|f| !invalid.contains(&f.name))
        .collect()
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let files = valid_corpus();
    assert!(files.len() >= 14, "the corpus is there: {}", files.len());
    for f in files {
        let (_, d) = parse(&f.text);
        assert!(errors(&d).is_empty(), "{}: {d:?}", f.name);
        let c1 = canon(&f.text);
        assert_eq!(canon(&c1), c1, "{}", f.name);
    }
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("timeline") {
        let f = alp_testkit::corpus::list("timeline")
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
        let (t, _) = parse(&f.text);
        let _ = writeln!(
            out,
            "== {} dir={:?} title={:?} multicolor_off={}",
            f.name,
            t.direction,
            t.title.as_ref().map(|t| &t.text),
            t.disable_multicolor
        );
        let period = |out: &mut String, ind: &str, p: &super::model::Period| {
            let _ = writeln!(out, "{ind}period {:?} {:?}", p.text, p.events.iter().map(|e| &e.text).collect::<Vec<_>>());
        };
        for p in &t.loose {
            period(&mut out, "  ", p);
        }
        for s in &t.sections {
            let _ = writeln!(out, "  section {:?}", s.name);
            for p in &s.periods {
                period(&mut out, "    ", p);
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/timeline/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

#[test]
fn a_title_may_share_the_header_line_and_edits_regenerate_the_body() {
    use alp_core::model::{DiagramModel, SerializeStyle};
    let src = "timeline title History\n    2002 : LinkedIn\n";
    let (m, d) = parse(src);
    assert!(errors(&d).is_empty(), "{d:?}");
    assert!(m.header_inline);
    let canon = m.serialize(&SerializeStyle::default());
    assert!(canon.starts_with("timeline\n") && canon.contains("title History"), "{canon}");
    let (again, d) = parse(&canon);
    assert!(errors(&d).is_empty() && !again.header_inline, "{d:?}");
}

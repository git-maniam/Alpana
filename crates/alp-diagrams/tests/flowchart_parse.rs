//! Flowchart parser through the public registry: the whole corpus parses into a lossless CST,
//! and arbitrary input never panics.

use alp_core::{DiagramKind, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;
use alp_testkit::corpus;
use proptest::prelude::*;
use serde_json::json;

fn kind() -> &'static dyn DiagramKind {
    alp_diagrams::registry()
        .by_header("flowchart")
        .expect("flowchart is registered")
}

fn run(src: &str) -> ParseOutput {
    let pre = parse_preamble(src);
    let empty = json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &kind().defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match kind().parse(&input) {
        ParseOutcome::Parsed(o) => o,
        ParseOutcome::NotYetImplemented => panic!("flowchart must implement parse"),
    }
}

fn check_lossless(label: &str, src: &str) -> ParseOutput {
    let out = run(src);
    if src.len() <= 10 * 1024 * 1024 {
        let cst = out
            .cst
            .as_ref()
            .unwrap_or_else(|| panic!("{label}: no CST"));
        cst.verify().unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(cst.to_text(), src, "{label}: CST text differs");
        assert!(out.model.is_some(), "{label}: no model");
    }
    out
}

fn is_flowchart(src: &str) -> bool {
    let pre = parse_preamble(src);
    let first = src[pre.body_start.min(src.len())..]
        .split(|c: char| c.is_whitespace() || c == ';')
        .next()
        .unwrap_or("");
    alp_diagrams::registry()
        .by_header(first)
        .is_some_and(|k| k.id() == kind().id())
}

#[test]
fn every_flowchart_corpus_file_parses_losslessly_without_errors() {
    let files = corpus::list("flowchart");
    assert!(files.len() > 100, "corpus missing? {} files", files.len());
    let mut failures = Vec::new();
    for f in &files {
        let label = format!("flowchart/{}", f.name);
        let out = check_lossless(&label, &f.text);
        let errs: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        if !errs.is_empty() {
            failures.push(format!(
                "{label}: {:?}",
                errs.iter()
                    .map(|d| (&d.code, &f.text[d.span.clone()], &d.message))
                    .collect::<Vec<_>>()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_corpus_file_that_detects_as_flowchart_parses_losslessly() {
    let mut n = 0;
    for f in corpus::all() {
        if f.kind == "flowchart" || !is_flowchart(&f.text) {
            continue;
        }
        check_lossless(&format!("{}/{}", f.kind, f.name), &f.text);
        n += 1;
    }
    eprintln!("{n} non-flowchart-folder files detected as flowchart");
}

#[test]
fn corpus_of_other_types_never_panics_as_flowchart() {
    for f in corpus::all() {
        check_lossless(&format!("{}/{}", f.kind, f.name), &f.text);
    }
}

const SOUP: &[&str] = &[
    "flowchart TD\n",
    "graph LR;",
    "A",
    "B",
    "-->",
    "---",
    "-.->",
    "==>",
    "~~~",
    "--",
    "-- ",
    " ",
    "\n",
    "  ",
    ";",
    "&",
    "[",
    "]",
    "(",
    ")",
    "((",
    "))",
    "{",
    "}",
    "{{",
    ">",
    "|",
    "\"",
    "'",
    "@{",
    "@",
    "e1@",
    ":::",
    "x",
    "o",
    "<",
    "subgraph ",
    "end",
    "direction ",
    "classDef ",
    "class ",
    "style ",
    "linkStyle ",
    "click ",
    "href ",
    "call ",
    "accTitle: ",
    "accDescr {",
    "%%",
    "é",
    "日本",
    "shape: ",
    "label: ",
    ",",
    ":",
    "#",
    "0",
    "\r\n",
    "\t",
    "/",
    "\\",
    "[/",
    "/]",
    "([",
    "])",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn token_soup_never_panics_and_stays_lossless(parts in proptest::collection::vec(proptest::sample::select(SOUP), 0..80)) {
        let src: String = std::iter::once("flowchart TD\n").chain(parts.into_iter()).collect();
        check_lossless("soup", &src);
    }

    #[test]
    fn arbitrary_text_never_panics(src in "\\PC{0,300}") {
        check_lossless("text", &format!("flowchart TD\n{src}"));
        check_lossless("bare", &src);
    }
}

//! Unit tests of the state diagram kind: parser, canonical text, element model and the corpus
//! snapshot. Minimal-edit tests are in `tests_plan.rs`.

use super::derive::Elem;
use super::model::StateDiagram;
use super::parser;
use alp_core::{DiagramModel, ElementId, ParseInput, ParseOutcome, SerializeStyle};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

pub(super) struct Parsed {
    pub m: StateDiagram,
    pub cst: Cst,
    pub diags: Vec<Diagnostic>,
}

impl Parsed {
    pub fn errors(&self) -> Vec<&'static str> {
        self.diags.iter().filter(|d| d.severity == Severity::Error).map(|d| d.code).collect()
    }
}

pub(super) fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(ConfigSources { frontmatter: &empty, directives: &empty, site: &empty }, &super::KIND.defaults());
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(o) => {
            let m = o.model.expect("model");
            let m = m.as_any().downcast_ref::<StateDiagram>().expect("state diagram").clone();
            Parsed { m, cst: o.cst.expect("cst"), diags: o.diagnostics }
        }
        ParseOutcome::NotYetImplemented => panic!("parse"),
    }
}

pub(super) fn canon(src: &str) -> (String, usize) {
    let p = parse(src);
    let n = p.errors().len();
    (p.m.serialize(&SerializeStyle::default()), n)
}

pub(super) fn eid(m: &StateDiagram, name: &str) -> ElementId {
    m.d.states.get(name).unwrap_or_else(|| panic!("no state {name}")).eid
}

/// The element ids of all transitions, in source order.
pub(super) fn transitions(m: &StateDiagram) -> Vec<ElementId> {
    m.d.elems.iter().filter(|(_, e)| matches!(e, Elem::Trans(..))).map(|(i, _)| *i).collect()
}

/// The element ids of all elements of a kind, in source order.
pub(super) fn of_kind(m: &StateDiagram, kind: &str) -> Vec<ElementId> {
    m.d.refs.iter().filter(|r| r.kind.0 == kind).map(|r| r.id).collect()
}

fn summary(m: &StateDiagram) -> String {
    let name = |id: ElementId| m.d.refs.iter().find(|r| r.id == id).map_or("?".to_string(), |r| r.mermaid_id.clone().unwrap_or_else(|| format!("<{}>", r.layout_key)));
    let mut out = String::new();
    for r in &m.d.refs {
        let parent = r.parent.map_or("-".to_string(), name);
        let ends = r.ends.map_or(String::new(), |(a, b)| format!(" {} => {}", name(a), name(b)));
        out.push_str(&format!(
            "  {} {} {:?} in {}{}\n",
            r.kind.0,
            r.mermaid_id.as_deref().unwrap_or(&r.layout_key),
            r.label,
            parent,
            ends
        ));
    }
    out
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let mut failures = Vec::new();
    for file in alp_testkit::corpus::list("state") {
        let (s1, e1) = canon(&file.text);
        if e1 > 0 {
            failures.push(format!("{}: {e1} parse errors", file.name));
            continue;
        }
        let (s2, e2) = canon(&s1);
        if e2 > 0 || s1 != s2 {
            failures.push(format!("{}: errors={e2} stable={}\n--- first\n{s1}\n--- second\n{s2}", file.name, s1 == s2));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The element summary of every corpus document, kept in `snapshots/corpus_summary.txt` (the
/// crate has no `insta` dependency). Review the diff after a change; regenerate with
/// `ALPANA_UPDATE_SNAPSHOTS=1 cargo test -p alp-diagrams state::`.
#[test]
fn corpus_model_summary_snapshot() {
    let mut out = String::new();
    for file in alp_testkit::corpus::list("state") {
        let p = parse(&file.text);
        out.push_str(&format!("== {} ({} errors, {} warnings)\n", file.name, p.errors().len(), p.diags.len() - p.errors().len()));
        out.push_str(&summary(&p.m));
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/state/snapshots/corpus_summary.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
        std::fs::write(path, &out).unwrap();
    }
    let want = std::fs::read_to_string(path).expect("run with ALPANA_UPDATE_SNAPSHOTS=1 to create the snapshot");
    assert!(want == out, "the corpus summary changed; review it, then regenerate the snapshot\n{out}");
}

#[test]
fn the_start_and_end_marks_belong_to_their_level() {
    let p = parse("stateDiagram-v2\n    [*] --> A\n    state B {\n        [*] --> C\n        C --> [*]\n    }\n    A --> [*]\n");
    assert!(p.errors().is_empty());
    assert_eq!(of_kind(&p.m, "start").len(), 2);
    assert_eq!(of_kind(&p.m, "end").len(), 2);
    let keys: Vec<&str> = p.m.d.refs.iter().filter(|r| r.kind.0 == "start" || r.kind.0 == "end").map(|r| r.layout_key.as_str()).collect();
    assert_eq!(keys, ["[*]start:root", "[*]start:B", "[*]end:B", "[*]end:root"]);
}

#[test]
fn concurrency_regions_become_region_elements() {
    let src = "stateDiagram-v2\n    state Active {\n        [*] --> N\n        --\n        [*] --> C\n    }\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.errors());
    let regions = of_kind(&p.m, "region");
    assert_eq!(regions.len(), 2);
    let active = eid(&p.m, "Active");
    assert!(p.m.d.refs.iter().filter(|r| r.kind.0 == "region").all(|r| r.parent == Some(active) && r.is_container));
    let n = p.m.d.refs.iter().find(|r| r.mermaid_id.as_deref() == Some("N")).unwrap();
    let c = p.m.d.refs.iter().find(|r| r.mermaid_id.as_deref() == Some("C")).unwrap();
    assert_eq!(n.parent, Some(regions[0]));
    assert_eq!(c.parent, Some(regions[1]));
    assert_eq!(canon(src).0, src);
}

#[test]
fn a_trailing_empty_region_is_an_error_like_in_mermaid() {
    let p = parse("stateDiagram-v2\n    state A {\n        x\n        --\n    }\n");
    assert_eq!(p.errors(), ["empty-region"]);
}

#[test]
fn a_block_note_keeps_its_lines() {
    let src = "stateDiagram-v2\n    A --> B\n    note right of A\n        first line\n        second: with colon\n    end note\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.errors());
    let note = p.m.d.refs.iter().find(|r| r.kind.0 == "note").unwrap();
    assert_eq!(note.label, "first line\nsecond: with colon");
    assert_eq!(canon(src).0, src);
}

#[test]
fn a_single_line_note_with_a_colon_is_written_as_a_block() {
    let src = "stateDiagram-v2\n    A --> B\n    note left of B : a: b\n";
    let p = parse(src);
    assert!(p.errors().is_empty());
    let out = canon(src).0;
    assert_eq!(out, "stateDiagram-v2\n    A --> B\n    note left of B : a: b\n".replace(" : a: b", "\n        a: b\n    end note"));
    assert!(canon(&out).1 == 0);
}

#[test]
fn keywords_are_case_insensitive_and_both_headers_work() {
    let p = parse("stateDiagram\n    STATE X {\n        direction lr\n    }\n    NOTE LEFT OF X : n\n");
    assert!(p.errors().is_empty(), "{:?}", p.errors());
    assert_eq!(canon("stateDiagram\n    STATE X {\n        direction lr\n    }\n").0, "stateDiagram\n    state X {\n        direction LR\n    }\n");
}

#[test]
fn descriptions_join_into_a_multi_line_label() {
    let p = parse("stateDiagram-v2\n    A : first\n    A : second\n");
    let a = eid(&p.m, "A");
    assert_eq!(p.m.property(a, "label"), Some(alp_core::PropValue::Str("first\nsecond".into())));
}

#[test]
fn a_state_belongs_to_the_last_composite_that_mentions_it() {
    let p = parse("stateDiagram-v2\n    state X {\n        a\n    }\n    state Y {\n        a\n    }\n    a --> b\n");
    let a = p.m.d.refs.iter().find(|r| r.mermaid_id.as_deref() == Some("a")).unwrap();
    assert_eq!(a.parent, Some(eid(&p.m, "Y")));
    let b = p.m.d.refs.iter().find(|r| r.mermaid_id.as_deref() == Some("b")).unwrap();
    assert_eq!(b.parent, None);
}

#[test]
fn bad_statements_are_errors_kept_verbatim() {
    let src = "stateDiagram-v2\n    A --> B\n    state X <<bogus>>\n    B --> C\n";
    let p = parse(src);
    assert_eq!(p.errors(), ["bad-stereotype"]);
    assert_eq!(p.cst.to_text(), src, "the CST is lossless");
    assert_eq!(p.m.serialize(&SerializeStyle::default()), src, "the bad line is kept");
}

#[test]
fn adjacent_statements_on_one_line_are_valid() {
    let p = parse("stateDiagram-v2\n    what is this\n    c --> d e --> f\n");
    assert!(p.errors().is_empty());
    assert_eq!(p.m.d.states.len(), 7);
    assert_eq!(canon("stateDiagram-v2\n    c --> d e --> f\n").0, "stateDiagram-v2\n    c --> d\n    e --> f\n");
}

#[test]
fn nesting_deeper_than_the_limit_is_reported_without_overflowing_the_stack() {
    let mut src = String::from("stateDiagram-v2\n");
    for i in 0..1_200 {
        src.push_str(&format!("state s{i} {{\n"));
    }
    src.push_str("leaf\n");
    for _ in 0..1_200 {
        src.push_str("}\n");
    }
    let p = parse(&src);
    assert!(p.errors().contains(&"nesting-too-deep"), "{:?}", p.errors().iter().take(3).collect::<Vec<_>>());
    assert_eq!(p.cst.to_text(), src);
    let _ = p.m.serialize(&SerializeStyle::default());
}

#[test]
fn input_over_the_size_limit_is_refused() {
    let big = format!("stateDiagram-v2\n{}", "a --> b\n".repeat(1_400_000));
    assert!(big.len() > 10 * 1024 * 1024);
    let pre = parse_preamble(&big);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(ConfigSources { frontmatter: &empty, directives: &empty, site: &empty }, &super::KIND.defaults());
    let input = ParseInput { src: &big, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    let ParseOutcome::Parsed(o) = parser::parse(&input) else { panic!() };
    assert!(o.model.is_none());
    assert_eq!(o.diagnostics[0].code, "input-too-large");
}

#[test]
fn every_prefix_of_every_corpus_file_parses_without_panicking() {
    for file in alp_testkit::corpus::list("state").iter().filter(|f| f.text.len() < 2_000) {
        for (i, _) in file.text.char_indices() {
            let p = parse(&file.text[..i]);
            let _ = p.m.serialize(&SerializeStyle::default());
        }
    }
}

#[test]
fn the_palette_and_icons_agree() {
    use alp_core::DiagramKind;
    let pal = super::State.palette();
    assert!(!pal.sections.is_empty());
    for item in pal.sections.iter().flat_map(|s| &s.items) {
        assert!(item.id.contains(':'), "{}", item.id);
        let sc = super::State.icon_scene(&item.icon_shape);
        assert!(sc.is_some_and(|s| !s.is_empty()), "no icon for {}", item.icon_shape);
    }
    for t in super::State.templates() {
        let p = parse(t.source);
        assert!(p.errors().is_empty(), "{}: {:?}", t.name, p.errors());
        assert_eq!(canon(t.source).0, t.source, "{} is canonical", t.name);
    }
}

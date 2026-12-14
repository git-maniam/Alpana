//! Round-trip tests of the Packet kind: parser, serializer, corpus, grammar edge cases,
//! snapshot. Minimal-edit tests are in `tests_edits.rs`; the shared conformance suites run from
//! `alp-sync`.

use super::model::Packet;
use super::parser;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;
use std::fmt::Write as _;

/// A parsed document: model, CST and the error codes.
pub(super) struct Parsed {
    pub m: Packet,
    pub cst: Cst,
    pub errors: Vec<String>,
}

pub(super) fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &serde_json::Value::Null,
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
            let errors = o
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| d.code.to_string())
                .collect();
            let model = o.model.expect("model");
            let m = model.as_any().downcast_ref::<Packet>().expect("a Packet").clone();
            Parsed {
                m,
                cst: o.cst.expect("cst"),
                errors,
            }
        }
        ParseOutcome::NotYetImplemented => panic!("the Packet kind parses"),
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
    let invalid: Vec<String> = alp_testkit::corpus::invalid("packet")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut n = 0;
    for file in alp_testkit::corpus::list("packet") {
        if invalid.contains(&file.name) {
            continue;
        }
        let (c1, errs) = canon(&file.text);
        assert!(errs.is_empty(), "{}: {errs:?}", file.name);
        let pre = parse_preamble(&file.text);
        let regen = format!("{}{c1}", &file.text[..pre.body_start]);
        let (c2, errs2) = canon(&regen);
        assert!(errs2.is_empty(), "{}: {errs2:?}\n{regen}", file.name);
        assert_eq!(c1, c2, "{} is not idempotent", file.name);
        n += 1;
    }
    assert!(n >= 4, "{n} corpus files");
}

#[test]
fn invalid_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("packet") {
        let f = alp_testkit::corpus::list("packet")
            .into_iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("{name} exists"));
        assert!(codes(&f.text).contains(&code.to_string()), "{name}: {:?}", codes(&f.text));
    }
}

#[test]
fn bits_are_checked_like_mermaid() {
    assert_eq!(codes("packet\n0-7: \"a\"\n16-23: \"b\"\n"), ["not-contiguous"]);
    assert_eq!(codes("packet\n0-7: \"a\"\n4-11: \"b\"\n"), ["not-contiguous"]);
    assert_eq!(codes("packet\n8-15: \"a\"\n"), ["not-contiguous"]);
    assert_eq!(codes("packet\n7-0: \"a\"\n"), ["bad-range"]);
    assert_eq!(codes("packet\n+0: \"a\"\n"), ["zero-bits"]);
    assert!(codes("packet\n0-0: \"a\"\n+8: \"b\"\n").is_empty());
    assert!(codes("packet\n+8: \"a\"\n8-15: \"b\"\n").is_empty());
    assert!(codes("packet\n").is_empty());
    assert_eq!(codes("packet\n0-99999: \"a\"\n"), ["bit-too-large"]);
}

#[test]
fn lexer_level_errors() {
    for src in [
        "packet\n0-7: foo\n",
        "packet\n-1: \"a\"\n",
        "packet\n0--7: \"a\"\n",
        "packet\n0-7: \"a\" 8-15: \"b\"\n",
        "packet\n0-7: \"a\"; 8-15: \"b\"\n",
        "packet\n# comment\n0-7: \"a\"\n",
        "packet\n00-07: \"a\"\n",
        "packet:\n0-7: \"a\"\n",
        "PACKET\n0-7: \"a\"\n",
        "packet\naccTitle T\n",
        "packet\n0-7: \"open\n",
    ] {
        assert!(!codes(src).is_empty(), "{src:?} must be an error");
    }
}

#[test]
fn lenient_forms_parse() {
    for src in [
        "packet\n0-7 : \"a\"\n8 - 15 : \"b\"\n",
        "packet\n+ 8: \"a\"\n",
        "packet\n0-7: 'single'\n",
        "packet\n0-7:\"a\"%% c\n",
        "packet title X\n0-7: \"a\"\n",
        "packet-beta\n0-7: \"a\"\n",
        "packet\n\t0-7:\t\"a\"\n",
        "packet\r\n0-7: \"a\"\r\n+8: \"b\"\r\n",
        "packet\n0-7: \"\"\n",
        "packet\naccDescr {\n multi\n}\n0-7: \"a\"\n",
        "packet\naccTitle: T\naccDescr: D\n0-7: \"a\"\n",
    ] {
        assert!(codes(src).is_empty(), "{src:?}: {:?}", codes(src));
    }
}

#[test]
fn title_rules() {
    let p = parse("packet\ntitle A\n0-7: \"a\"\ntitle B %% c\n");
    assert_eq!(p.m.title.as_ref().map(|t| t.text.as_str()), Some("B"));
    let p = parse("packet title Inline\n0-7: \"a\"\n");
    let t = p.m.title.expect("title");
    assert!(t.inline);
    assert_eq!(t.text, "Inline");
    assert_eq!(parse("packet\ntitle\n").m.title.map(|t| t.text), Some(String::new()));
}

#[test]
fn escapes_round_trip() {
    let (c, e) = canon("packet\n0-7: \"a \\\" b \\\\ c \\n d\"\n");
    assert!(e.is_empty());
    assert_eq!(c, "packet\n    0-7: \"a \\\" b \\\\ c \\n d\"\n");
    let p = parse("packet\n0-7: 'it''s'\n");
    assert!(!p.errors.is_empty() || p.m.fields[0].label == "it");
}

#[test]
fn config_comes_from_the_effective_config() {
    let p = parse(
        "---\nconfig:\n  packet:\n    bitsPerRow: 16\n    showBits: false\n    bitOrder: descending\n---\npacket\n0-7: \"a\"\n",
    );
    assert_eq!(p.m.bits_per_row, 16);
    assert!(!p.m.show_bits);
    assert!(p.m.descending);
    let d = parse("packet\n0-7: \"a\"\n").m;
    assert_eq!((d.bits_per_row, d.show_bits, d.descending), (32, true, false));
}

#[test]
fn hostile_input_stays_linear_and_panic_free() {
    let mut src = String::from("packet\n");
    for _ in 0..20_000 {
        src.push_str("accDescr {\n");
    }
    assert!(!canon(&src).1.is_empty());
    let src = format!("packet\n0-7: \"{}\n", "\\".repeat(100_000));
    assert!(!canon(&src).1.is_empty());
    let src = format!("packet\n{}", "+1: \"x\"\n".repeat(20_000));
    let (out, errors) = canon(&src);
    assert!(errors.is_empty() && out.lines().count() == 20_001);
    // Every prefix of a document parses without panicking.
    let doc = "---\nconfig:\n  packet:\n    bitsPerRow: 8\n---\npacket\ntitle \u{e9}\n0-3: \"\u{2713}\"\n+4: \"b\" %% c\n";
    for (i, _) in doc.char_indices() {
        let _ = parse(&doc[..i]);
    }
}

#[test]
fn oversized_input_is_refused() {
    let src = format!("packet\n0-7: \"{}\"\n", "x".repeat(11 * 1024 * 1024));
    let pre = parse_preamble(&src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src: &src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(o) = parser::parse(&input) else {
        panic!("parses")
    };
    assert!(o.diagnostics.iter().any(|d| d.code == "input-too-large"));
}

#[test]
fn cst_is_lossless() {
    for f in alp_testkit::corpus::list("packet") {
        let p = parse(&f.text);
        assert_eq!(p.cst.to_text(), f.text, "{}", f.name);
        p.cst.verify().expect("cst invariants");
    }
}

/// A committed text snapshot of what the parser makes of every valid corpus file. Review the
/// diff against the docs page when it changes; `ALPANA_UPDATE_SNAPSHOTS=1` rewrites it.
#[test]
fn corpus_model_snapshot() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("packet")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut out = String::new();
    for file in alp_testkit::corpus::list("packet") {
        if invalid.contains(&file.name) {
            continue;
        }
        let p = parse(&file.text);
        let _ = writeln!(out, "== {}", file.name);
        let _ = writeln!(
            out,
            "  {} bitsPerRow={} showBits={} {}",
            p.m.header,
            p.m.bits_per_row,
            p.m.show_bits,
            if p.m.descending { "descending" } else { "ascending" }
        );
        if let Some(t) = &p.m.title {
            let _ = writeln!(out, "  title {:?}", t.text);
        }
        for f in &p.m.fields {
            let _ = writeln!(out, "  {:>4}..{:<4} {:?} ({:?})", f.start, f.end(), f.label, f.notation);
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/packet/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().expect("dir")).expect("mkdir");
        std::fs::write(&path, &out).expect("write");
    }
    let want = std::fs::read_to_string(&path).expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

#[test]
fn a_wrapped_field_has_one_part_per_row() {
    use super::layout::auto_layout;
    let p = parse("packet\n0-7: \"a\"\n8-39: \"wide\"\n40-47: \"b\"\n");
    let geo = auto_layout(&p.m, &opts());
    let wide = p.m.fields[1].eid;
    let parts = &geo.parts[&wide];
    assert_eq!(parts.len(), 2, "bits 8-39 cover two rows of 32");
    assert_eq!(geo.rects[&wide], parts[1], "the rectangle is the last row");
    assert!(parts[0].y1 <= parts[1].y0);
    assert!(geo.contains(wide, parts[0].center()), "a click on the first row hits");
    assert!(geo.contains(wide, parts[1].center()));
    assert!(!geo.parts.contains_key(&p.m.fields[0].eid), "one-row fields have no parts");
    assert!(!geo.contains(p.m.fields[0].eid, parts[0].center()));
}

fn opts() -> alp_core::layout::LayoutOptions<'static> {
    static G: std::sync::OnceLock<alp_core::Geometry> = std::sync::OnceLock::new();
    static M: alp_render::text::ApproxMeasurer = alp_render::text::ApproxMeasurer;
    alp_core::layout::LayoutOptions {
        measurer: &M,
        node_spacing: 50.0,
        rank_spacing: 50.0,
        fixed: G.get_or_init(alp_core::Geometry::default),
        place: &[],
    }
}

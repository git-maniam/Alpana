//! Round-trip tests of the Event Modeling kind: parser, serializer, corpus, grammar quirks of
//! Mermaid 12.3, layout and snapshot. Minimal-edit tests are in `tests_edits.rs`; the shared
//! conformance suites run from `alp-sync`.

use super::layout;
use super::model::EventModeling;
use super::parser;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;
use alp_render::text::ApproxMeasurer;
use std::fmt::Write as _;

/// A parsed document: model, CST and the diagnostic codes.
pub(super) struct Parsed {
    pub m: EventModeling,
    pub cst: Cst,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub(super) fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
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
                .downcast_ref::<EventModeling>()
                .expect("an EventModeling model")
                .clone();
            Parsed {
                m,
                cst: o.cst.expect("cst"),
                errors,
                warnings,
            }
        }
        ParseOutcome::NotYetImplemented => panic!("the Event Modeling kind parses"),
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
    let invalid: Vec<String> = alp_testkit::corpus::invalid("eventmodeling")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut failures = Vec::new();
    let mut n = 0;
    for file in alp_testkit::corpus::list("eventmodeling") {
        if invalid.contains(&file.name) {
            continue;
        }
        n += 1;
        let (s1, e1) = canon(&file.text);
        let (s2, e2) = canon(&s1);
        if !e1.is_empty() || !e2.is_empty() || s1 != s2 {
            failures.push(format!(
                "{}: {e1:?} {e2:?}\n--- first\n{s1}\n--- second\n{s2}",
                file.name
            ));
        }
        // The CST covers the text exactly.
        let p = parse(&file.text);
        assert_eq!(p.cst.verify(), Ok(()), "{}", file.name);
        assert_eq!(p.cst.to_text(), file.text, "{}", file.name);
    }
    assert!(n >= 24, "the corpus is there: {n} files");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("eventmodeling") {
        let file = alp_testkit::corpus::list("eventmodeling")
            .into_iter()
            .find(|f| f.name == name)
            .expect(&name);
        let p = parse(&file.text);
        assert!(p.errors.contains(&code), "{name}: {:?}", p.errors);
    }
}

/// Inputs Mermaid 12.3's parser accepts and rejects, from probes with the pinned `mmdc`
/// (a rejected input draws a "Syntax error in text" SVG; only a duplicate frame number throws).
#[test]
fn grammar_follows_mermaid() {
    for ok in [
        "eventmodeling\ntf 1 ui A\ntf 2 cmd B ->> 1\n",
        "eventmodeling\ntf 01 ui A tf 02 cmd B\n",
        "eventmodeling\ntf 01 ui A.B.C\n",
        "eventmodeling\ntf 01 ui A \"some text\"\n",
        "eventmodeling\ntf 01 ui A 'some text'\n",
        "eventmodeling\ntf 01 ui A `json`{ \"a\": 1 }\n",
        "eventmodeling\ntf 01 ui A\nnote 01 {\n  hello\n}\n",
        "eventmodeling\nentity C\ntf 01 ui A\ngwt 01 given cmd C then evt C\n",
        "eventmodeling\n",
        "eventmodeling\n// a\n/* b\nc */\n%% d\ntf 01 ui A %% e\n",
        "eventmodeling\ntf 01 ui A ->> 02\ntf 02 rmo B\n",
        "eventmodeling\ntf 01 ui A [[Nope]]\n",
        "eventmodeling\ntf 01 ui A [[D]]\ndata D `json` {\n  \"a\": 1\n}\n",
        "eventmodeling\ntf 01 ui A [[D]] { x: 1 }\ndata D {\n  a: 1\n}\n",
        "eventmodeling\ntf 02 ui B ->> 01 { z: 1 }\ntf 01 rmo A\n",
        "eventmodeling\n\ttf\t01\tui\tA\n",
        "eventmodeling\r\ntf 01 ui A\r\ntf 02 cmd B\r\n",
        "eventmodeling\ntf 01 ui _a1_B\n",
        "eventmodeling\ntf 01 ui uiA\ntf 02 ui tfoo\ntf 03 ui evtX\n",
        "eventmodeling   \ntf 01 ui A\n",
        "eventmodeling\ntf 01 ui A [[D]]\ndata D {   \n  a: 1\n}\n",
        "eventmodeling\ntf 01 ui A [[D]]\ndata D {\n}\n",
        "eventmodeling\ntf 01 ui A [[D]]\ndata D {\n  a\n} tf 02 cmd B\n",
        "eventmodeling\ntf 01\n  ui\n  A\ntf 02 cmd B\n  ->> 01\n",
        "eventmodeling\ntf 02 cmd B->>01\ntf 01 ui A\n",
        "eventmodeling\ntf 999 ui A\ntf 000 cmd B\n",
        "eventmodeling\ntf 01 ui A\ndata D {\n  a: 1\n}\ndata D {\n  b: 2\n}\n",
    ] {
        assert!(errors(ok).is_empty(), "{ok:?}: {:?}", errors(ok));
    }
    for (bad, code) in [
        ("eventmodeling\ntf 01 ui A\ntf 01 cmd B\n", "duplicate-frame"),
        ("eventmodeling\ntf 0001 ui A\n", "bad-frame-number"),
        ("eventmodeling\ntf ui A\n", "bad-frame-number"),
        ("eventmodeling\nTF 01 ui A\n", "bad-statement"),
        ("eventmodeling\ntf 01 UI A\n", "bad-frame-type"),
        ("eventmodeling\ntf 01 ui evt\n", "bad-entity"),
        ("eventmodeling\ntf 01 ui text\n", "bad-entity"),
        ("eventmodeling\ntf 01 ui title\n", "bad-entity"),
        ("eventmodeling\ntf 01 ui data\n", "bad-entity"),
        ("eventmodeling\ntf 01 ui My-Name\n", "bad-statement"),
        ("eventmodeling\ntf 01 ui Caf\u{e9}\n", "bad-statement"),
        ("eventmodeling\ntf 01 ui A {\ntf 02 cmd B\n", "bad-inline"),
        ("eventmodeling\ntf 01 ui A { a } extra\n", "bad-statement"),
        ("eventmodeling\ntf 01 ui A [[D]] ->> 02\n", "bad-statement"),
        ("eventmodeling\ntf 01 ui A [[D]]\ndata D {\n  a: 1\n  }\n", "unterminated-data"),
        ("eventmodeling\ntf 01 ui A [[D]]\ndata D { a: 1 }\n", "bad-data-block"),
        ("eventmodeling\ndata evt {\n}\n", "bad-data-name"),
        ("eventmodeling\ntitle Cart flow\ntf 01 ui A\n", "unsupported-title"),
        ("eventmodeling\naccTitle: x\ntf 01 ui A\n", "unsupported-title"),
        ("eventmodeling;\ntf 01 ui A\n", "bad-statement"),
        ("flowchart TD\n    A\n", "missing-header"),
        ("eventmodeling\n/* open\ntf 01 ui A\n", "unterminated-comment"),
        ("eventmodeling\ntf 01 ui A `nope`{ a }\n", "bad-data-type"),
    ] {
        assert!(errors(bad).iter().any(|c| c == code), "{bad:?}: {:?}", errors(bad));
    }
}

#[test]
fn warnings_flag_what_mermaid_draws_anyway() {
    let p = parse("eventmodeling\ntf 01 ui A\ntf 02 evt B ->> 01 ->> 99 [[Nope]]\n");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    for code in ["bad-source-type", "unknown-frame", "unknown-data"] {
        assert!(p.warnings.iter().any(|c| c == code), "{code}: {:?}", p.warnings);
    }
    let p = parse("eventmodeling\ntf 01 ui A\ndata D {\n}\ndata D {\n}\nnote 07 {\n}\n");
    assert!(p.warnings.iter().any(|c| c == "duplicate-data"), "{:?}", p.warnings);
    assert!(p.warnings.iter().any(|c| c == "unknown-frame"), "{:?}", p.warnings);
}

#[test]
fn frames_keep_their_own_spelling() {
    let src = "eventmodeling\ntimeframe 01 ui A\ntf 02 command B\nrf 03 event X.Y [[D]] `md`'t'\n";
    let p = parse(src);
    assert!(p.m.relaxed);
    let f = &p.m.frames[2];
    assert!(f.reset() && f.namespace() == Some("X") && f.name() == "Y");
    assert_eq!(f.inline.as_ref().and_then(|i| i.ty.as_deref()), Some("md"));
    assert_eq!(
        canon(src).0,
        "eventmodeling\n    timeframe 01 ui A\n    tf 02 command B\n    rf 03 event X.Y [[D]] `md`'t'\n"
    );
}

#[test]
fn data_blocks_end_at_the_first_line_starting_with_a_brace() {
    let src = "eventmodeling\ntf 01 ui A [[D]]\ndata D `json` {\n  {\n    \"a\": 1\n  }\n}\ntf 02 cmd B\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.m.data[0].body, "  {\n    \"a\": 1\n  }");
    assert_eq!(p.m.data[0].ty.as_deref(), Some("json"));
    assert_eq!(p.m.frames.len(), 2);
    // An unterminated block is searched for once, however many open.
    let many = "eventmodeling\n".to_owned() + &"data D {\n".repeat(20_000);
    let p = parse(&many);
    assert!(!p.errors.is_empty());
}

#[test]
fn hostile_input_does_not_panic() {
    for src in [
        "eventmodeling\ntf",
        "eventmodeling\ntf 01",
        "eventmodeling\ntf 01 ui",
        "eventmodeling\ntf 01 ui A.",
        "eventmodeling\ntf 01 ui A ->>",
        "eventmodeling\ntf 01 ui A [[",
        "eventmodeling\ntf 01 ui A `",
        "eventmodeling\ntf 01 ui A `json`",
        "eventmodeling\ntf 01 ui A {",
        "eventmodeling\ndata",
        "eventmodeling\ndata D {",
        "eventmodeling\ndata D `x",
        "eventmodeling\nnote",
        "eventmodeling\ngwt 01 given",
        "eventmodeling\n\u{feff}\u{0}\u{1f600}",
        "\u{e9}",
        "",
    ] {
        let _ = parse(src);
    }
    let long = format!("eventmodeling\ntf 01 ui {}\n", "A".repeat(100_000));
    assert!(parse(&long).errors.is_empty());
}

/// Every valid corpus document summarised, compared with `eventmodeling/corpus.snap`. Set
/// `ALPANA_UPDATE_SNAPSHOT=1` to rewrite it after a reviewed change.
#[test]
fn corpus_model_summary_matches_the_snapshot() {
    let invalid = alp_testkit::corpus::invalid("eventmodeling");
    let mut out = String::new();
    for file in alp_testkit::corpus::list("eventmodeling") {
        if invalid.iter().any(|(f, _)| *f == file.name) {
            continue;
        }
        let p = parse(&file.text);
        let m = &p.m;
        let frames: Vec<String> = m
            .frames
            .iter()
            .map(|f| {
                format!(
                    "{}{}:{}:{}",
                    if f.reset() { "!" } else { "" },
                    f.number,
                    f.ty.compact(),
                    f.entity
                )
            })
            .collect();
        let arrows: usize = m.frames.iter().map(|f| f.refs.len()).sum();
        let l = layout::compute(m, &ApproxMeasurer);
        let _ = writeln!(
            out,
            "{}: frames=[{}] arrows={arrows} inferred={} data={} other={} lanes={} warnings={:?}",
            file.name,
            frames.join(" "),
            l.inferred.len(),
            m.data.len(),
            m.other.len(),
            l.lanes.len(),
            p.warnings
        );
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/eventmodeling/corpus.snap");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOT").is_some() {
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(out, want, "review the diff, then run with ALPANA_UPDATE_SNAPSHOT=1");
}

// ---- layout ------------------------------------------------------------------------------------

fn laid_out(src: &str) -> (EventModeling, layout::Layout) {
    let m = parse(src).m;
    let l = layout::compute(&m, &ApproxMeasurer);
    (m, l)
}

#[test]
fn frames_flow_in_source_order_not_number_order() {
    // Corpus 010: frames 03, 02, 04 (Mermaid draws them in source order).
    let (m, l) = laid_out("eventmodeling\ntf 03 evt ItemAdded\ntf 02 rmo CartItems\ntf 04 ui CartUI\n");
    assert_eq!(m.frames[0].number, "03");
    assert!(l.frames[0].x0 < l.frames[1].x0 && l.frames[1].x0 < l.frames[2].x0);
    // Different lanes: the next box starts 80 px before the previous one ends.
    let gap = l.frames[1].x0 - l.frames[0].x1;
    assert!((gap + 70.0).abs() < 1e-9, "{gap}");
    // Same lane: after the previous box, 10 px apart.
    let (_, l) = laid_out("eventmodeling\ntf 01 evt A\ntf 02 evt B\n");
    assert!((l.frames[1].x0 - l.frames[0].x1 - 10.0).abs() < 1e-9);
}

#[test]
fn lanes_are_namespace_by_family_in_first_appearance_order() {
    let (m, l) = laid_out(
        "eventmodeling\ntf 01 evt Stock.A\ntf 02 ui Web.B\ntf 03 evt Stock.C\ntf 04 evt Audit.D\ntf 05 cmd E\n",
    );
    let labels: Vec<&str> = l.lanes.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "UI/Automation",
            "UI/A: Web",
            "Command/Read Model",
            "Events",
            "Stream: Stock",
            "Stream: Audit"
        ]
    );
    assert_eq!(l.frames.len(), m.frames.len());
    // The two Stock events share a lane, so they are at the same height.
    assert_eq!(l.frames[0].y0, l.frames[2].y0);
    assert_ne!(l.frames[0].y0, l.frames[3].y0);
    // Lanes are stacked without gaps and every frame sits inside its lane.
    for (i, r) in l.frames.iter().enumerate() {
        let lane = l.tops.windows(2).position(|w| r.y0 >= w[0] && r.y1 <= w[1]);
        assert!(lane.is_some(), "frame {i} {r:?} {:?}", l.tops);
    }
}

#[test]
fn inferred_relations_follow_mermaid() {
    // Corpus 006: ui, cmd, evt, then a reset frame (no relation), pcr (from the reset evt),
    // cmd (from the pcr), evt (from the cmd).
    let src = "eventmodeling\ntf 01 ui CartUI\ntf 02 cmd AddItem\ntf 03 evt ItemAdded\nrf 04 evt External.InventoryChanged\ntf 05 pcr InventoryProcessor\ntf 06 cmd ChangeInventory\ntf 07 evt Cart.InventoryChanged\n";
    let (_, l) = laid_out(src);
    assert_eq!(l.inferred, [(0, 1), (1, 2), (3, 4), (4, 5), (5, 6)]);
    // Same-lane neighbours look back past their lane: two events after a command.
    let (_, l) = laid_out("eventmodeling\ntf 01 cmd A\ntf 02 evt B\ntf 03 evt C\n");
    assert_eq!(l.inferred, [(0, 1), (0, 2)]);
    // An explicit `->>` replaces the inferred relation, even a dangling one.
    let (_, l) = laid_out("eventmodeling\ntf 01 cmd A\ntf 02 evt B ->> 99\ntf 03 evt C\n");
    assert_eq!(l.inferred, [(0, 2)]);
}

#[test]
fn explicit_relations_are_elements_with_routes() {
    let m = parse("eventmodeling\ntf 02 evt B\ntf 01 rmo A ->> 02\n").m;
    let g = layout::auto_layout(&m, &ApproxMeasurer);
    let rels: Vec<_> = m.elements().into_iter().filter(|e| e.ends.is_some()).collect();
    assert_eq!(rels.len(), 1);
    assert_eq!(rels[0].ends, Some((m.frames[0].eid, m.frames[1].eid)));
    assert_eq!(rels[0].layout_key, "02\u{2192}01#0");
    assert_eq!(g.routes[&rels[0].id].len(), 2);
}

#[test]
fn bounds_include_the_lane_headers() {
    let m = parse("eventmodeling\ntf 01 cmd A\ntf 02 evt B\n").m;
    let g = layout::auto_layout(&m, &ApproxMeasurer);
    let content = g.rects.values().copied().reduce(|a, b| a.union(b)).unwrap();
    let b = g.bounds().unwrap();
    assert_eq!(b.x0, 0.0, "the header strip starts at x 0");
    assert!(b.x0 < content.x0 && b.y0 <= content.y0 && b.y1 >= content.y1);
    assert_eq!(g.extent.map(|e| e.x0), Some(0.0));
}

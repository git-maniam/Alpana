//! Parser, model and serializer tests.

use super::model::{ItemKind, Sequence};
use super::parser;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

/// Parse `text` (preamble and body).
pub(super) fn parse_full(text: &str) -> (Sequence, Cst, Vec<Diagnostic>) {
    let pre = parse_preamble(text);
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
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(out) = parser::parse(&input) else {
        panic!("sequence has a parser");
    };
    let model = out.model.expect("a model");
    let seq = model
        .as_any()
        .downcast_ref::<Sequence>()
        .expect("a Sequence")
        .clone();
    (seq, out.cst.expect("a cst"), out.diagnostics)
}

/// Parse and return only the model, asserting there are no errors.
pub(super) fn parse_ok(text: &str) -> Sequence {
    let (m, _, diags) = parse_full(text);
    let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "{errs:?}\n{text}");
    m
}

pub(super) fn errors(text: &str) -> Vec<&'static str> {
    let (_, _, diags) = parse_full(text);
    diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

pub(super) fn canon(m: &Sequence) -> String {
    m.serialize(&SerializeStyle::default())
}

fn order_ids(m: &Sequence) -> Vec<&str> {
    m.order.iter().map(|&p| m.participants[p].id.as_str()).collect()
}

#[test]
fn every_corpus_file_parses_or_is_listed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/sequence");
    let invalid: Vec<String> = std::fs::read_to_string(dir.join("INVALID"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split('\t').next().unwrap_or("").to_owned())
        .collect();
    let mut checked = 0;
    for e in std::fs::read_dir(&dir).expect("corpus dir") {
        let path = e.expect("entry").path();
        if path.extension().is_none_or(|x| x != "mmd") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).expect("read");
        let (_, cst, diags) = parse_full(&text);
        assert_eq!(cst.to_text(), text, "{name}: the CST is lossless");
        let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errs.is_empty(), !invalid.contains(&name), "{name}: {errs:?}");
        checked += 1;
    }
    assert!(checked >= 38, "{checked}");
}

#[test]
fn participants_are_ordered_by_first_mention() {
    let m = parse_ok("sequenceDiagram\nB->>A: x\nparticipant C\nparticipant A as Alpha\nA->>D: y\n");
    assert_eq!(order_ids(&m), ["B", "A", "C", "D"]);
    let a = m.find("A").unwrap();
    assert_eq!(m.participants[a].label(), "Alpha");
}

#[test]
fn redeclaration_folds_and_the_canonical_form_keeps_one_line() {
    let m = parse_ok("sequenceDiagram\nparticipant A as X\nparticipant A@{ \"type\": \"queue\" }\nA->>A: hi\n");
    assert_eq!(m.participants.len(), 1);
    assert_eq!(m.participants[0].alias.as_deref(), Some("X"));
    assert_eq!(m.participants[0].ptype.as_deref(), Some("queue"));
    assert_eq!(
        canon(&m),
        "sequenceDiagram\n    participant A@{ \"type\": \"queue\" } as X\n    A->>A: hi\n"
    );
}

#[test]
fn ids_with_spaces_and_the_as_rule() {
    let m = parse_ok("sequenceDiagram\nparticipant Bob Jones as BJ\nparticipant J as Jane Doe\nAlice Smith->>Bob Jones as BJ: x\n");
    assert!(m.find("Bob Jones as BJ").is_some());
    assert_eq!(m.participants[m.find("J").unwrap()].alias.as_deref(), Some("Jane Doe"));
    assert!(m.find("Alice Smith").is_some());
}

#[test]
fn arrows_activation_and_central_connections() {
    let m = parse_ok("sequenceDiagram\nA-->>+B: x\nB()->>()A: y\nA-|\\B: z\nA\\|--B: w\n");
    let kinds: Vec<_> = m
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            ItemKind::Message(m) => Some((m.arrow.token, m.act.text(), m.from_c, m.to_c)),
            _ => None,
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("-->>", "+", false, false),
            ("->>", "", true, true),
            ("-|\\", "", false, false),
            ("\\|--", "", false, false)
        ]
    );
}

#[test]
fn text_stops_at_comments_and_keeps_entities() {
    let m = parse_ok("sequenceDiagram\nA->>B: hi # comment\nB->>A: I #9829; you; A->>B: again\n");
    let texts: Vec<_> = m
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            ItemKind::Message(m) => Some(m.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["hi", "I #9829; you", "again"]);
}

#[test]
fn errors_match_the_oracle() {
    let cases: &[(&str, &str)] = &[
        ("A->>B hi", "bad-message"),
        ("A->>B: x\nend", "unexpected-end"),
        ("else x\nA->>A: x", "bad-branch"),
        ("opt x\nA->>A: x\nelse y\nend", "bad-branch"),
        ("par x\nA->>A: x\nelse y\nend", "bad-branch"),
        ("loop x\nA->>A: y", "unterminated-fragment"),
        ("Note A: x", "bad-note"),
        ("Note over A,B,C: x", "bad-note"),
        ("activate A", "unknown-participant"),
        ("create participant B\nA->>C: x", "bad-create"),
        ("create participant B\nB->>A: x", "bad-create"),
        ("A->>B: x\ncreate participant B\nA->>B: y", "duplicate-participant"),
        ("A->>B: x\ndestroy B\nA->>C: y", "bad-destroy"),
        ("autonumber 1 1 1\nA->>B: x", "bad-autonumber"),
        ("autonumber 1.555\nA->>B: x", "bad-autonumber"),
        ("A()->>+B: x", "bad-message"),
        ("A->>loop: x", "bad-message"),
        ("loop->>end: x", "unterminated-fragment"),
        ("box A\nA->>B: y\nend", "bad-box-content"),
        ("A->>B: semi ; colon", "bad-message"),
    ];
    for (body, code) in cases {
        let got = errors(&format!("sequenceDiagram\n{body}\n"));
        assert!(got.contains(code), "{body:?}: wanted {code}, got {got:?}");
    }
}

#[test]
fn what_mermaid_accepts_parses() {
    for body in [
        "A->>B:\nB-->>A:",
        "participant A as\nA->>A: x",
        "title Foo\nA->>B: x",
        "title: Foo\nA->>B: x",
        "accTitle: T\naccDescr: D\nA->>B: x",
        "accDescr {\n  multi\n  line\n}\nA->>B: x",
        "NOTE over A: x\nLOOP y\nA->>A: x\nEND",
        "par_over x\nA->>A: y\nend",
        "rect rgba(0,0,255,.1)\nA->>A: x\nend",
        "box rgb(1,2,3) Label here\nparticipant A\nend\nA->>A: x",
        "A->>B: x\ndestroy A\nB->>A: y",
        "autonumber 10 5\nA->>B: x\nautonumber off",
        "link A: Dash @ https://x.com\nA->>A: x",
        "links A: {\"a\": \"http://b\"}\nA->>A: x",
        "A->>+B: x\nB-->>-A: y",
        "A->>B: x %% trailing\nactivate A\ndeactivate A",
        "alt a\nA->>A: x\nelse\nA->>A: y\nend",
        "critical x\nA->>A: x\noption y\nA->>A: z\nend",
        "Note right of A :",
        "loop x\ncreate participant C\nA->>C: inside\ndestroy C\nC->>A: back\nend",
        "A->>B: x\n  Note over B,A: n",
    ] {
        parse_ok(&format!("sequenceDiagram\n{body}\n"));
    }
}

#[test]
fn canonical_output_is_stable() {
    let src = "sequenceDiagram\n  autonumber\n  actor U as User\n  participant API@{ \"type\": \"boundary\" } as Public API\n  U->>+API: POST\n  alt ok\n    API-->>-U: 201\n  else bad\n    API--xU: 409\n  end\n  Note over API,U: n\n  box Aqua Group\n  participant Z\n  end\n";
    let first = canon(&parse_ok(src));
    let second = canon(&parse_ok(&first));
    assert_eq!(first, second, "{first}");
    assert!(first.contains("    alt ok\n        API-->>-U: 201\n    else bad\n"), "{first}");
}

#[test]
fn deep_nesting_does_not_recurse() {
    let mut s = String::from("sequenceDiagram\n");
    for _ in 0..900 {
        s.push_str("loop x\n");
    }
    s.push_str("A->>A: x\n");
    for _ in 0..900 {
        s.push_str("end\n");
    }
    let m = parse_ok(&s);
    assert!(m.balanced());
    let _ = canon(&m);
    let _ = m.elements();
}

#[test]
fn multibyte_text_anywhere_never_panics() {
    let src = "sequenceDiagram\n  autonumber 1 2\n  actor U as User\n  participant API@{ \"type\": \"boundary\" } as Public\n  create participant N\n  U->>+()N: wrap: hi # c\n  alt ok\n    API-->>-U: 201\n  else bad\n    Note over API,U: n\n  end\n  box rgb(1,2,3) G\n  participant Z\n  end\n  link U: x @ y\n  destroy N\n  U-xN: z\n";
    for (at, _) in src.char_indices() {
        for ins in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
            let mut s = src.to_string();
            s.insert_str(at, ins);
            let (m, _, _) = parse_full(&s);
            let _ = m.elements();
            let _ = m.serialize(&SerializeStyle::default());
        }
    }
}

//! Parser, model and serializer tests, and the canonical-output self-check that stands in for
//! the oracle (mmdc accepts any ZenUML text).

use super::model::{ItemKind, Zenuml};
use super::parser;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

/// Parse `text` (preamble and body).
pub(super) fn parse_full(text: &str) -> (Zenuml, Cst, Vec<Diagnostic>) {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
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
        panic!("zenuml has a parser");
    };
    let model = out.model.expect("a model");
    let m = model.as_any().downcast_ref::<Zenuml>().expect("a Zenuml").clone();
    (m, out.cst.expect("a cst"), out.diagnostics)
}

/// Parse and return only the model, asserting there are no errors.
pub(super) fn parse_ok(text: &str) -> Zenuml {
    let (m, _, diags) = parse_full(text);
    let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "{errs:?}\n{text}");
    m
}

pub(super) fn errors(text: &str) -> Vec<&'static str> {
    let (_, _, diags) = parse_full(text);
    diags.iter().filter(|d| d.severity == Severity::Error).map(|d| d.code).collect()
}

pub(super) fn canon(m: &Zenuml) -> String {
    m.serialize(&SerializeStyle::default())
}

fn corpus_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/zenuml")
}

fn corpus_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(corpus_dir()).expect("corpus dir") {
        let path = e.expect("entry").path();
        if path.extension().is_none_or(|x| x != "mmd") {
            continue;
        }
        let name = path.file_name().expect("name").to_string_lossy().into_owned();
        out.push((name, std::fs::read_to_string(&path).expect("read")));
    }
    out.sort();
    out
}

/// A one-line description of an element, comparable across a round trip.
fn describe(m: &Zenuml) -> Vec<String> {
    let names: std::collections::HashMap<_, _> =
        m.elements().iter().map(|e| (e.id, e.mermaid_id.clone().unwrap_or_default())).collect();
    m.elements()
        .iter()
        .map(|e| {
            let ends = e.ends.map(|(a, b)| format!("{}>{}", names[&a], names[&b]));
            format!("{} {:?} {:?} {:?}", e.kind.0, e.mermaid_id, e.label, ends)
        })
        .collect()
}

#[test]
fn every_corpus_file_parses_and_the_cst_is_lossless() {
    let mut checked = 0;
    for (name, text) in corpus_files() {
        let (_, cst, diags) = parse_full(&text);
        assert_eq!(cst.to_text(), text, "{name}: the CST is lossless");
        let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errs.is_empty(), "{name}: {errs:?}");
        checked += 1;
    }
    assert!(checked >= 24, "the corpus has {checked} files");
}

/// The oracle accepts any ZenUML text, so this is the check that our output is well formed: the
/// canonical text of every corpus file parses again with no diagnostic at all and describes the
/// same elements, and canonicalising it once more changes nothing.
#[test]
fn canonical_output_of_every_corpus_file_parses_back_cleanly() {
    for (name, text) in corpus_files() {
        let m1 = parse_ok(&text);
        let c1 = canon(&m1);
        let (m2, _, diags) = parse_full(&c1);
        assert!(diags.is_empty(), "{name}: {diags:?}\n{c1}");
        assert_eq!(describe(&m1), describe(&m2), "{name}");
        assert_eq!(canon(&m2), c1, "{name}: canonical text is a fixed point");
    }
}

#[test]
fn corpus_model_summary_matches_the_snapshot() {
    use std::fmt::Write;
    let mut out = String::new();
    for (name, text) in corpus_files() {
        let m = parse_ok(&text);
        let count = |f: fn(&ItemKind) -> bool| m.items.iter().filter(|i| f(&i.kind)).count();
        let names: Vec<&str> = m.participants.iter().map(|p| p.name.as_str()).collect();
        let _ = writeln!(
            out,
            "{name}: participants={} sync={} async={} create={} return={} blocks={} branches={} [{}]",
            m.participants.len(),
            count(|k| matches!(k, ItemKind::Sync(_))),
            count(|k| matches!(k, ItemKind::Async(_))),
            count(|k| matches!(k, ItemKind::Create(_))),
            count(|k| matches!(k, ItemKind::Return(_))),
            count(|k| matches!(k, ItemKind::Open(_))),
            count(|k| matches!(k, ItemKind::Branch(_))),
            names.join(" ")
        );
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/zenuml/corpus.snap");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOT").is_some() {
        std::fs::write(&path, &out).expect("write the snapshot");
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(out, want, "review the diff, then run with ALPANA_UPDATE_SNAPSHOT=1");
}

#[test]
fn senders_follow_the_enclosing_block() {
    let m = parse_ok("zenuml\n    Client->A.method() {\n        B.nested() {\n            C.deep()\n        }\n        A->Client: back\n        return x\n    }\n    D.top()\n");
    let ends: Vec<(String, String)> = m
        .ends
        .iter()
        .flatten()
        .map(|(a, b)| (m.participants[*a].name.clone(), m.participants[*b].name.clone()))
        .collect();
    let want = [
        ("Client", "A"),
        ("A", "B"),
        ("B", "C"),
        ("A", "Client"),
        ("A", "Client"),
        ("_STARTER_", "D"),
    ];
    let want: Vec<(String, String)> = want.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
    assert_eq!(ends, want);
    assert_eq!(m.participants[0].name, "_STARTER_", "the implicit caller comes first");
}

#[test]
fn a_bare_name_is_a_declaration_in_the_head_and_a_call_after_it() {
    let m = parse_ok("zenuml\n    A\n    B\n    A->B: hi\n    C\n");
    assert!(matches!(m.items[0].kind, ItemKind::Decl(_)) && matches!(m.items[1].kind, ItemKind::Decl(_)));
    assert!(matches!(&m.items[3].kind, ItemKind::Sync(s) if s.method == "C" && s.to.is_none()));
    assert_eq!(errors("zenuml\n    A->B: hi\n    @Actor C\n"), vec!["late-declaration"]);
}

#[test]
fn syntax_errors_are_reported_and_kept_verbatim() {
    assert_eq!(errors("zenuml\n    A.m( {\n"), vec!["bad-statement"]);
    assert_eq!(errors("zenuml\n    }\n"), vec!["unbalanced-close"]);
    assert_eq!(errors("zenuml\n    A.m() {\n"), vec!["unterminated-block"]);
    assert_eq!(errors("zenuml\n    A.m() {\n    } else {\n    }\n"), vec!["bad-branch"]);
    assert_eq!(errors("zenuml\n    if(x) {\n    } else {\n    } else {\n    }\n"), vec!["bad-branch"]);
    assert_eq!(errors("zenuml\n    try {\n    } finally {\n    } catch {\n    }\n"), vec!["bad-branch"]);
    assert_eq!(errors("zenuml\n    if x {\n    }\n"), vec!["bad-statement", "unbalanced-close"]);
    assert_eq!(errors("zenuml\n    @return\n    A.m()\n"), vec!["bad-reply"]);
    assert_eq!(errors("nope\n"), vec!["missing-header"]);
    let (_, cst, _) = parse_full("zenuml\n    A.m( {\n    B->C: x\n");
    assert_eq!(cst.to_text(), "zenuml\n    A.m( {\n    B->C: x\n");
}

#[test]
fn deep_nesting_is_capped_and_never_recurses() {
    let n = 1500;
    let mut text = String::from("zenuml\n");
    for _ in 0..n {
        text.push_str("opt {\n");
    }
    for _ in 0..n {
        text.push_str("}\n");
    }
    let codes = errors(&text);
    assert!(codes.contains(&"nesting-too-deep"), "{codes:?}");
    let ok = parse_ok(&text.replace("opt {\n", "").replace("}\n", ""));
    assert!(ok.items.is_empty());
    let mut deep = String::from("zenuml\n");
    for _ in 0..900 {
        deep.push_str("opt {\n");
    }
    for _ in 0..900 {
        deep.push_str("}\n");
    }
    let m = parse_ok(&deep);
    assert_eq!(canon(&m).lines().count(), 1801);
}

#[test]
fn hostile_text_never_panics() {
    let pieces = [
        "zenuml", "\n", "\r\n", "    ", "A", "->", ".", "(", ")", "{", "}", ":", "\"", "'", "@return",
        "@", "<<", ">>", "=", "new ", "if", "else", "é", "日", "//", "%%", ";", "\u{feff}", "\t",
    ];
    let mut seed = 12345u64;
    for _ in 0..400 {
        let mut text = String::new();
        for _ in 0..40 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            text.push_str(pieces[(seed >> 33) as usize % pieces.len()]);
        }
        let (m, cst, _) = parse_full(&text);
        assert_eq!(cst.to_text(), text);
        let _ = m.elements();
        let _ = canon(&m);
    }
    for (_, text) in corpus_files() {
        let mut at = 0;
        while at <= text.len() {
            while !text.is_char_boundary(at) {
                at += 1;
            }
            let _ = parse_full(&text[..at]);
            at += 7;
        }
    }
}

#[test]
fn canonical_text_of_the_docs_examples() {
    let m = parse_ok("zenuml\n    title  Demo\n    Alice->John: Hello John, how are you?\n    John->Alice: Great!\n");
    assert_eq!(canon(&m), "zenuml\n    title Demo\n    Alice->John: Hello John, how are you?\n    John->Alice: Great!\n");
    let m = parse_ok("zenuml\n  A.SyncMessage(with, parameters) {\n    B.nestedSyncMessage()\n  }\n");
    assert_eq!(canon(&m), "zenuml\n    A.SyncMessage(with, parameters) {\n        B.nestedSyncMessage()\n    }\n");
    let m = parse_ok("zenuml\n    SomeType a = A.SyncMessage()\n    a = new A2(x)\n");
    assert_eq!(canon(&m), "zenuml\n    SomeType a = A.SyncMessage()\n    a = new A2(x)\n");
}

#[test]
fn element_descriptions_for_the_inspector() {
    let m = parse_ok("zenuml\n    @Actor Client\n    Client->API.run(1) {\n        if(ok) {\n            return 2\n        }\n    }\n");
    let els = m.elements();
    let kinds: Vec<&str> = els.iter().map(|e| e.kind.0.as_str()).collect();
    assert_eq!(kinds, ["message", "fragment", "message", "participant", "participant"]);
    let frag = &els[1];
    assert!(frag.is_container && frag.label == "ok");
    assert_eq!(els[2].parent, Some(frag.id), "a return inside an `if` has the fragment as parent");
    assert_eq!(els[0].label, "run(1)");
}

/// Writes the canonical text of every corpus file to `$ALPANA_DUMP_DIR`, so the files can be
/// fed to `mmdc` by hand and the plug-in's own syntax errors (printed, not raised) read.
#[test]
#[ignore = "manual"]
fn dump_canonical_output() {
    let Some(dir) = std::env::var_os("ALPANA_DUMP_DIR") else { return };
    for (name, text) in corpus_files() {
        std::fs::write(std::path::Path::new(&dir).join(name), canon(&parse_ok(&text))).expect("write");
    }
}

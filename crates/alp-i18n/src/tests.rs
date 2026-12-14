use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every literal first argument of `tr("…")`, `tr_args("…")` and `tr_count("…")` in the workspace.
fn referenced_keys() -> BTreeSet<String> {
    let mut files = Vec::new();
    rust_files(&workspace_root().join("crates"), &mut files);
    let mut keys = BTreeSet::new();
    for file in files {
        if file.ends_with("alp-i18n/src/tests.rs") || file.ends_with("alp-i18n/src/lib.rs") {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap();
        for call in ["tr(", "tr_args(", "tr_count(", "alp_i18n::tr(", "i18n::tr("] {
            let mut rest = text.as_str();
            while let Some(at) = rest.find(call) {
                let before = rest[..at].chars().next_back();
                rest = &rest[at + call.len()..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') && !call.contains("::") {
                    continue;
                }
                if let Some(quoted) = rest.strip_prefix('"') {
                    if let Some(end) = quoted.find('"') {
                        keys.insert(quoted[..end].to_string());
                    }
                }
            }
        }
    }
    keys
}

#[test]
fn every_referenced_key_resolves() {
    let en = Localizer::en_us();
    let keys = referenced_keys();
    assert!(!keys.is_empty(), "the scan found no tr(\"…\") calls");
    let missing: Vec<_> = keys.iter().filter(|k| !en.has(k)).collect();
    assert!(missing.is_empty(), "keys missing from en-US: {missing:?}");
}

#[test]
fn every_file_is_embedded() {
    let dir = workspace_root().join("resources/locales/en-US");
    let on_disk: BTreeSet<String> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".ftl"))
        .collect();
    let embedded: BTreeSet<String> = EN_US_SOURCES
        .iter()
        .map(|(n, _)| (*n).to_string())
        .collect();
    assert_eq!(on_disk, embedded);
}

#[test]
fn en_us_sources_parse_without_duplicates() {
    // Panics inside `new` on a parse error or a message defined twice.
    let _ = Localizer::en_us();
}

/// Mermaid syntax words that must stay exactly as Mermaid spells them wherever they occur.
const MERMAID_WORDS: &[&str] = &[
    "flowchart",
    "graph",
    "sequenceDiagram",
    "classDiagram",
    "stateDiagram",
    "erDiagram",
    "gantt",
    "gitGraph",
    "mindmap",
    "timeline",
    "journey",
    "classDef",
    "subgraph",
    "accTitle",
    "accDescr",
    "participant",
    "requirementDiagram",
    "kanban",
    "packet",
];

#[test]
fn ftl_files_keep_mermaid_words_and_the_brand_name_verbatim() {
    for (name, text) in EN_US_SOURCES {
        for raw in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            // schema.ftl copies the English schema text, where words such as "Timeline" are
            // display labels; only the code spans in backticks are Mermaid syntax there.
            let owned;
            let line = if *name == "schema.ftl" {
                owned = raw
                    .split('`')
                    .enumerate()
                    .map(|(i, part)| if i % 2 == 1 { part } else { "" })
                    .collect::<Vec<_>>()
                    .join(" ");
                owned.as_str()
            } else {
                raw
            };
            let lower = line.to_lowercase();
            for word in MERMAID_WORDS {
                let w = word.to_lowercase();
                let mut from = 0;
                while let Some(at) = lower[from..].find(&w) {
                    let start = from + at;
                    // Compare against the original text (ASCII, so byte offsets agree).
                    assert_eq!(
                        &line[start..start + w.len()],
                        *word,
                        "{name}: `{word}` must keep its Mermaid spelling in `{line}`"
                    );
                    from = start + w.len();
                }
            }
            let raw_lower = raw.to_lowercase();
            if let Some(at) = raw_lower.find("alpana") {
                assert_eq!(
                    &raw[at..at + 6],
                    "Alpana",
                    "{name}: write Alpana as `Alpana`"
                );
            }
        }
    }
}

#[test]
fn missing_key_returns_the_key() {
    assert_eq!(tr("no-such-key"), "no-such-key");
    assert_eq!(tr_args("no-such-key", &[("a", "b")]), "no-such-key");
}

#[test]
fn plain_and_argument_lookups() {
    assert_eq!(tr("gallery-title"), "New Diagram");
    assert_eq!(tr("gallery-code-only-hint"), "Edited as Mermaid code");
}

#[test]
fn plural_forms_follow_the_count() {
    assert_eq!(tr_count("gallery-recent-count", 1), "1 recent file");
    assert_eq!(tr_count("gallery-recent-count", 0), "0 recent files");
    assert_eq!(tr_count("gallery-recent-count", 3), "3 recent files");
}

#[test]
fn other_locales_pluralise_by_their_own_rules() {
    let ftl = "n = { $count ->\n    [one] { $count } plik\n    [few] { $count } pliki\n   *[other] { $count } plików\n}\n";
    let pl = Localizer::new("pl", &[("n.ftl", ftl)]);
    let n = |c: usize| pl.get("n", &[("count", FluentValue::from(c))]).unwrap();
    assert_eq!(n(1), "1 plik");
    assert_eq!(n(3), "3 pliki");
    assert_eq!(n(5), "5 plików");
}

#[test]
fn string_arguments_are_substituted_without_bidi_marks() {
    let en = Localizer::new("en-US", &[("a.ftl", "hello = Hello, { $who }!\n")]);
    let got = en.get("hello", &[("who", FluentValue::from("Alpana"))]);
    assert_eq!(got.as_deref(), Some("Hello, Alpana!"));
}

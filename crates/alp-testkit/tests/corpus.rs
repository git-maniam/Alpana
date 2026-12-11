//! M2 exit criterion: corpus preambles round-trip byte-identical, and every corpus file is
//! detected as the type of the folder it lives in.

use alp_mermaid_common::apply_edits;
use alp_mermaid_common::preamble::{parse_preamble, set_frontmatter_value};
use alp_sync::pipeline::{analyze, split_tail};
use alp_testkit::corpus;
use serde_json::Value;

/// Folders that are not one diagram type.
fn is_kind_dir(k: &str) -> bool {
    !corpus::SPECIAL_DIRS.contains(&k)
}

fn scalar_leaves(v: &Value, path: &mut Vec<String>, out: &mut Vec<(Vec<String>, Value)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                path.push(k.clone());
                scalar_leaves(x, path, out);
                path.pop();
            }
        }
        Value::String(_) | Value::Number(_) | Value::Bool(_) => out.push((path.clone(), v.clone())),
        _ => {}
    }
}

#[test]
fn split_is_lossless_and_unedited_text_is_byte_identical() {
    let files = corpus::all();
    assert!(files.len() > 400, "corpus missing? {} files", files.len());
    for f in &files {
        let (body, tail) = split_tail(&f.text);
        assert_eq!(format!("{body}{tail}"), f.text, "{}/{}", f.kind, f.name);
        assert_eq!(apply_edits(&f.text, &[]).as_deref(), Some(f.text.as_str()));
    }
}

#[test]
fn frontmatter_edits_touch_only_their_node() {
    let mut edited = 0;
    for f in corpus::all() {
        let (body, _) = split_tail(&f.text);
        let pre = parse_preamble(body);
        let Some(fm) = pre.frontmatter else { continue };
        if !pre
            .diagnostics
            .iter()
            .all(|d| d.severity != alp_mermaid_common::Severity::Error)
        {
            continue;
        }
        let mut leaves = Vec::new();
        scalar_leaves(
            &Value::Object(fm.config.as_object().cloned().unwrap_or_default()),
            &mut vec!["config".into()],
            &mut leaves,
        );
        for (path, value) in leaves {
            let p: Vec<&str> = path.iter().map(String::as_str).collect();
            let Some(edits) = set_frontmatter_value(body, &p, value.clone()) else {
                continue;
            };
            let out = apply_edits(body, &edits).expect("edits apply");
            let before: Vec<_> = body.lines().collect();
            let after: Vec<_> = out.lines().collect();
            let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count()
                + before.len().abs_diff(after.len());
            assert!(
                changed <= 1,
                "{}/{}: setting {p:?} to its own value changed {changed} lines",
                f.kind,
                f.name
            );
            let again = parse_preamble(&out);
            assert_eq!(
                again.frontmatter.map(|x| x.config),
                Some(fm.config.clone()),
                "{}/{} {p:?}",
                f.kind,
                f.name
            );
            edited += 1;
        }
    }
    assert!(edited > 10, "only {edited} frontmatter edits exercised");
}

#[test]
fn every_kind_folder_file_is_detected_as_its_kind() {
    let mut wrong = Vec::new();
    let mut total = 0;
    for f in corpus::all().into_iter().filter(|f| is_kind_dir(&f.kind)) {
        let (body, _) = split_tail(&f.text);
        let a = analyze(body);
        total += 1;
        let got = a
            .kind
            .map(|k| k.as_str().to_string())
            .unwrap_or_else(|| "UNKNOWN".into());
        if got != f.kind {
            wrong.push(format!("{}/{} -> {got}", f.kind, f.name));
        }
    }
    println!(
        "{} of {total} detected as their folder's kind",
        total - wrong.len()
    );
    for w in &wrong {
        println!("MISMATCH {w}");
    }
    assert!(
        wrong.is_empty(),
        "{} corpus files detected as the wrong kind (see output)",
        wrong.len()
    );
}

#[test]
fn analyze_never_reports_errors_for_valid_corpus_documents() {
    let mut bad = Vec::new();
    for f in corpus::all().into_iter().filter(|f| is_kind_dir(&f.kind)) {
        // Files a kind lists in its INVALID file are meant to report errors.
        if corpus::invalid(&f.kind).iter().any(|(n, _)| *n == f.name) {
            continue;
        }
        let (body, _) = split_tail(&f.text);
        for d in analyze(body)
            .diagnostics
            .iter()
            .filter(|d| d.severity == alp_mermaid_common::Severity::Error)
        {
            bad.push(format!("{}/{}: [{}] {}", f.kind, f.name, d.code, d.message));
        }
    }
    for b in &bad {
        println!("ERROR {b}");
    }
    assert!(
        bad.is_empty(),
        "{} valid corpus files produced errors",
        bad.len()
    );
}

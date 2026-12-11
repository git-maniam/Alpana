//! One conformance suite for every diagram kind that has a parser (M4 plan, U-C1): acceptance
//! 2 to 4 of spec §16.3 over the whole corpus.
//!
//! The kinds under test are every registry kind whose `parse` returns `Parsed` (probed through
//! the corpus: a kind whose documents report `kind-not-implemented` is skipped). Set
//! `ALPANA_KIND=<id>` to run one kind. Files listed in `corpus/<kind>/INVALID` must produce an
//! error with the listed code and must not panic; every other file must pass the eight checks
//! documented on [`check_file`].

mod support;

use alp_core::kind::DiagramKind;
use alp_core::{DiagramModel, ElementKind, ElementRef, ModelCommand, PropValue, SceneContext};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;
use alp_render::text::ApproxMeasurer;
use alp_render::Lod;
use alp_sync::pipeline::{analyze, split_tail, Analysis};
use alp_sync::{DocumentEngine, EngineSettings};
use alp_testkit::corpus::{self, CorpusFile};
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use support::kinds::{kinds_under_test, panic_text, regenerate};

/// Comparable description of one element: kind, Mermaid id, label, parent's Mermaid id and the
/// Mermaid ids of the edge ends.
type Summary = (
    ElementKind,
    Option<String>,
    String,
    Option<String>,
    Option<(Option<String>, Option<String>)>,
);

fn sorted(v: &[Summary]) -> Vec<String> {
    let mut out: Vec<String> = v.iter().map(|s| format!("{s:?}")).collect();
    out.sort();
    out
}

fn summaries(model: &dyn DiagramModel) -> Vec<Summary> {
    let els = model.elements();
    let mid: HashMap<_, _> = els.iter().map(|e| (e.id, e.mermaid_id.clone())).collect();
    els.iter()
        .map(|e| {
            (
                e.kind.clone(),
                e.mermaid_id.clone(),
                e.label.clone(),
                e.parent.and_then(|p| mid.get(&p).cloned().flatten()),
                e.ends.map(|(a, b)| {
                    (
                        mid.get(&a).cloned().flatten(),
                        mid.get(&b).cloned().flatten(),
                    )
                }),
            )
        })
        .collect()
}

fn config_of(body: &str, kind: &dyn DiagramKind) -> EffectiveConfig {
    let pre = parse_preamble(body);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &serde_json::Value::Null,
        },
        &kind.defaults(),
    )
}

fn errors(a: &Analysis) -> Vec<String> {
    a.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| format!("[{}] {}", d.code, d.message))
        .collect()
}

/// Lines that differ between two texts with the same number of lines; `None` if the counts differ.
fn changed_lines(before: &str, after: &str) -> Option<usize> {
    let (b, a): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    (b.len() == a.len()).then(|| b.iter().zip(&a).filter(|(x, y)| x != y).count())
}

/// Every check for one valid corpus file. Returns the failures, empty when the file conforms.
///
/// 1. parses with zero `Error` diagnostics;
/// 2. `serialize(parse(serialize(parse(x))))` equals `serialize(parse(x))`;
/// 3. the element summaries match after `parse(serialize(...))` (as a set; in order from the
///    second round trip on, because the serializer may reorder statements);
/// 4. `DocumentEngine::from_registry(text).save_text() == text`;
/// 5. every non-edge element has a rect (a derived-geometry kind needs at least one) and
///    `build_scene` is not empty;
/// 6. layout keys and element ids are unique, edge ends and parents exist, spans lie inside the
///    text;
/// 7. parsing every prefix of the file at char boundaries never panics;
/// 8. a label edit on the first element with a `label` property changes exactly one line without
///    falling back to regeneration (skipped when the palette is empty).
fn check_file(f: &CorpusFile) -> Vec<String> {
    let mut fails = Vec::new();
    let (body, _) = split_tail(&f.text);
    let style = alp_core::SerializeStyle::default();

    // 1
    let a1 = analyze(body);
    let errs = errors(&a1);
    if !errs.is_empty() {
        fails.push(format!("1: parse errors: {}", errs.join("; ")));
        return fails;
    }
    let Some(m1) = a1.model.clone() else {
        fails.push("1: no model".to_owned());
        return fails;
    };
    // 2 and 3
    let c1 = m1.serialize(&style);
    let regen = regenerate(body, &c1);
    let a2 = analyze(&regen);
    match a2.model.clone() {
        Some(m2) if !a2.has_errors() => {
            let c2 = m2.serialize(&style);
            if c1 != c2 {
                fails.push(format!(
                    "2: serialize is not idempotent:\n--- first\n{c1}\n--- second\n{c2}"
                ));
            }
            // The serializer may reorder statements (nodes before edges), so the first round
            // trip is compared as a set and the second, which is already canonical, in order.
            let (s1, s2) = (summaries(&*m1), summaries(&*m2));
            if sorted(&s1) != sorted(&s2) {
                fails.push(format!(
                    "3: element summaries differ after a round trip ({} vs {} elements):\n  {:?}\n  {:?}",
                    s1.len(),
                    s2.len(),
                    s1.iter().find(|x| !s2.contains(x)),
                    s2.iter().find(|x| !s1.contains(x))
                ));
            }
            let a3 = analyze(&regenerate(body, &c2));
            match a3.model.as_ref() {
                Some(m3) if summaries(&**m3) == s2 => {}
                _ => fails
                    .push("3: element order is not stable after the second round trip".to_owned()),
            }
        }
        _ => fails.push(format!(
            "2: canonical output does not parse back: {}\n{regen}",
            errors(&a2).join("; ")
        )),
    }
    // 4
    let engine = DocumentEngine::from_registry(&f.text, EngineSettings::default());
    if engine.save_text() != f.text {
        fails.push("4: an unchanged document does not save byte-identical".to_owned());
    }
    fails.extend(check_engine(&engine, &f.text));
    // 7
    let step = (body.len() / 64).max(1);
    let mut at = 0;
    while at <= body.len() {
        while !body.is_char_boundary(at) {
            at += 1;
        }
        let prefix = &body[..at];
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| {
            let _ = analyze(prefix);
        })) {
            fails.push(format!(
                "7: parsing a {at}-byte prefix panicked: {}",
                panic_text(&*p)
            ));
            break;
        }
        at += step;
    }
    // 8
    fails.extend(check_label_edit(f));
    fails
}

/// Checks 5 and 6 on an open engine.
fn check_engine(engine: &DocumentEngine, text: &str) -> Vec<String> {
    let mut fails = Vec::new();
    let (Some(model), Some(kind)) = (engine.model(), engine.kind()) else {
        return vec!["5: the engine has no model".to_owned()];
    };
    let els: &[ElementRef] = engine.elements();
    // 5
    let geo = engine.geometry();
    let nodes: Vec<&ElementRef> = els.iter().filter(|e| e.ends.is_none()).collect();
    if kind.derived_geometry() {
        if !nodes.is_empty() && geo.rects.is_empty() {
            fails.push("5: a derived-geometry kind produced no rectangles".to_owned());
        }
    } else {
        for e in &nodes {
            if !geo.rects.contains_key(&e.id) {
                fails.push(format!(
                    "5: element {:?} ({}) has no rect",
                    e.mermaid_id, e.kind.0
                ));
            }
        }
    }
    let cfg = config_of(engine.body(), kind);
    let preview = HashMap::new();
    let cx = SceneContext {
        lod: Lod::Full,
        visible: None,
        preview: &preview,
        measurer: &ApproxMeasurer,
        config: &cfg,
    };
    if !els.is_empty() && kind.build_scene(&**model, geo, &cx).is_empty() {
        fails.push("5: build_scene is empty".to_owned());
    }
    // 6
    let mut ids = HashSet::new();
    let mut keys = HashSet::new();
    for e in els {
        if !ids.insert(e.id) {
            fails.push(format!("6: duplicate element id {:?}", e.id));
        }
        if !keys.insert(e.layout_key.clone()) {
            fails.push(format!("6: duplicate layout key `{}`", e.layout_key));
        }
    }
    for e in els {
        if let Some((a, b)) = e.ends {
            if !ids.contains(&a) || !ids.contains(&b) {
                fails.push(format!("6: edge `{}` has an unknown end", e.layout_key));
            }
        }
        if e.parent.is_some_and(|p| !ids.contains(&p)) {
            fails.push(format!(
                "6: element `{}` has an unknown parent",
                e.layout_key
            ));
        }
    }
    for (id, span) in &model.source_spans().spans {
        if span.start > span.end || span.end > engine.body().len() {
            fails.push(format!(
                "6: span {span:?} of {id:?} lies outside the {}-byte text",
                text.len()
            ));
        }
    }
    fails
}

/// Check 8.
fn check_label_edit(f: &CorpusFile) -> Vec<String> {
    let mut engine = DocumentEngine::from_registry(&f.text, EngineSettings::default());
    let (Some(model), Some(kind)) = (engine.model().cloned(), engine.kind()) else {
        return Vec::new();
    };
    if kind.palette().sections.is_empty() {
        return Vec::new();
    }
    let target = engine
        .elements()
        .iter()
        .find_map(|e| match model.property(e.id, "label") {
            Some(PropValue::Str(s)) => Some((e.id, s)),
            _ => None,
        });
    let Some((id, old)) = target else {
        return Vec::new();
    };
    let before = engine.body().to_owned();
    let cmd = ModelCommand::SetProperty {
        ids: vec![id],
        key: "label".into(),
        value: PropValue::Str(format!("{old} x").trim().to_owned()),
    };
    match engine.apply_command(cmd, &ApproxMeasurer) {
        Err(e) => vec![format!("8: label edit refused: {e}")],
        Ok(rep) => {
            let mut fails = Vec::new();
            if rep.fell_back {
                fails.push("8: label edit fell back to regeneration".to_owned());
            }
            match changed_lines(&before, engine.body()) {
                Some(1) => {}
                other => fails.push(format!("8: label edit changed {other:?} lines, expected 1")),
            }
            fails
        }
    }
}

/// Documented gaps: (kind, file, check number). A listed failure is not reported; a listed gap
/// that no longer fails is, so the entry gets removed. Each belongs to the kind's owner.
const KNOWN_GAPS: &[(&str, &str, u8)] = &[
    // Flowchart: `plan_edits` has no minimal edit for the `label` inside an `@{ ... }` block or
    // for a multi-line markdown label, so the label edit regenerates the body (U-G).
    ("flowchart", "023-process.mmd", 8),
    ("flowchart", "024-event.mmd", 8),
    ("flowchart", "025-terminal-point-stadium.mmd", 8),
    ("flowchart", "026-subprocess.mmd", 8),
    ("flowchart", "027-database-cylinder.mmd", 8),
    ("flowchart", "028-start-circle.mmd", 8),
    ("flowchart", "029-odd.mmd", 8),
    ("flowchart", "030-decision-diamond.mmd", 8),
    ("flowchart", "031-prepare-conditional-hexagon.mmd", 8),
    ("flowchart", "032-data-input-output-lean-right.mmd", 8),
    ("flowchart", "033-data-input-output-lean-left.mmd", 8),
    (
        "flowchart",
        "035-priority-action-trapezoid-base-bottom.mmd",
        8,
    ),
    (
        "flowchart",
        "036-manual-operation-trapezoid-base-top.mmd",
        8,
    ),
    ("flowchart", "037-stop-double-circle.mmd", 8),
    ("flowchart", "105-markdown-strings.mmd", 8),
];

/// Run `check` on every file, catching panics so one bad file does not hide the rest. Failures
/// listed in [`KNOWN_GAPS`] are dropped and recorded in `used`.
fn run(
    kind: &str,
    file: &CorpusFile,
    used: &mut HashSet<(String, String, u8)>,
    check: impl Fn() -> Vec<String>,
) -> Vec<String> {
    let found = catch_unwind(AssertUnwindSafe(check))
        .unwrap_or_else(|p| vec![format!("panicked: {}", panic_text(&*p))]);
    found
        .into_iter()
        .filter(|m| {
            let n = m.split(':').next().and_then(|n| n.parse::<u8>().ok());
            let gap = n.is_some_and(|n| {
                KNOWN_GAPS
                    .iter()
                    .any(|(k, f, c)| *k == kind && *f == file.name && *c == n)
            });
            if let (true, Some(n)) = (gap, n) {
                used.insert((kind.to_owned(), file.name.clone(), n));
            }
            !gap
        })
        .map(|m| format!("{kind}/{}: {m}", file.name))
        .collect()
}

fn stale_gaps(used: &HashSet<(String, String, u8)>, kinds: &[String]) -> Vec<String> {
    KNOWN_GAPS
        .iter()
        .filter(|(k, f, c)| {
            kinds.iter().any(|x| x == k) && !used.contains(&((*k).to_owned(), (*f).to_owned(), *c))
        })
        .map(|(k, f, c)| {
            format!("{k}/{f}: KNOWN_GAPS entry for check {c} no longer fails; remove it")
        })
        .collect()
}

#[test]
fn every_valid_corpus_file_conforms() {
    let mut failures = Vec::new();
    let mut checked = 0;
    let mut used = HashSet::new();
    let mut tested = Vec::new();
    for (kind, files) in kinds_under_test() {
        tested.push(kind.id().as_str().to_owned());
        let invalid: HashSet<String> = corpus::invalid(kind.id().as_str())
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        let mut n = 0;
        for f in files.iter().filter(|f| !invalid.contains(&f.name)) {
            failures.extend(run(kind.id().as_str(), f, &mut used, || check_file(f)));
            n += 1;
        }
        println!("{:<14}{n:>4} files", kind.id());
        checked += n;
    }
    failures.extend(stale_gaps(&used, &tested));
    for m in &failures {
        println!("FAIL {m}");
    }
    assert!(
        failures.is_empty(),
        "{} failures over {checked} files",
        failures.len()
    );
}

#[test]
fn invalid_corpus_files_give_their_error_code_and_never_panic() {
    let mut failures = Vec::new();
    let mut used = HashSet::new();
    for (kind, files) in kinds_under_test() {
        for (name, code) in corpus::invalid(kind.id().as_str()) {
            let Some(f) = files.iter().find(|f| f.name == name) else {
                failures.push(format!("{}: INVALID lists unknown file {name}", kind.id()));
                continue;
            };
            failures.extend(run(kind.id().as_str(), f, &mut used, || {
                let (body, _) = split_tail(&f.text);
                let a = analyze(body);
                let _ = DocumentEngine::from_registry(&f.text, EngineSettings::default());
                if a.diagnostics
                    .iter()
                    .any(|d| d.severity == Severity::Error && d.code == code)
                {
                    Vec::new()
                } else {
                    vec![format!(
                        "expected an error with code `{code}`, got {:?}",
                        errors(&a)
                    )]
                }
            }));
        }
    }
    for m in &failures {
        println!("FAIL {m}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}

#[test]
fn at_least_flowchart_is_under_test() {
    if std::env::var_os("ALPANA_KIND").is_some() {
        return;
    }
    assert!(kinds_under_test()
        .iter()
        .any(|(k, files)| k.id().as_str() == "flowchart" && files.len() > 100));
}

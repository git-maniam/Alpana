//! Parser, serializer and model tests of the Class diagram. Planner tests are in `plan_tests.rs`.

use super::model::ClassDiagram;
use super::parser;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

pub(super) struct Parsed {
    pub m: ClassDiagram,
    pub cst: Cst,
    pub diags: Vec<Diagnostic>,
}

impl Parsed {
    pub fn errors(&self) -> Vec<&Diagnostic> {
        self.diags.iter().filter(|d| d.severity == Severity::Error).collect()
    }
}

pub(super) fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(o) => {
            let m = o.model.expect("model");
            Parsed {
                m: m.as_any().downcast_ref::<ClassDiagram>().expect("class diagram").clone(),
                cst: o.cst.expect("cst"),
                diags: o.diagnostics,
            }
        }
        ParseOutcome::NotYetImplemented => panic!("parse"),
    }
}

/// Canonical body text of `src`.
pub(super) fn canon(src: &str) -> String {
    parse(src).m.serialize(&SerializeStyle::default())
}

#[test]
fn corpus_parses_without_errors_and_serializes_idempotently() {
    let mut failures = Vec::new();
    let invalid = alp_testkit::corpus::invalid("class");
    for file in alp_testkit::corpus::list("class") {
        let p = parse(&file.text);
        if let Some((_, code)) = invalid.iter().find(|(f, _)| *f == file.name) {
            if !p.errors().iter().any(|d| d.code == *code) {
                failures.push(format!("{}: expected `{code}`", file.name));
            }
            continue;
        }
        if !p.errors().is_empty() {
            failures.push(format!("{}: {:?}", file.name, p.errors().iter().map(|d| (&d.code, &d.message)).collect::<Vec<_>>()));
            continue;
        }
        p.cst.verify().unwrap_or_else(|e| panic!("{}: {e}", file.name));
        let c1 = p.m.serialize(&SerializeStyle::default());
        let c2 = canon(&c1);
        if c1 != c2 {
            failures.push(format!("{}: not idempotent\n--- first\n{c1}\n--- second\n{c2}", file.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_operator_combination_round_trips() {
    use super::lex::op_text;
    use super::model::{End, Line};
    let ends = [End::None, End::Inherit, End::Compose, End::Aggregate, End::Depend, End::Lollipop];
    let mut seen = 0;
    for l in ends {
        for line in [Line::Solid, Line::Dashed] {
            for r in ends {
                let op = op_text(l, line, r);
                let src = format!("classDiagram\n    A {op} B\n");
                let p = parse(&src);
                if !p.errors().is_empty() {
                    // Combinations Mermaid has no syntax for are errors, never panics.
                    continue;
                }
                let rel = &p.m.relations[0];
                assert_eq!((rel.left, rel.line, rel.right), (l, line, r), "{op}");
                assert_eq!(canon(&src), src, "{op}");
                seen += 1;
            }
        }
    }
    assert!(seen >= 24, "only {seen} operators parse");
}

#[test]
fn members_labels_and_annotations() {
    let src = "classDiagram\n    class A~T~[\"Shown\"] {\n        <<service>>\n        +List~int~ items\n        -run(a, b) bool$\n    }\n    A : +extra()\n    <<interface>> A\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.errors());
    let a = p.m.classes.iter().find(|c| c.id == "A").unwrap();
    assert_eq!(a.label.as_deref(), Some("Shown"));
    assert_eq!(a.generic.as_deref(), Some("T"));
    assert_eq!(a.annotations, ["service", "interface"]);
    assert_eq!(a.members, ["+List~int~ items", "-run(a, b) bool$", "+extra()"]);
}

#[test]
fn note_for_an_unknown_class_is_a_warning() {
    let p = parse("classDiagram\n    note for Ghost \"boo\"\n");
    assert!(p.errors().is_empty());
    let w = p.m.validate();
    assert!(w.iter().any(|d| d.code == "unknown-note-target"), "{w:?}");
}

#[test]
fn namespaces_nest() {
    let src = "classDiagram\n    namespace Outer {\n        class A\n        namespace Inner {\n            class B\n        }\n    }\n";
    let m = parse(src).m;
    assert_eq!(m.classes.iter().find(|c| c.id == "B").unwrap().namespace.as_deref(), Some("Inner"));
    assert_eq!(m.namespaces.iter().find(|n| n.id == "Inner").unwrap().parent.as_deref(), Some("Outer"));
    assert_eq!(canon(src), src);
}

/// A model summary of every valid corpus document, compared with `class/corpus.snap`. Set
/// `ALPANA_UPDATE_SNAPSHOT=1` to rewrite it after a reviewed change.
#[test]
fn corpus_model_summary_matches_the_snapshot() {
    use std::fmt::Write;
    let invalid = alp_testkit::corpus::invalid("class");
    let mut out = String::new();
    for file in alp_testkit::corpus::list("class") {
        if invalid.iter().any(|(f, _)| *f == file.name) {
            continue;
        }
        let m = parse(&file.text).m;
        let ids: Vec<&str> = m.classes.iter().map(|c| c.id.as_str()).collect();
        let _ = writeln!(
            out,
            "{}: classes={} namespaces={} relations={} notes={} members={} [{}]",
            file.name,
            m.classes.len(),
            m.namespaces.len(),
            m.relations.len(),
            m.notes.len(),
            m.classes.iter().map(|c| c.members.len()).sum::<usize>(),
            ids.join(" ")
        );
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/class/corpus.snap");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOT").is_some() {
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(out, want, "review the diff, then run with ALPANA_UPDATE_SNAPSHOT=1");
}

#[test]
fn member_rows_follow_the_drawn_compartments_and_a_move_stays_in_its_compartment() {
    use alp_render::text::ApproxMeasurer;
    let src = "classDiagram\n    class A {\n        +int x\n        +f() void\n        +int y\n        +g() void\n    }\n";
    let p = parse(src);
    let d = &p.m;
    let id = d.classes[0].eid;
    let mut g = alp_core::Geometry::default();
    g.rects.insert(id, kurbo::Rect::new(0.0, 0.0, 120.0, 120.0));
    let rows = super::rows::member_rows(d, &g, id, &ApproxMeasurer);
    let groups: Vec<u32> = rows.iter().map(|r| r.1).collect();
    assert_eq!(groups, [0, 0, 1, 1], "attributes first, then methods");
    assert!(rows.windows(2).all(|w| w[0].0.y1 <= w[1].0.y0 + 1e-9), "{rows:?}");
    // Swap the two attributes: the methods keep their slots between them.
    let cmd = super::rows::move_row(d, id, 1, 0).expect("a move");
    let alp_core::model::ModelCommand::SetProperty { value, .. } = cmd else { panic!() };
    assert_eq!(value.as_str(), Some("+int y\n+f() void\n+int x\n+g() void"));
    assert!(super::rows::move_row(d, id, 0, 3).is_none(), "out of its compartment");
    assert!(super::rows::move_row(d, id, 0, 1).is_none(), "no change");
}

//! Parser unit tests: exact spans and model contents.

use super::super::dialect::test_dialect::TEST;
use super::super::model::*;
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::Severity;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Diagnostic;
use alp_mermaid_common::KindDefaults;
use serde_json::json;

#[path = "tests/blocks.rs"]
mod blocks;
#[path = "tests/constructs.rs"]
mod constructs;
#[path = "tests/errors.rs"]
mod errors;

pub const KIND_DEFAULTS: KindDefaults = KindDefaults {
    config_key: "test-graph",
    theme: "default",
    look: "classic",
    layout: "dagre",
};

pub struct Parsed {
    pub src: String,
    pub f: GraphModel,
    pub cst: Cst,
    pub diags: Vec<Diagnostic>,
}

impl Parsed {
    /// The text a span covers.
    pub fn at(&self, sp: &std::ops::Range<usize>) -> &str {
        &self.src[sp.clone()]
    }
    pub fn errors(&self) -> Vec<&Diagnostic> {
        self.diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect()
    }
}

pub fn parse(src: &str) -> Parsed {
    let pre = parse_preamble(src);
    let empty = json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &KIND_DEFAULTS,
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(out) = super::parse(&TEST, &input) else {
        panic!("not parsed")
    };
    let model = out.model.expect("model");
    let f = model
        .as_any()
        .downcast_ref::<GraphModel>()
        .expect("flowchart")
        .clone();
    let cst = out.cst.expect("cst");
    cst.verify().expect("cst verifies");
    assert_eq!(cst.to_text(), src, "CST is lossless");
    Parsed {
        src: src.to_string(),
        f,
        cst,
        diags: out.diagnostics,
    }
}

#[test]
fn header_and_direction() {
    let p = parse("flowchart LR\n    A --> B\n");
    assert_eq!(p.f.header, "flowchart");
    assert_eq!(p.f.direction, Some(Direction::LR));
    assert_eq!(p.at(&p.f.header_span), "flowchart");
    assert_eq!(p.at(p.f.direction_span.as_ref().unwrap()), "LR");
    let g = parse("graph TD;\nA-->B");
    assert_eq!(g.f.header, "graph");
    assert_eq!(g.f.direction, Some(Direction::TD));
    let n = parse("flowchart\nA");
    assert_eq!(n.f.direction, None);
    assert!(n.errors().is_empty());
    let e = parse("flowchart-elk TB\nA");
    assert_eq!(e.f.header, "flowchart-elk");
    assert!(e.diags.iter().any(|d| d.code == "flowchart-elk-deprecated"));
}

#[test]
fn frontmatter_and_directive_preamble() {
    let src = "---\ntitle: T\n---\n%%{init: {\"theme\":\"dark\"}}%%\nflowchart TD\n  A --> B\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    assert_eq!(p.at(&p.f.header_span), "flowchart");
    assert_eq!(p.f.edges.len(), 1);
}

#[test]
fn ids_are_assigned_in_creation_order() {
    let p = parse("flowchart TD\nA --> B\nsubgraph S\nC\nend\n");
    let ids: Vec<u64> = {
        let mut v: Vec<(u32, u64)> = p.f.nodes.values().map(|n| (n.seq, n.eid.0)).collect();
        v.extend(p.f.edges.iter().map(|e| (e.seq, e.eid.0)));
        v.extend(p.f.subgraphs.iter().map(|s| (s.seq, s.eid.0)));
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    };
    assert_eq!(ids, vec![1, 2, 3, 4, 5]);
    assert_eq!(p.f.span_map.spans.len(), 5);
}

//! Helpers shared by the conformance and oracle suites.

use alp_core::kind::DiagramKind;
use alp_diagrams::registry;
use alp_mermaid_common::preamble::parse_preamble;
use alp_sync::pipeline::{analyze, split_tail};
use alp_testkit::corpus::{self, CorpusFile};

/// The text the engine regenerates: the preamble of `body` followed by `canonical`.
pub fn regenerate(body: &str, canonical: &str) -> String {
    let pre = parse_preamble(body);
    let mut s = body.get(..pre.body_start).unwrap_or("").to_owned();
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s.push_str(canonical);
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

pub fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "panic".to_owned())
}

/// Registry kinds with a parser that have corpus files, honouring `ALPANA_KIND`.
pub fn kinds_under_test() -> Vec<(&'static dyn DiagramKind, Vec<CorpusFile>)> {
    let only = std::env::var("ALPANA_KIND").ok();
    registry()
        .all()
        .iter()
        .filter(|k| only.as_deref().is_none_or(|o| o == k.id().as_str()))
        .filter_map(|k| {
            let files = corpus::list(k.id().as_str());
            let first = files.first()?;
            let (body, _) = split_tail(&first.text);
            let implemented = !analyze(body)
                .diagnostics
                .iter()
                .any(|d| d.code == "kind-not-implemented");
            implemented.then_some((*k, files))
        })
        .collect()
}

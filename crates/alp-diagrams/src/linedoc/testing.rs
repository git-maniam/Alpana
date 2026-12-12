//! Test helpers shared by the line-oriented kinds.

use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::{DiagramKind, ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{apply_edits, Severity};

/// Parses `src` as `kind`; panics on parse errors.
pub fn parse_doc(kind: &dyn DiagramKind, src: &str) -> (Box<dyn DiagramModel>, Cst) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &kind.defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(out) = kind.parse(&input) else {
        panic!("kind has no parser")
    };
    assert!(
        !out.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error),
        "parse errors: {:?}",
        out.diagnostics
    );
    (out.model.expect("model"), out.cst.expect("cst"))
}

/// The canonical text of `src`.
pub fn canonical(kind: &dyn DiagramKind, src: &str) -> String {
    parse_doc(kind, src).0.serialize(&SerializeStyle::default())
}

/// Applies `cmd` through the minimal-edit planner and returns the edited source. Panics when
/// the planner has no plan (the engine would regenerate the whole body then).
pub fn edit(kind: &dyn DiagramKind, src: &str, cmd: &ModelCommand) -> String {
    let (m, cst) = parse_doc(kind, src);
    let edits = kind
        .plan_edits(m.as_ref(), &cst, cmd)
        .expect("a minimal edit plan");
    apply_edits(src, &edits).expect("edits apply")
}

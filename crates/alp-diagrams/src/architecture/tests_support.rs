//! Shared helpers of the Architecture tests.

use super::model::Architecture;
use super::KIND;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;

/// Parse `src` into the Architecture model (panics when it does not parse).
pub fn parse_model(src: &str) -> Architecture {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &KIND.defaults(),
    );
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else { panic!() };
    out.model.unwrap().as_any().downcast_ref::<Architecture>().unwrap().clone()
}
